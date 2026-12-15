#![cfg(feature = "http3-wire")]

use sdk_lattice::protocols::http::http3_wire::{
    ControlOpening, ControlSettings, FrameRef, UnidirectionalType,
};

#[test]
fn http3_wire_profile_can_exchange_initial_settings_without_a_quic_provider() {
    let outgoing = ControlOpening::new(Some(16_384)).unwrap();
    let (kind, frames) = UnidirectionalType::parse(outgoing.as_bytes()).unwrap();
    assert_eq!(kind, UnidirectionalType::Control);
    let (frame, remaining) = FrameRef::parse(frames, 16).unwrap().unwrap();
    assert!(remaining.is_empty());

    let mut incoming = ControlSettings::default();
    incoming.accept(frame, 2).unwrap();
    let peer = incoming.peer().unwrap();
    assert_eq!(peer.max_field_section_size(), Some(16_384));
    assert_eq!(peer.qpack_max_table_capacity(), 0);
}
