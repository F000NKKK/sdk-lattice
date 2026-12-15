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
        upstream::{PoolConfig, PoolStats, TcpBackendConfig, TransportTcpBackend, UpstreamBackend},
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
    for (bind, pooled) in [
        ("127.0.0.1:0", true),
        ("127.0.0.1:0", false),
        ("[::1]:0", true),
        ("[::1]:0", false),
    ] {
        runtime
            .block_on_until(Instant::now() + timeout, async {
                let provider = NativeProvider::new(clock.reactor().clone());
                let listener = TcpBind::bind(&provider, bind.parse().unwrap()).await.unwrap();
                let address = listener.local_addr().unwrap();
                let pool = if pooled { PoolConfig::new().max_connections(1) } else { PoolConfig::disabled() };
                let backend = TransportTcpBackend::new(
                    TcpBackendConfig {
                        server: address,
                        connect_timeout: timeout,
                        read_timeout: timeout,
                    },
                    pool,
                    provider,
                    Arc::clone(&clock),
                ).unwrap();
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
                    if !pooled { assert_eq!(received.header.id, query.header.id); }
                    let mut response = expected.clone();
                    response.header.id = received.header.id;
                    let wire = response.encode().unwrap();
                    let mut frame = u16::try_from(wire.len()).unwrap().to_be_bytes().to_vec();
                    frame.extend_from_slice(&wire);
                    write_all(&mut writer, &frame).await.unwrap();
                    wait.await.unwrap();
                };
                let client = async {
                    assert_eq!(backend.resolve(&query).await.unwrap(), expected);
                    if !pooled { assert_eq!(backend.pool_stats(), PoolStats::default()); }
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

#[cfg(all(
    feature = "dns-lattice-tls-ring",
    any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "windows", feature = "windows"),
        all(target_os = "macos", feature = "macos")
    )
))]
#[test]
fn native_dot_uses_sdk_transport_and_ring_without_runtime_feature() {
    use async_lattice::{native::Runtime, runtime::oneshot};
    use sdk_lattice::protocols::dns::{
        engine::Resolver,
        model::{Rcode, SplitDnsPolicy},
        server::{RequestHandler, TlsListenerTimeouts},
        upstream::{TcpBackendConfig, TransportTlsBackend, UpstreamBackend},
    };
    use std::{
        num::NonZeroUsize,
        sync::Arc,
        time::{Duration, Instant},
    };
    use tls_lattice::rustls::{
        ClientConfig, RootCertStore, RustlsClient, RustlsServer, ServerConfig,
        pki_types::{CertificateDer, PrivateKeyDer},
    };
    use transport_lattice::{
        NativeProvider,
        platform::{TcpBind, TcpListener},
    };

    let der = |hex: &str| {
        hex.trim()
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect::<Vec<_>>()
    };
    let cert = CertificateDer::from(der(include_str!("fixtures/https-test-server.hex")));
    let key =
        PrivateKeyDer::try_from(der(include_str!("fixtures/https-test-server-key.hex"))).unwrap();
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from(der(include_str!(
            "fixtures/https-test-root.hex"
        ))))
        .unwrap();
    #[allow(deprecated)]
    let crypto = Arc::new(tls_lattice::rustls::crypto::ring::default_provider());
    let server = RustlsServer::new(Arc::new(
        ServerConfig::builder_with_provider(Arc::clone(&crypto))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap(),
    ));
    let client = RustlsClient::new(
        Arc::new(
            ClientConfig::builder_with_provider(crypto)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        ),
        "localhost".try_into().unwrap(),
    );

    let mut runtime = Runtime::new().unwrap();
    let clock = Arc::new(runtime.handle());
    let budget = Duration::from_secs(5);
    runtime
        .block_on_until(Instant::now() + budget, async {
            let provider = NativeProvider::new(clock.reactor().clone());
            let listener = TcpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
                .await
                .unwrap();
            let backend = TransportTlsBackend::new(
                TcpBackendConfig {
                    server: listener.local_addr().unwrap(),
                    connect_timeout: budget,
                    read_timeout: budget,
                },
                provider,
                client,
                Arc::clone(&clock),
            );
            // With no upstreams configured, the handler returns SERVFAIL locally.
            let handler = RequestHandler::new(Arc::new(
                Resolver::builder(SplitDnsPolicy::builder().build()).build(),
            ));
            let (done, stop) = oneshot::channel();
            let serve = handler.serve_transport_tls_until(
                &listener,
                &server,
                clock.as_ref(),
                NonZeroUsize::new(2).unwrap(),
                TlsListenerTimeouts {
                    handshake: budget,
                    io: budget,
                },
                async {
                    stop.await.unwrap();
                },
            );
            let query = async {
                let request = Message::decode(
                    b"\x91\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x04test\x00\x00\x01\x00\x01",
                )
                .unwrap();
                let answer = backend.resolve(&request).await.unwrap();
                assert!(answer.header.qr);
                assert_eq!(answer.header.id, request.header.id);
                assert_eq!(answer.header.rcode, Rcode::ServFail);
                assert_eq!(answer.questions, request.questions);
                done.send(()).unwrap();
            };
            let (serving, ()) = async_lattice::join!(serve, query);
            serving.unwrap();
        })
        .unwrap();
}

