#![cfg(feature = "tunnel")]

use sdk_lattice::network::tunnel::{Capability, CapabilityProvider, Tunnel};

struct Local;

impl CapabilityProvider for Local {
    type Set = Capability;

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
fn native_darwin_tunnel_uses_the_sdk_reactor_and_reports_tap_support() {
    let runtime = sdk_lattice::runtime::native::Runtime::new().unwrap();
    let tunnel = Tunnel::with_reactor(runtime.handle().reactor().clone());
    assert!(tunnel.capabilities().contains(Capability::NATIVE_ASYNC));
    assert!(tunnel.capabilities().contains(Capability::DEVICE_MUTATION));
    assert!(tunnel.capabilities().contains(Capability::TAP_DEVICES));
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

#[cfg(all(feature = "windows", feature = "runtime", target_os = "windows"))]
#[test]
#[ignore = "requires a trusted Wintun DLL and Windows administrator privileges"]
fn native_wintun_runs_on_an_sdk_worker_and_rearms_after_cancellation() {
    use std::{
        num::NonZeroUsize,
        path::Path,
        sync::{Arc, mpsc},
        time::{Duration, Instant},
    };

    use async_lattice::{
        executor::TaskSpawner,
        runtime::timer::{TimeoutResult, timeout_at},
    };
    use sdk_lattice::{
        network::tunnel::{DeviceConfig, DeviceConfigPatch, DeviceKind, WindowsBackend},
        runtime::native::ThreadPool,
    };

    let dll = std::env::var_os("WINTUN_TEST_DLL").expect("absolute trusted CI DLL");
    let pool = ThreadPool::new(NonZeroUsize::new(2).unwrap()).unwrap();
    let worker = pool.handle().next_worker().unwrap();
    // SAFETY: the test operator supplies the trusted Wintun 0.14.1 DLL;
    // CI downloads it from the official site.
    let backend =
        unsafe { WindowsBackend::with_reactor(worker.reactor().clone(), Path::new(&dll)) }.unwrap();
    let tunnel = Tunnel::new(backend);
    assert!(tunnel.capabilities().contains(Capability::NATIVE_ASYNC));
    assert!(!tunnel.capabilities().contains(Capability::TAP_DEVICES));
    let device = Arc::new(
        tunnel
            .open(DeviceConfig::new(DeviceKind::Tun).with_mtu(1400))
            .unwrap(),
    );
    let before = device.snapshot().unwrap();
    assert_eq!(before.mtu, 1400);
    let worker_device = Arc::clone(&device);
    let clock = worker.clone();
    let (done, result) = mpsc::channel();
    let _task = worker.spawn_task(async move {
        let mut packet = vec![0; 65535];
        for _ in 0..2 {
            let stop = Instant::now() + Duration::from_secs(3);
            loop {
                assert!(
                    Instant::now() < stop,
                    "could not observe an empty Wintun ring"
                );
                let mut lens = [0];
                let mut bufs = [packet.as_mut_slice()];
                match timeout_at(
                    &clock,
                    Instant::now() + Duration::from_millis(100),
                    worker_device.recv_batch_async(&mut bufs, &mut lens),
                )
                .await
                {
                    TimeoutResult::Elapsed => break,
                    TimeoutResult::Value(Ok(1)) => assert!(lens[0] <= packet.len()),
                    other => panic!("unexpected native read: {other:?}"),
                }
            }
        }
        done.send(()).unwrap();
    });
    result.recv_timeout(Duration::from_secs(10)).unwrap();
    device
        .apply(DeviceConfigPatch::new(before.id, None, Some(1300)).unwrap())
        .unwrap();
    let after = device.snapshot().unwrap();
    assert_eq!(after.id, before.id);
    assert_eq!(after.name, before.name);
    assert_eq!(after.mtu, 1300);
    drop(device);
    pool.shutdown().unwrap();
}
