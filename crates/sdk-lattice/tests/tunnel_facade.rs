#![cfg(feature = "tunnel")]

use sdk_lattice::network::tunnel::{Capability, CapabilityProvider, Tunnel};

struct Local;

impl CapabilityProvider for Local {
    fn capabilities(&self) -> Capability {
        Capability::empty()
    }
}

#[test]
fn tunnel_backend_contract_is_available_without_opening_a_device() {
    assert!(Tunnel::new(Local).capabilities().is_empty());
}

#[cfg(any(feature = "tunnel-async-io", feature = "tunnel-tokio"))]
#[test]
fn selected_async_tunnel_option_exposes_packet_pool() {
    use sdk_lattice::network::tunnel::PacketPool;
    let pool = PacketPool::new(2, 1500).unwrap();
    assert_eq!(
        (pool.slots(), pool.buf_len(), pool.available()),
        (2, 1500, 2)
    );
    assert!(matches!(
        PacketPool::new(0, 1500),
        Err(sdk_lattice::network::tunnel::Error::InvalidState)
    ));
}