#[cfg(all(
    feature = "dns-lattice-transport",
    any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "windows", feature = "windows"),
        all(target_os = "macos", feature = "macos")
    )
))]
#[test]
fn edns_retry_and_tcp_fallback_share_the_native_sdk_dns_facade() {
    use async_lattice::{native::Runtime, runtime::oneshot};
    use sdk_lattice::protocols::dns::{
        engine::Resolver,
        model::{Rcode, SplitDnsPolicy},
        server::RequestHandler,
        upstream::{DatagramBackend, PoolConfig, UdpBackendConfig, UpstreamBackend},
    };
    use std::{
        io::ErrorKind,
        num::NonZeroUsize,
        sync::Arc,
        time::{Duration, Instant},
    };
    use transport_lattice::{
        NativeProvider,
        platform::{TcpBind, TcpListener, UdpBind, UdpSocket},
    };

    let mut runtime = Runtime::new().unwrap();
    let clock = Arc::new(runtime.handle());
    let timeout = Duration::from_secs(5);
    runtime
        .block_on_until(Instant::now() + timeout, async {
            let provider = NativeProvider::new(clock.reactor().clone());
            let mut pair = None;
            let mut rejected = Vec::new();
            for _ in 0..8 {
                let tcp = TcpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
                    .await
                    .unwrap();
                let address = tcp.local_addr().unwrap();
                match UdpBind::bind(&provider, address).await {
                    Ok(udp) => {
                        pair = Some((tcp, udp, address));
                        break;
                    }
                    // Port zero only selects a free *TCP* port. A separate UDP
                    // reservation can surface as WSAEACCES instead of AddrInUse.
                    Err(error) if matches!(error.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) => {
                        // Keep this TCP listener alive until pairing completes:
                        // the OS won't offer its port again on the next attempt.
                        rejected.push((tcp, address, error));
                    }
                    Err(error) => panic!("bind loopback UDP at {address}: {error}"),
                }
            }
            let (tcp, udp, address) = pair.unwrap_or_else(|| {
                let attempts = rejected.iter().map(|(_, address, error)| (*address, error)).collect::<Vec<_>>();
                panic!("could not bind a shared ephemeral TCP and UDP port: {attempts:?}");
            });
            drop(rejected);
            let backend = DatagramBackend::with_transport(
                UdpBackendConfig { server: address, timeout, bind_addr: None },
                PoolConfig::new().max_connections(1),
                provider,
                Arc::clone(&clock),
            )
            .unwrap()
            .with_edns_udp_payload_size(1232);
            #[cfg(feature = "memory-native")]
            let (backend, wire_pool) = {
                use sdk_lattice::memory::native::SlabPool;
                let layout = std::alloc::Layout::from_size_align(usize::from(u16::MAX), 64).unwrap();
                let pool = SlabPool::new(layout, 1).unwrap();
                (backend.with_buffer_pool(pool.clone()).unwrap(), pool)
            };
            let request = Message::decode(
                b"\x91\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x04test\x00\x00\x01\x00\x01",
            )
            .unwrap();
            let udp_exchange = async {
                let mut bytes = [0; 512];
                let first = udp.recv_from(&mut bytes).await.unwrap();
                assert!(!first.truncated);
                let mut rejected = Message::decode(&bytes[..first.len]).unwrap();
                assert_eq!(rejected.questions, request.questions);
                assert!(rejected.edns().unwrap().is_some());
                rejected.header.qr = true;
                rejected.header.rcode = Rcode::FormErr;
                rejected.set_edns(None);
                udp.send_to(&rejected.encode().unwrap(), first.peer).await.unwrap();
                let received = udp.recv_from(&mut bytes).await.unwrap();
                assert!(!received.truncated);
                assert_eq!(received.peer, first.peer);
                let mut answer = Message::decode(&bytes[..received.len]).unwrap();
                assert_eq!(answer.questions, request.questions);
                assert!(answer.edns().unwrap().is_none());
                answer.header.qr = true;
                answer.header.truncated = true;
                udp.send_to(&answer.encode().unwrap(), received.peer).await.unwrap();
            };
            let handler = RequestHandler::new(Arc::new(
                Resolver::builder(SplitDnsPolicy::builder().build()).build(),
            ));
            let (done, stop) = oneshot::channel();
            let tcp_serve = handler.serve_transport_streams_until(
                &tcp,
                clock.as_ref(),
                NonZeroUsize::MIN,
                timeout,
                async { stop.await.unwrap() },
            );
            let query = async {
                let answer = backend.resolve(&request).await.unwrap();
                assert!(answer.header.qr && !answer.header.truncated);
                assert_eq!(answer.header.id, request.header.id);
                assert_eq!(answer.questions, request.questions);
                assert_eq!(answer.header.rcode, Rcode::ServFail);
                done.send(()).unwrap();
            };
            let ((), (serving, ())) =
                async_lattice::join!(udp_exchange, async { async_lattice::join!(tcp_serve, query) });
            #[cfg(feature = "memory-native")]
            assert!(wire_pool.try_borrow().is_ok(), "UDP storage returned after TCP fallback");
            serving.unwrap();
        })
        .unwrap();
}

