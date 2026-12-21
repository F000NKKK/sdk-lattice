#![cfg(feature = "tunnel-ndp")]

use sdk_lattice::network::{
    ip::{
        ipv6::{
            Ipv6PacketMut,
            icmp::ndp::{self, DefaultRouter, MessageFields, RoutePreference, RouterAdvertisement},
        },
        model::{Ipv6Address, Ipv6Network, Ipv6PrefixLength},
        neighbor_discovery::{InterfaceUpdates, NeighborLease, ReceiveError, RouteLease},
    },
    ipv6_ingress::EthernetIpv6Ingress,
    link::{
        ethernet::{self, EtherType, VlanTag},
        model::MacAddress,
    },
    tunnel::{MateriaPool, PooledPacketSource},
};
use std::{
    alloc::Layout,
    num::NonZeroU16,
    time::{Duration, Instant},
};

mod support;
use support::{complete, loopback};

const GATEWAY: Ipv6Address = Ipv6Address::new([0xfe80, 0, 0, 0, 0, 0, 0, 1]);
const LOCAL: Ipv6Address = Ipv6Address::new([0xfe80, 0, 0, 0, 0, 0, 0, 2]);
const INTERNET: Ipv6Address = Ipv6Address::new([0x2001, 0xdb8, 1, 2, 0, 0, 0, 1]);
const GATEWAY_MAC: MacAddress = MacAddress::new([2, 0, 0, 0, 0, 1]);
const LOCAL_MAC: MacAddress = MacAddress::new([2, 0, 0, 0, 0, 2]);

fn packet<'a>(out: &'a mut [u8], tags: &[VlanTag], fields: MessageFields) -> &'a [u8] {
    let len = match fields {
        MessageFields::RouterAdvertisement(_) => 16,
        MessageFields::NeighborAdvertisement { .. } => 32,
        _ => panic!("test requires an advertisement"),
    };
    let frame = &mut out[..14 + tags.len() * 4 + 40 + len];
    let payload =
        ethernet::encode_header(frame, LOCAL_MAC, GATEWAY_MAC, tags, EtherType::IPV6).unwrap();
    let mut ip = Ipv6PacketMut::encode(payload, len, GATEWAY, LOCAL, 58, 255).unwrap();
    let body = ip.payload_mut();
    body.fill(0);
    if len == 32 {
        body[26..32].copy_from_slice(&GATEWAY_MAC.octets());
        assert!(ndp::encode_link_layer_address(&mut body[24..], true));
    }
    assert!(ndp::encode_message(body, fields, GATEWAY, LOCAL));
    frame
}

fn advertise_route() -> MessageFields {
    MessageFields::RouterAdvertisement(RouterAdvertisement {
        current_hop_limit: 64,
        managed: false,
        other: false,
        default_router: Some(DefaultRouter {
            lifetime: NonZeroU16::new(30).unwrap(),
            preference: RoutePreference::High,
        }),
        reachable_time: 0,
        retrans_timer: 0,
    })
}

fn advertise_neighbor(router: bool) -> MessageFields {
    MessageFields::NeighborAdvertisement {
        target: GATEWAY,
        router,
        solicited: true,
        override_flag: true,
    }
}

fn trusted(mac: MacAddress, ipv6: Ipv6Address) -> bool {
    mac == GATEWAY_MAC && ipv6 == GATEWAY
}

fn fixture() -> ([RouteLease; 1], [NeighborLease; 1], [VlanTag; 2]) {
    let default = Ipv6Network::new(Ipv6Address::new([0; 8]), Ipv6PrefixLength::new(0).unwrap());
    (
        [RouteLease::new(GATEWAY, default).unwrap()],
        [NeighborLease::new(LOCAL, GATEWAY, Duration::from_secs(30)).unwrap()],
        [
            VlanTag::new(EtherType::SERVICE_VLAN, 12).unwrap(),
            VlanTag::new(EtherType::VLAN, 93).unwrap(),
        ],
    )
}

