#![cfg(all(
    any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "windows", feature = "windows"),
        all(target_os = "macos", feature = "macos"),
        all(
            feature = "transport-native",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        )
    ),
    any(feature = "https-tls-ring", feature = "https-tls-aws-lc")
))]

use std::{
    future::Future,
    io,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};

use async_lattice::{
    io::{AsyncRead, AsyncWrite, write_all},
    native::{Runtime, RuntimeHandle},
};
use sdk_lattice::protocols::http::{
    https,
    model::{Method, Request, RequestTarget},
    platform::HttpClient,
};
use tls_lattice::{
    platform::ServerHandshake,
    rustls::{
        RustlsServer, ServerConfig,
        crypto::CryptoProvider,
        pki_types::{CertificateDer, PrivateKeyDer},
    },
};
use transport_lattice::{
    NativeProvider,
    platform::{TcpBind, TcpConnection, TcpListener},
};

fn hex(source: &str) -> Vec<u8> {
    source
        .trim()
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

type RequestFuture =
    std::pin::Pin<Box<dyn Future<Output = io::Result<http_lattice::model::Response>> + Send>>;

async fn check(
    runtime: &RuntimeHandle,
    crypto: CryptoProvider,
    bind_address: SocketAddr,
    peer: &str,
    run: impl FnOnce(
        NativeProvider,
        RuntimeHandle,
        SocketAddr,
        &str,
        &[&[u8]],
        Instant,
    ) -> RequestFuture,
) {
    let root = hex(include_str!("fixtures/https-test-root.hex"));
    let cert = CertificateDer::from(hex(include_str!("fixtures/https-test-server.hex")));
    let key =
        PrivateKeyDer::try_from(hex(include_str!("fixtures/https-test-server-key.hex"))).unwrap();
    let mut config = ServerConfig::builder_with_provider(Arc::new(crypto))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let provider = NativeProvider::new(runtime.reactor().clone());
    let listener = TcpBind::bind(&provider, bind_address).await.unwrap();
    let address = listener.local_addr().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let server = async {
        let (reader, writer) = listener.accept().await.unwrap().split();
        let server = RustlsServer::new(Arc::new(config));
        let session = server.accept(reader, writer).await;
        if peer != "localhost" {
            assert!(session.is_err());
            return;
        }
        let mut session = session.unwrap();
        let mut head = Vec::with_capacity(4096);
        while !head.windows(4).any(|end| end == b"\r\n\r\n") {
            assert!(head.len() < 4096);
            assert_ne!(session.read_append(&mut head).await.unwrap(), 0);
        }
        assert!(head.starts_with(b"GET /health HTTP/1.1\r\n"));
        write_all(
            &mut session,
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
        )
        .await
        .unwrap();
        session.flush().await.unwrap();
    };
    let client = async {
        let answer = run(provider, runtime.clone(), address, peer, &[&root], deadline).await;
        if peer == "localhost" {
            assert_eq!(answer.unwrap().body, b"ok");
        } else {
            assert!(answer.is_err());
        }
    };
    async_lattice::join!(server, client);
}

macro_rules! check_backend {
    ($name:ident, $constructor:ident, $module:ident) => {
        #[test]
        fn $name() {
            let mut runtime = Runtime::new().unwrap();
            let handle = runtime.handle().clone();
            for (bind_address, peer) in [
                ("127.0.0.1:0", "localhost"),
                ("127.0.0.1:0", "different.invalid"),
                ("[::1]:0", "localhost"),
                ("[::1]:0", "different.invalid"),
            ] {
                // Both profiles explicitly test their named provider, including classical Ring.
                #[allow(deprecated)]
                let crypto = tls_lattice::rustls::crypto::$module::default_provider();
                runtime
                    .block_on_until(
                        Instant::now() + Duration::from_secs(5),
                        check(
                            &handle,
                            crypto,
                            bind_address.parse().unwrap(),
                            peer,
                            |connector, clock, address, peer, roots, deadline| {
                                let client =
                                    https::$constructor(connector, clock, address, peer, roots)
                                        .unwrap();
                                Box::pin(async move {
                                    let mut request = Request::new(
                                        Method::new("GET")?,
                                        RequestTarget::new("/health")?,
                                        Vec::new(),
                                    );
                                    request.headers.insert("host", &b"localhost"[..])?;
                                    client.execute(request, deadline, 64).await
                                })
                            },
                        ),
                    )
                    .unwrap();
            }
        }
    };
}

#[cfg(feature = "https-tls-ring")]
check_backend!(ring_verifies_the_https_peer, ring, ring);

#[cfg(feature = "https-tls-aws-lc")]
check_backend!(aws_lc_verifies_the_https_peer, aws_lc, aws_lc_rs);
