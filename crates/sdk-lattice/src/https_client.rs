//! HTTP/1.1 over a caller-provided TCP connector and explicitly trusted TLS.
use std::{io, net::SocketAddr, sync::Arc};

use async_lattice::runtime::timer::Clock;
use http_lattice::{
    http1::{Http1Client, TlsProvider},
    platform::HttpClient,
};
use tls_lattice::rustls::{
    ClientConfig, RootCertStore, RustlsClient,
    crypto::CryptoProvider,
    pki_types::{CertificateDer, ServerName},
};
use transport_lattice::platform::TcpConnector;

/// Builds HTTPS with Ring, without selecting a process-wide crypto provider.
///
/// Supply DER-encoded trust anchors and the expected peer name. The caller
/// supplies TCP, a clock, the destination address and a matching HTTP
/// authority. No network operation starts until the client is used.
#[cfg(feature = "https-tls-ring")]
pub fn ring<P: TcpConnector, C: Clock>(
    connector: P,
    clock: C,
    address: SocketAddr,
    peer: &str,
    roots_der: &[&[u8]],
) -> io::Result<impl HttpClient + use<P, C>> {
    // Ring is the explicitly requested classical provider; AWS-LC stays opt-in.
    #[allow(deprecated)]
    let crypto = tls_lattice::rustls::crypto::ring::default_provider();
    client(crypto, connector, clock, address, peer, roots_der)
}

/// Builds HTTPS with AWS-LC, without selecting a process-wide crypto provider.
///
/// Supply DER-encoded trust anchors and the expected peer name. The caller
/// supplies TCP, a clock, the destination address and a matching HTTP
/// authority. No network operation starts until the client is used.
#[cfg(feature = "https-tls-aws-lc")]
pub fn aws_lc<P: TcpConnector, C: Clock>(
    connector: P,
    clock: C,
    address: SocketAddr,
    peer: &str,
    roots_der: &[&[u8]],
) -> io::Result<impl HttpClient + use<P, C>> {
    client(
        tls_lattice::rustls::crypto::aws_lc_rs::default_provider(),
        connector,
        clock,
        address,
        peer,
        roots_der,
    )
}

fn client<P: TcpConnector, C: Clock>(
    crypto: CryptoProvider,
    connector: P,
    clock: C,
    address: SocketAddr,
    peer: &str,
    roots_der: &[&[u8]],
) -> io::Result<impl HttpClient + use<P, C>> {
    let backend = handshake(crypto, peer, roots_der)?;
    Ok(Http1Client::new(
        TlsProvider::new(connector, address, backend),
        clock,
    ))
}

fn handshake(crypto: CryptoProvider, peer: &str, roots_der: &[&[u8]]) -> io::Result<RustlsClient> {
    let invalid_input = |error| io::Error::new(io::ErrorKind::InvalidInput, error);
    let name = ServerName::try_from(peer.to_owned())
        .map_err(|_| invalid_input("invalid TLS peer name"))?;
    if roots_der.is_empty() {
        return Err(invalid_input("HTTPS requires explicit trust anchors"));
    }
    let mut store = RootCertStore::empty();
    for root in roots_der {
        store
            .add(CertificateDer::from(*root))
            .map_err(|_| invalid_input("invalid DER trust anchor"))?;
    }
    let mut config = ClientConfig::builder_with_provider(Arc::new(crypto))
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(store)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(RustlsClient::new(Arc::new(config), name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tls_lattice::rustls::crypto;

    fn rejects_invalid_trust_configuration(provider: fn() -> CryptoProvider) {
        for (peer, roots) in [
            ("invalid name", &[&b"not a certificate"[..]][..]),
            ("localhost", &[][..]),
            ("localhost", &[&b"not a certificate"[..]][..]),
        ] {
            let error = handshake(provider(), peer, roots).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
    }

    #[cfg(feature = "https-tls-ring")]
    #[test]
    fn ring_rejects_bad_trust_before_any_io() {
        // This profile deliberately uses the explicitly selected Ring backend.
        #[allow(deprecated)]
        let provider = crypto::ring::default_provider;
        rejects_invalid_trust_configuration(provider);
    }

    #[cfg(feature = "https-tls-aws-lc")]
    #[test]
    fn aws_lc_rejects_bad_trust_before_any_io() {
        rejects_invalid_trust_configuration(crypto::aws_lc_rs::default_provider);
    }
}
