#![cfg(feature = "dns")]

use sdk_lattice::protocols::dns::model::{Message, RecordType};

#[test]
fn dns_message_round_trips_through_the_sdk_facade() {
    // One ordinary A question for example.test. No network is opened.
    let wire =
        b"\x91\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x04test\x00\x00\x01\x00\x01";
    let query = Message::decode(wire).unwrap();
    assert_eq!(query.header.id, 0x9100);
    assert_eq!(query.questions[0].qtype, RecordType::A);
    assert_eq!(Message::decode(&query.encode().unwrap()).unwrap(), query);
}

// A platform flag selects the actual sockets; the generic native feature is not needed.
#[cfg(all(
    feature = "dns-lattice-transport",
    any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "windows", feature = "windows"),
        all(target_os = "macos", feature = "macos")
    )
))]
#[test]
fn dns_tcp_query_uses_the_selected_native_backend() {
    use async_lattice::{
        io::{AsyncRead, write_all},
        native::Runtime,
        runtime::oneshot,
    };
    use sdk_lattice::protocols::dns::{
        model::{RData, ResourceRecord},
        upstream::{PipelinedStreamBackend, PoolConfig, TcpBackendConfig, TransportTcpProvider},
    };
    use std::{
        net::Ipv4Addr,
        sync::Arc,
        time::{Duration, Instant},
    };
    use transport_lattice::{
        NativeProvider,
        platform::{TcpBind, TcpConnection, TcpListener},
    };

    let mut runtime = Runtime::new().unwrap();
    let clock = Arc::new(runtime.handle());
    let timeout = Duration::from_secs(5);
    for bind in ["127.0.0.1:0", "[::1]:0"] {
        runtime
            .block_on_until(Instant::now() + timeout, async {
                let provider = NativeProvider::new(clock.reactor().clone());
                let listener = TcpBind::bind(&provider, bind.parse().unwrap()).await.unwrap();
                let address = listener.local_addr().unwrap();
                let backend = PipelinedStreamBackend::new(
                    PoolConfig::new().max_connections(1),
                    TransportTcpProvider::new(
                        provider,
                        Arc::clone(&clock),
                        TcpBackendConfig {
                            server: address,
                            connect_timeout: timeout,
                            read_timeout: timeout,
                        },
                    ),
                    timeout,
                    timeout,
                    "tcp",
                    &address.to_string(),
                    Arc::clone(&clock),
                )
                .unwrap();
                let mut expected = Message::decode(
                    b"\x91\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x04test\x00\x00\x01\x00\x01",
                )
                .unwrap();
                let query = expected.clone();
                expected.header.qr = true;
                expected.answers.push(ResourceRecord {
                    name: query.questions[0].name.clone(),
                    rtype: RecordType::A,
                    class: query.questions[0].qclass,
                    ttl: 30,
                    rdata: RData::A(Ipv4Addr::new(192, 0, 2, 12)),
                });
                let (done, wait) = oneshot::channel();
                let server = async {
                    let (mut reader, mut writer) = listener.accept().await.unwrap().split();
                    let mut request = Vec::with_capacity(512);
                    while request.len() < 2 {
                        assert_ne!(reader.read_append(&mut request).await.unwrap(), 0);
                    }
                    let length = usize::from(u16::from_be_bytes([request[0], request[1]]));
                    while request.len() < length + 2 {
                        assert_ne!(reader.read_append(&mut request).await.unwrap(), 0);
                    }
                    let received = Message::decode(&request[2..length + 2]).unwrap();
                    assert_eq!(received.questions, query.questions);
                    let mut response = expected.clone();
                    response.header.id = received.header.id;
                    let wire = response.encode().unwrap();
                    let mut frame = u16::try_from(wire.len()).unwrap().to_be_bytes().to_vec();
                    frame.extend_from_slice(&wire);
                    write_all(&mut writer, &frame).await.unwrap();
                    wait.await.unwrap();
                };
                let client = async {
                    assert_eq!(backend.query(&query).await.unwrap(), expected);
                    done.send(()).unwrap();
                };
                async_lattice::join!(server, client);
            })
            .unwrap();
    }
}

#[cfg(all(feature = "dns-native-transport", target_os = "linux"))]
#[test]
fn native_dns_and_sdk_transport_share_a_provider_without_tokio() -> std::io::Result<()> {
    use async_lattice::native::Runtime;
    use sdk_lattice::protocols::dns::{
        core::Error,
        upstream::{SplitStreamProvider, TcpBackendConfig, TransportTcpProvider},
    };
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    use transport_lattice::NativeProvider;

    let mut runtime = Runtime::new()?;
    let handle = runtime.handle();
    let transport = NativeProvider::new(handle.reactor().clone());
    let upstream = TransportTcpProvider::new(
        transport,
        Arc::new(handle),
        TcpBackendConfig {
            server: ([127, 0, 0, 1], 53).into(),
            connect_timeout: Duration::ZERO,
            read_timeout: Duration::from_secs(1),
        },
    );
    let outcome =
        runtime.block_on_until(Instant::now() + Duration::from_secs(1), upstream.open())?;
    assert!(matches!(outcome, Err(Error::Timeout)));
    Ok(())
}
