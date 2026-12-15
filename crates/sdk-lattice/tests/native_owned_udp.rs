#![cfg(all(
    feature = "memory-aligned-pool",
    feature = "native-async",
    feature = "transport-native",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]

use std::{
    alloc::Layout,
    net::UdpSocket as Sender,
    num::NonZeroUsize,
    time::{Duration, Instant},
};

use sdk_lattice::{
    memory::native::AlignedPool,
    network::transport::{
        NativeProvider,
        platform::{UdpBind, UdpSocket},
    },
    runtime::native::Runtime,
};

#[test]
fn native_udp_writes_into_an_sdk_materia_lease_without_copying() {
    let mut runtime = Runtime::new().unwrap();
    let provider = NativeProvider::new(runtime.handle().reactor().clone());
    let pool =
        AlignedPool::new(Layout::from_size_align(32, 64).unwrap(), NonZeroUsize::MIN).unwrap();
    let lease = pool.try_acquire().unwrap().unwrap();
    let pointer = lease.as_ref().as_ptr();
    let sender = Sender::bind("127.0.0.1:0").unwrap();
    let sender_address = sender.local_addr().unwrap();

    let (received, meta) = runtime
        .block_on_until(Instant::now() + Duration::from_secs(5), async {
            let socket = UdpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
                .await
                .unwrap();
            sender
                .send_to(b"sdk packet", socket.local_addr().unwrap())
                .unwrap();
            socket.recv_from_owned(lease).await.unwrap()
        })
        .unwrap();

    assert_eq!(meta.peer, sender_address);
    assert!(!meta.truncated);
    assert_eq!(received.as_ref(), b"sdk packet");
    assert_eq!(received.as_ref().as_ptr(), pointer);
    let mut shared = received.share();
    let prefix = shared.split_to(3).unwrap();
    drop(shared);
    assert!(pool.try_acquire().unwrap().is_none());
    assert_eq!(prefix.as_ref(), b"sdk");
    drop(prefix);
    let recycled = pool.try_acquire().unwrap().unwrap();
    assert_eq!(recycled.as_ref().as_ptr(), pointer);
    assert!(recycled.as_ref().iter().all(|&b| b == 0));
}
