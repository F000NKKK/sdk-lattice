#![cfg(all(
    feature = "http2",
    any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "windows", feature = "windows"),
        all(target_os = "macos", feature = "macos")
    )
))]

use std::time::{Duration, Instant};

use async_lattice::{
    io::{AsyncRead, AsyncWrite, write_all},
    native::Runtime,
};
use sdk_lattice::protocols::http::{
    http2::{
        CLIENT_PREFACE, DEFAULT_MAX_FRAME_SIZE, Frame, Header, Http2Client, Kind, Scheme, StreamId,
    },
    model::{Method, Request, RequestTarget},
    platform::{HttpClient, TcpProvider},
};
use transport_lattice::{
    NativeProvider,
    platform::{TcpBind, TcpConnection, TcpListener},
};

fn frame(kind: Kind, flags: u8, id: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Header::new(
        payload.len() as u32,
        kind,
        flags,
        StreamId::new(id).unwrap(),
    )
    .unwrap()
    .encode()
    .to_vec();
    bytes.extend_from_slice(payload);
    bytes
}

#[test]
fn http2_uses_the_selected_native_backend() {
    let mut runtime = Runtime::new().unwrap();
    let handle = runtime.handle();
    let deadline = Instant::now() + Duration::from_secs(5);
    runtime
        .block_on_until(deadline, async {
            let provider = NativeProvider::new(handle.reactor().clone());
            let listener = TcpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
                .await
                .unwrap();
            let address = listener.local_addr().unwrap();
            let client = Http2Client::new(
                TcpProvider::new(provider, address),
                handle,
                "localhost",
                Scheme::Http,
            );
            let server = async {
                let (mut reader, mut writer) = listener.accept().await.unwrap().split();
                write_all(&mut writer, &frame(Kind::SETTINGS, 0, 0, &[]))
                    .await
                    .unwrap();
                writer.flush().await.unwrap();
                let mut bytes = Vec::with_capacity(32768);
                while bytes.len() < CLIENT_PREFACE.len() {
                    assert_ne!(reader.read_append(&mut bytes).await.unwrap(), 0);
                }
                assert!(bytes.starts_with(CLIENT_PREFACE));
                bytes.drain(..CLIENT_PREFACE.len());
                loop {
                    if let Some((frame, suffix)) =
                        Frame::parse(&bytes, DEFAULT_MAX_FRAME_SIZE).unwrap()
                    {
                        let head = frame.header();
                        if head.kind() == Kind::HEADERS {
                            assert!(head.has(1));
                            break;
                        }
                        let consumed = bytes.len() - suffix.len();
                        bytes.drain(..consumed);
                    } else {
                        assert_ne!(reader.read_append(&mut bytes).await.unwrap(), 0);
                    }
                }
                let mut response = frame(Kind::SETTINGS, 1, 0, &[]);
                response.extend(frame(Kind::HEADERS, 4, 1, b"\x88"));
                response.extend(frame(Kind::DATA, 1, 1, b"ok"));
                write_all(&mut writer, &response).await.unwrap();
                writer.flush().await.unwrap();
                // Keep the connection alive until the client has sent its
                // final flow-control output (the client drops its stream).
                bytes.clear();
                while reader.read_append(&mut bytes).await.unwrap_or(0) != 0 {
                    bytes.clear();
                }
            };
            let request = async {
                let mut request = Request::new(
                    Method::new("GET").unwrap(),
                    RequestTarget::new("/health").unwrap(),
                    Vec::new(),
                );
                request.headers.insert("host", &b"localhost"[..]).unwrap();
                let response = client.execute(request, deadline, 2).await.unwrap();
                assert_eq!(response.body, b"ok");
            };
            async_lattice::join!(server, request);
        })
        .unwrap();
}
