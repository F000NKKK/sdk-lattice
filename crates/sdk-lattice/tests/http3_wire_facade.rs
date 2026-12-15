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

#[test]
fn http3_wire_exposes_static_qpack_without_a_quic_provider() {
    use sdk_lattice::protocols::http::http3_wire::qpack::{Field, Limits, decode, encode};

    let limits = Limits {
        encoded: 4,
        decoded: 32 + 7 + 4 + 32 + 12 + 23,
    };
    let fields = [
        Field::new(b":method", b"POST", false),
        Field::new(b"content-type", b"application/dns-message", false),
    ];
    let mut payload = Vec::new();
    encode(&mut payload, &fields, limits).unwrap();
    assert_eq!(payload, [0, 0, 0xd4, 0xec]);
    assert_eq!(decode(&payload, limits).unwrap(), fields);
}

#[cfg(feature = "http3")]
#[test]
fn http3_client_profile_preserves_the_wire_api() {
    use sdk_lattice::protocols::http::{http3::Http3Client, model::Version};
    let endpoint = "127.0.0.1:443".parse().unwrap();
    let _client = Http3Client::new((), (), endpoint, "localhost", "localhost");
    assert_ne!(Version::Http3, Version::Http2);
}