#[test]
fn same_vlan_loopback_refreshes_route_and_neighbor_and_handles_router_demotion() {
    let (port, peer) = loopback();
    let pool = MateriaPool::new(Layout::from_size_align(192, 64).unwrap(), 1).unwrap();
    let slot = pool.try_acquire().unwrap();
    let base = slot.as_ref().as_ptr();
    drop(slot);
    let source = PooledPacketSource::new(&port, &pool).unwrap();
    let (mut routes, mut neighbors, tags) = fixture();
    let mut ingress = EthernetIpv6Ingress::new(&source, &tags, &mut routes, &mut neighbors);
    let mut buffer = [0; 128];

    let recognized = [
        VlanTag::new(EtherType::SERVICE_VLAN, 12 | 0x3000).unwrap(), // PCP/DEI not part of VLAN ID.
        tags[1],
    ];
    let frame = packet(&mut buffer, &recognized, advertise_route());
    peer.send(frame).unwrap();
    let received = complete(ingress.recv(trusted)).unwrap();
    assert_eq!(received.frame.as_ref().as_ptr(), base);
    assert_eq!(received.frame.as_ref(), frame);
    assert_eq!(received.updates.unwrap().routes_changed, 1);
    drop(received);
    assert_eq!(
        ingress
            .route(INTERNET, Instant::now(), |_| true)
            .unwrap()
            .router,
        GATEWAY
    );
    assert!(
        ingress
            .route(INTERNET, Instant::now() + Duration::from_secs(31), |_| true)
            .is_none()
    );

    for (router, expected_routes) in [(true, 0), (false, 1)] {
        let frame = packet(&mut buffer, &tags, advertise_neighbor(router));
        ingress.neighbors_mut()[0].expect_advertisement(Instant::now() + Duration::from_secs(2));
        peer.send(frame).unwrap();
        let received = complete(ingress.recv(trusted)).unwrap();
        assert_eq!(received.frame.as_ref().as_ptr(), base);
        assert_eq!(
            received.updates.unwrap(),
            InterfaceUpdates {
                routes_changed: expected_routes,
                neighbor_changed: true,
            }
        );
        let neighbor = ingress.neighbors_mut()[0].current(Instant::now()).unwrap();
        assert_eq!(neighbor.ethernet_address, GATEWAY_MAC.octets());
        assert!(neighbor.reachable);
        assert_eq!(neighbor.router, router);
    }
    assert!(ingress.route(INTERNET, Instant::now(), |_| true).is_none());
}

#[test]
fn wrong_vlan_untrusted_or_invalid_frames_preserve_the_owner_and_state() {
    let (port, peer) = loopback();
    let pool = MateriaPool::new(Layout::from_size_align(192, 64).unwrap(), 1).unwrap();
    let source = PooledPacketSource::new(&port, &pool).unwrap();
    let (mut routes, mut neighbors, tags) = fixture();
    let mut ingress = EthernetIpv6Ingress::new(&source, &tags, &mut routes, &mut neighbors);
    let mut buffer = [0; 128];
    let other = [tags[0], VlanTag::new(EtherType::VLAN, 94).unwrap()];
    let too_deep = [tags[0], tags[1], tags[1]];
    for alien in [&other[..], &tags[..1], &too_deep[..], &[]] {
        let frame = packet(&mut buffer, alien, advertise_route());
        peer.send(frame).unwrap();
        let received =
            complete(ingress.recv(|_, _| panic!("another VLAN is not authorized"))).unwrap();
        assert_eq!(received.frame.as_ref(), frame);
        assert_eq!(received.updates, Ok(InterfaceUpdates::default()));
    }
    let frame = packet(&mut buffer, &tags, advertise_route());
    peer.send(frame).unwrap();
    let received = complete(ingress.recv(|_, _| false)).unwrap();
    assert_eq!(received.frame.as_ref(), frame);
    assert_eq!(received.updates, Ok(InterfaceUpdates::default()));
    drop(received);

    let frame_len = packet(&mut buffer, &tags, advertise_route()).len();
    buffer[14 + 8 + 40 + 2] ^= 1; // ICMP checksum.
    peer.send(&buffer[..frame_len]).unwrap();
    let received = complete(ingress.recv(trusted)).unwrap();
    assert_eq!(received.frame.as_ref(), &buffer[..frame_len]);
    assert!(matches!(
        received.updates,
        Err(ReceiveError::InvalidMessage(_))
    ));
    assert!(ingress.route(INTERNET, Instant::now(), |_| true).is_none());
    assert!(ingress.neighbors_mut()[0].current(Instant::now()).is_none());
}
