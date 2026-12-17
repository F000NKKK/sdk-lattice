#![cfg(all(feature = "link", feature = "ip"))]

use sdk_lattice::{
    network::ip::{ipv4::Ipv4PacketRef, ipv6::Ipv6PacketRef},
    network::link::ethernet::{EtherType, EthernetFrame, HEADER_LEN},
};

fn frame(kind: EtherType, packet: &[u8]) -> EthernetFrame<Vec<u8>> {
    let mut bytes = vec![0; HEADER_LEN];
    bytes[..6].copy_from_slice(&[0x02, 0, 0, 0, 0, 1]);
    bytes[6..12].copy_from_slice(&[0x02, 0, 0, 0, 0, 2]);
    bytes[12..14].copy_from_slice(&kind.get().to_be_bytes());
    bytes.extend_from_slice(packet);
    bytes.resize(60, 0);
    EthernetFrame::from_owner(bytes).expect("Ethernet II frame")
}

#[test]
fn padded_ethernet_ipv4_borrows_the_original_allocation() {
    let mut packet = [0; 24];
    packet[0] = 0x45;
    packet[3] = 24;
    packet[8] = 64;
    packet[9] = 253;
    packet[12..20].copy_from_slice(&[192, 0, 2, 1, 198, 51, 100, 2]);
    packet[20..].copy_from_slice(b"IPv4");
    let ethernet = frame(EtherType::IPV4, &packet);
    let view = ethernet.view().unwrap();
    assert_eq!(view.ether_type(), EtherType::IPV4);
    let ip = Ipv4PacketRef::parse(view.payload()).unwrap();
    let payload = ip.payload();
    assert_eq!(payload, b"IPv4");
    assert_eq!(ip.bytes().len(), packet.len());
    assert_eq!(ip.bytes().as_ptr(), view.payload().as_ptr());
    let payload_address = payload.as_ptr();
    let bytes = ethernet.into_owner();
    assert_eq!(bytes[HEADER_LEN + 20..].as_ptr(), payload_address);
}

#[test]
fn ethernet_ipv6_keeps_the_declared_payload_and_leaves_padding_outside() {
    let mut packet = [0; 44];
    packet[0] = 0x60;
    packet[5] = 4;
    packet[6] = 253;
    packet[7] = 64;
    packet[40..].copy_from_slice(b"IPv6");
    let ethernet = frame(EtherType::IPV6, &packet);
    let view = ethernet.view().unwrap();
    assert_eq!(view.ether_type(), EtherType::IPV6);
    let bytes = view.payload();
    let ip = Ipv6PacketRef::parse(bytes).unwrap();
    assert_eq!(ip.payload(), b"IPv6");
    assert_eq!(ip.bytes().len(), packet.len());
    assert_eq!(ip.payload().as_ptr(), bytes[40..].as_ptr());
    assert_eq!(ip.hop_limit(), 64);
}
