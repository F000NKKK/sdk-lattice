#![cfg(all(feature = "net", feature = "tunnel", feature = "link"))]

use sdk_lattice::network::{link, net, tunnel};

#[test]
fn all_network_layers_use_one_mac_type() {
    let mac = link::model::MacAddress::new([2, 0x4c, 0x41, 0x54, 0, 1]);
    let net_mac: net::model::MacAddress = mac;
    let tunnel_mac: tunnel::MacAddress = net_mac;
    let link_mac: link::model::MacAddress = tunnel_mac;

    assert_eq!(link_mac, mac);
    assert_eq!(<[u8; 6]>::from(link_mac), [2, 0x4c, 0x41, 0x54, 0, 1]);
    let config = tunnel::DeviceConfig::new(tunnel::DeviceKind::Tap).with_mac(net_mac);
    assert_eq!(config.mac, Some(mac));
}

#[cfg(all(
    feature = "runtime",
    feature = "net-async",
    any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos")
    )
))]
#[test]
fn native_net_subscription_uses_the_sdk_runtime() {
    use net::{Lattice, monitoring::EventFilter};
    use sdk_lattice::runtime::native::Runtime;
    use std::{
        future,
        time::{Duration, Instant},
    };

    let mut runtime = Runtime::new().unwrap();
    let lattice = Lattice::connect_with_runtime(runtime.handle()).unwrap();
    let empty = lattice.watch_async(EventFilter::none()).unwrap();
    assert_eq!(runtime.task_count(), 0);
    drop(empty);
    let stream = lattice
        .watch_async(EventFilter::none().interfaces())
        .unwrap();
    assert_eq!(runtime.task_count(), 1);
    let deadline = Instant::now() + Duration::from_millis(20);
    assert_eq!(
        runtime
            .block_on_until(deadline, future::pending::<()>())
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::TimedOut
    );
    drop(stream);
    runtime.shutdown();
    assert_eq!(runtime.task_count(), 0);
}
