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

#[cfg(all(feature = "linux", feature = "runtime", target_os = "linux"))]
#[test]
fn native_tunnel_uses_the_same_reactor_type_as_the_sdk_runtime() {
    let runtime = sdk_lattice::runtime::native::Runtime::new().unwrap();
    let tunnel = Tunnel::with_reactor(runtime.handle().reactor().clone());
    assert!(tunnel.capabilities().contains(Capability::NATIVE_ASYNC));
    assert!(tunnel.capabilities().contains(Capability::MULTI_QUEUE));
}

#[cfg(all(feature = "macos", feature = "runtime", target_os = "macos"))]
#[test]
fn native_darwin_tunnel_uses_the_sdk_reactor_and_reports_tun_only() {
    let runtime = sdk_lattice::runtime::native::Runtime::new().unwrap();
    let tunnel = Tunnel::with_reactor(runtime.handle().reactor().clone());
    assert!(tunnel.capabilities().contains(Capability::NATIVE_ASYNC));
    assert!(tunnel.capabilities().contains(Capability::DEVICE_MUTATION));
    assert!(!tunnel.capabilities().contains(Capability::TAP_DEVICES));
}

#[cfg(all(feature = "windows", feature = "runtime", target_os = "windows"))]
#[test]
fn native_wintun_constructor_accepts_the_sdk_reactor() {
    use std::path::Path;

    use sdk_lattice::{
        network::tunnel::{Result, WindowsBackend},
        runtime::native::Reactor,
    };

    // Type-check the public boundary without loading a DLL or opening a device.
    let _: unsafe fn(Reactor, &Path) -> Result<WindowsBackend> = WindowsBackend::with_reactor;
}
