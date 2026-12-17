#![cfg(all(
    feature = "runtime-materia-pool",
    feature = "native-async",
    feature = "transport-native",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]

use std::{
    alloc::Layout,
    future::Future,
    net::UdpSocket as Sender,
    pin::pin,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use sdk_lattice::{
    network::transport::{
        NativeProvider,
        platform::{UdpBind, UdpSocket},
    },
    runtime::{memory::AsyncSlabPool, native::Runtime},
};

#[test]
fn async_pool_recycles_udp_storage_only_after_the_last_view() {
    let mut runtime = Runtime::new().unwrap();
    let provider = NativeProvider::new(runtime.handle().reactor().clone());
    let pool = AsyncSlabPool::new(Layout::from_size_align(32, 64).unwrap(), 1).unwrap();
    let sender = Sender::bind("127.0.0.1:0").unwrap();

    let (received, storage) = runtime
        .block_on_until(Instant::now() + Duration::from_secs(5), async {
            let lease = pool.acquire().await.unwrap();
            let storage = lease.as_ref().as_ptr();
            let socket = UdpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
                .await
                .unwrap();
            sender
                .send_to(b"sdk packet", socket.local_addr().unwrap())
                .unwrap();
            let (received, meta) = socket.recv_from_owned(lease).await.unwrap();
            assert_eq!(meta.peer, sender.local_addr().unwrap());
            assert!(!meta.truncated);
            (received, storage)
        })
        .unwrap();

    assert_eq!(received.as_ref(), b"sdk packet");
    assert_eq!(received.as_ref().as_ptr(), storage);
    let mut shared = received.share();
    let prefix = shared.split_to(3).unwrap();
    drop(shared);

    let mut waiting = pin!(pool.acquire());
    let mut task = Context::from_waker(Waker::noop());
    assert_eq!(pool.available(), 0);
    assert!(waiting.as_mut().poll(&mut task).is_pending());
    assert_eq!(prefix.as_ref(), b"sdk");

    drop(prefix);
    let Poll::Ready(Ok(reused)) = waiting.as_mut().poll(&mut task) else {
        panic!("dropping the last datagram view must return the lease");
    };
    assert_eq!(reused.as_ref().as_ptr(), storage);
    assert_eq!(reused.as_ref(), &[0; 32]);
}
