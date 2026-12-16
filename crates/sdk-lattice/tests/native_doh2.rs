#![cfg(all(
    feature = "dns-lattice-http2",
    any(feature = "dns-lattice-tls-ring", feature = "dns-lattice-tls-aws-lc"),
    any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "windows", feature = "windows"),
        all(target_os = "macos", feature = "macos")
    )
))]

use std::{
    num::NonZeroUsize,
    sync::Arc,
    time::{Duration, Instant},
};

use async_lattice::{native::Runtime, runtime::oneshot};
use http_lattice::http1::TlsProvider;
use sdk_lattice::protocols::dns::{
    core::Error,
    engine::Resolver,
    fakeip::{FakeIpPolicy, FakeIpPool},
    model::{DomainPattern, Message, Name, RData, Rcode, SplitDnsPolicy},
    server::{NativeDohListenerSettings, RequestHandler, TlsListenerTimeouts},
    upstream::{DohMethod, HttpBackend, LatticeDohTransport, UpstreamBackend},
};
use tls_lattice::rustls::{
    ClientConfig, RootCertStore, RustlsClient, RustlsServer, ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer},
};
use transport_lattice::{
    NativeProvider,
    platform::{TcpBind, TcpListener},
};

fn der(source: &str) -> Vec<u8> {
    source
        .trim()
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn dns_only_profile_serves_native_doh2_get_and_post() {
    #[cfg(feature = "dns-lattice-tls-ring")]
    #[allow(deprecated)]
    let crypto = Arc::new(tls_lattice::rustls::crypto::ring::default_provider());
    #[cfg(all(
        not(feature = "dns-lattice-tls-ring"),
        feature = "dns-lattice-tls-aws-lc"
    ))]
    let crypto = Arc::new(tls_lattice::rustls::crypto::aws_lc_rs::default_provider());
    let cert = CertificateDer::from(der(include_str!("fixtures/https-test-server.hex")));
    let key =
        PrivateKeyDer::try_from(der(include_str!("fixtures/https-test-server-key.hex"))).unwrap();
    let mut server_config = ServerConfig::builder_with_provider(Arc::clone(&crypto))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    server_config.alpn_protocols = vec![b"h2".to_vec()];
    let server = RustlsServer::new(Arc::new(server_config));
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from(der(include_str!(
            "fixtures/https-test-root.hex"
        ))))
        .unwrap();
    let no_alpn = ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let mut h2 = no_alpn.clone();
    h2.alpn_protocols = vec![b"h2".to_vec()];
    let h2 = Arc::new(h2);

    let first = "198.18.0.1".parse().unwrap();
    let last = "198.18.0.2".parse().unwrap();
    let pool = FakeIpPool::builder()
        .ipv4_range(first, last)
        .ttl(Duration::from_secs(60))
        .build()
        .unwrap();
    let policy = FakeIpPolicy::builder()
        .rule(DomainPattern::suffix(
            Name::from_ascii("example.test").unwrap(),
        ))
        .build();
    let handler = RequestHandler::new(Arc::new(
        Resolver::builder(SplitDnsPolicy::builder().build())
            .fake_ip(Arc::new(pool), policy)
            .build(),
    ));

    let mut runtime = Runtime::new().unwrap();
    let clock = runtime.handle();
    let timeout = Duration::from_secs(3);
    let settings = NativeDohListenerSettings {
        path: "/sdk-dns-query".into(),
        max_connections: NonZeroUsize::new(2).unwrap(),
        timeouts: TlsListenerTimeouts {
            handshake: timeout,
            io: timeout,
        },
    };

    runtime
        .block_on_until(Instant::now() + Duration::from_secs(10), async {
            let provider = NativeProvider::new(clock.reactor().clone());
            let listener = TcpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
                .await
                .unwrap();
            let address = listener.local_addr().unwrap();
            let (done, stop) = oneshot::channel();
            let serve = handler.serve_transport_doh_http2_sequential_until(
                &listener,
                &server,
                &clock,
                &settings,
                NonZeroUsize::new(2).unwrap(),
                async { stop.await.unwrap() },
            );
            let client = async {
                let backend = |config, method, peer: &'static str| {
                    let tls = TlsProvider::new(
                        provider.clone(),
                        address,
                        RustlsClient::new(config, peer.try_into().unwrap()),
                    );
                    HttpBackend::new(
                        Arc::new(
                            LatticeDohTransport::new_http2(
                                tls,
                                clock.clone(),
                                "localhost",
                                settings.path.as_str(),
                            )
                            .unwrap()
                            .with_method(method),
                        ),
                        timeout,
                    )
                };
                let mut query = Message::decode(
                    b"\x91\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x04test\x00\x00\x01\x00\x01",
                )
                .unwrap();
                let missing = backend(Arc::new(no_alpn), DohMethod::Get, "localhost")
                    .resolve(&query)
                    .await;
                assert!(matches!(missing, Err(Error::Transport(_))), "{missing:?}");
                let wrong_identity = backend(Arc::clone(&h2), DohMethod::Get, "wrong.example")
                    .resolve(&query)
                    .await;
                assert!(
                    matches!(wrong_identity, Err(Error::Tls(_))),
                    "{wrong_identity:?}"
                );
                let mut prior = None;
                for method in [DohMethod::Get, DohMethod::Post] {
                    query.header.id += 1;
                    let response = backend(Arc::clone(&h2), method, "localhost").resolve(&query).await.unwrap();
                    assert!(response.header.qr);
                    assert_eq!(response.header.id, query.header.id);
                    assert_eq!(response.header.rcode, Rcode::NoError);
                    assert_eq!(response.questions, query.questions);
                    let [answer] = response.answers.as_slice() else {
                        panic!("expected exactly one answer");
                    };
                    assert_eq!(answer.name, query.questions[0].name);
                    let RData::A(ip) = answer.rdata else {
                        panic!("expected an IPv4 answer");
                    };
                    assert!((first..=last).contains(&ip));
                    if let Some(previous) = prior {
                        assert_eq!(ip, previous);
                    }
                    prior = Some(ip);
                }
                done.send(()).unwrap();
            };
            let (served, ()) = async_lattice::join!(serve, client);
            served.unwrap();
        })
        .unwrap();
    runtime.shutdown();
    assert_eq!(runtime.task_count(), 0);
}
