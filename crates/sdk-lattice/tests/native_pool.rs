#![cfg(all(
    feature = "native-async",
    feature = "transport-native",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]

use std::{num::NonZeroUsize, sync::mpsc, thread, time::Duration};

use sdk_lattice::{
    network::transport::{
        NativeProvider,
        platform::{UdpBind, UdpSocket},
    },
    runtime::{executor::TaskSpawner, native::ThreadPool, runtime::oneshot},
};

#[test]
fn sdk_pool_and_transport_share_native_reactors_on_two_workers() {
    let owner = ThreadPool::new(NonZeroUsize::new(2).unwrap()).unwrap();
    let pool = owner.handle();
    let server = pool.next_worker().unwrap();
    let client = pool.next_worker().unwrap();
    let (listen, address) = oneshot::channel();
    let (done, completed) = mpsc::channel();
    let server_done = done.clone();

    let provider = NativeProvider::new(server.reactor().clone());
    server.spawn_task(async move {
        let socket = UdpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        listen.send(socket.local_addr().unwrap()).unwrap();
        let mut bytes = [0; 8];
        let packet = socket.recv_from(&mut bytes).await.unwrap();
        assert!(!packet.truncated);
        assert_eq!(&bytes[..packet.len], b"ask");
        socket.send_to(b"ack", packet.peer).await.unwrap();
        server_done.send(thread::current().id()).unwrap();
    });

    let provider = NativeProvider::new(client.reactor().clone());
    client.spawn_task(async move {
        let socket = UdpBind::bind(&provider, "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let peer = address.await.unwrap();
        socket.send_to(b"ask", peer).await.unwrap();
        let mut bytes = [0; 8];
        let packet = socket.recv_from(&mut bytes).await.unwrap();
        assert_eq!(packet.peer, peer);
        assert!(!packet.truncated);
        assert_eq!(&bytes[..packet.len], b"ack");
        done.send(thread::current().id()).unwrap();
    });

    let limit = Duration::from_secs(5);
    assert_ne!(
        completed.recv_timeout(limit).unwrap(),
        completed.recv_timeout(limit).unwrap()
    );
    owner.shutdown().unwrap();
}
