#![cfg(any(feature = "http2", feature = "http-hpack"))]

#[cfg(feature = "http-hpack")]
#[test]
fn hpack_can_be_selected_independently() {
    let _ = sdk_lattice::protocols::http::hpack::Error::Truncated;
}

#[cfg(feature = "http2")]
#[test]
fn http2_and_hpack_reexports_share_types() {
    use sdk_lattice::protocols::http::{hpack, http2};

    let error: hpack::Error = http2::hpack::Error::Truncated;
    assert_eq!(error, hpack::Error::Truncated);
    assert_eq!(http2::DEFAULT_MAX_FRAME_SIZE, 16_384);
}