#[cfg(all(
    feature = "dns-lattice-transport",
    any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "windows", feature = "windows"),
        all(target_os = "macos", feature = "macos")
    )
))]
#[test]
fn native_sdk_dns_serves_udp_without_enabling_the_memory_facade() {
    use async_lattice::{native::Runtime, runtime::oneshot};
    use sdk_lattice::protocols::dns::{
        engine::Resolver,
        model::{Rcode, SplitDnsPolicy},
        server::{RequestHandler, TransportDatagramListener},
    };
    use std::{
        num::NonZeroUsize,
        sync::Arc,
        time::{Duration, Instant},
    };
    use transport_lattice::{
        NativeProvider,
        platform::{ConnectedUdpSocket, UdpConnect},
    };

    let mut runtime = Runtime::new().unwrap();
    let transport = NativeProvider::new(runtime.handle().reactor().clone());
    runtime.block_on_until(Instant::now() + Duration::from_secs(5), async {
        let local = "127.0.0.1:0".parse().unwrap();
        let listener = TransportDatagramListener::bind(&transport, local).await.unwrap();
        let client = transport.connect(local, listener.local_addr().unwrap()).await.unwrap();
        let handler = RequestHandler::new(Arc::new(
            Resolver::builder(SplitDnsPolicy::builder().build()).build(),
        ));
        let (stop, shutdown) = oneshot::channel();
        let server = handler.serve_datagrams_until(&listener, NonZeroUsize::MIN, async {
            shutdown.await.unwrap();
        });
        let requests = async {
            let query = Message::decode(
                b"\x91\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x04test\x00\x00\x01\x00\x01",
            ).unwrap();
            client.send(&query.encode().unwrap()).await.unwrap();
            let mut buffer = [0; 512];
            let received = client.recv(&mut buffer).await.unwrap();
            assert!(!received.truncated);
            let answer = Message::decode(&buffer[..received.len]).unwrap();
            assert!(answer.header.qr);
            assert_eq!(answer.header.id, query.header.id);
            assert_eq!(answer.questions, query.questions);
            assert_eq!(answer.header.rcode, Rcode::ServFail);
            stop.send(()).unwrap();
        };
        let (result, ()) = async_lattice::join!(server, requests);
        result.unwrap();
    }).unwrap();
}
