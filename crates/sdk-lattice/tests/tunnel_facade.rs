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
