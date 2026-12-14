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
