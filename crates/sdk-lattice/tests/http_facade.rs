#![cfg(feature = "http1")]

use std::{
    future::{Future, pending, poll_fn},
    io,
    pin::pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use sdk_lattice::{
    http::{
        http1::Http1Client,
        model::{Method, Request, RequestTarget, Response, Version},
        platform::{DirectDriver, HttpClient, OpenedStream, StreamProvider},
    },
    runtime::{
        io::{AsyncRead, AsyncWrite},
        runtime::timer::Clock,
    },
};

struct FixedClock(Instant);
impl Clock for FixedClock {
    fn now(&self) -> Instant {
        self.0
    }
    fn sleep_until(&self, _: Instant) -> impl Future<Output = ()> + Send + '_ {
        pending()
    }
}

#[derive(Default)]
struct Exchange {
    request: Vec<u8>,
    flushed: bool,
    waiting: Option<Waker>,
}

struct Writer(Arc<Mutex<Exchange>>);
impl AsyncWrite for Writer {
    async fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().request.extend_from_slice(data);
        Ok(data.len())
    }

    async fn flush(&mut self) -> io::Result<()> {
        let waker = {
            let mut s = self.0.lock().unwrap();
            s.flushed = true;
            s.waiting.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
        Ok(())
    }
}

struct Reader {
    exchange: Arc<Mutex<Exchange>>,
    response: &'static [u8],
}
impl AsyncRead for Reader {
    async fn read_append(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        poll_fn(|cx| {
            let mut state = self.exchange.lock().unwrap();
            if !state.flushed {
                state.waiting = Some(cx.waker().clone());
                return Poll::Pending;
            }
            let n = self.response.len().min(buf.capacity() - buf.len());
            buf.extend_from_slice(&self.response[..n]);
            self.response = &self.response[n..];
            Poll::Ready(Ok(n))
        })
        .await
    }
}

#[derive(Default)]
struct Provider(Arc<Mutex<Exchange>>);
impl StreamProvider for Provider {
    type Reader = Reader;
    type Writer = Writer;
    type Driver = DirectDriver;
    async fn open(&self) -> io::Result<OpenedStream<Reader, Writer, DirectDriver>> {
        Ok(OpenedStream::direct(
            Reader {
                exchange: Arc::clone(&self.0),
                response: b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
            },
            Writer(Arc::clone(&self.0)),
        ))
    }
}

fn complete<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..64 {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
    panic!("in-memory exchange did not complete");
}

fn send(client: &impl HttpClient, deadline: Instant, max: usize) -> io::Result<Response> {
    let mut request = Request::new(
        Method::new("GET")?,
        RequestTarget::new("/health")?,
        Vec::new(),
    );
    request
        .headers
        .insert("host", b"example.invalid".as_slice())?;
    complete(client.execute(request, deadline, max))
}

#[test]
fn http1_exchange_only_uses_sdk_types_and_async_lattice_traits() -> io::Result<()> {
    let clock = Instant::now();
    for max in [1, 2] {
        let provider = Provider::default();
        let recorder = Arc::clone(&provider.0);
        let client = Http1Client::new(provider, FixedClock(clock));
        let result = send(&client, clock + Duration::from_secs(1), max);
        if max == 1 {
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        } else {
            let response = result?;
            assert_eq!(response.status.as_u16(), 200);
            assert_eq!(response.version, Version::Http11);
            assert_eq!(response.body, b"ok");
        }
        let state = recorder.lock().unwrap();
        assert!(state.request.starts_with(b"GET /health HTTP/1.1\r\n"));
        assert!(state.flushed);
    }
    Ok(())
}

#[test]
fn an_expired_sdk_request_does_not_send_bytes() {
    let clock = Instant::now();
    let provider = Provider::default();
    let recorder = Arc::clone(&provider.0);
    let client = Http1Client::new(provider, FixedClock(clock));
    assert_eq!(
        send(&client, clock, 2).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    let state = recorder.lock().unwrap();
    assert!(state.request.is_empty());
    assert!(!state.flushed);
}

#[cfg(all(feature = "native-async", target_os = "linux"))]
#[test]
fn sdk_native_runtime_can_drive_socket_io_without_a_second_runtime() -> io::Result<()> {
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
    };

    let mut runtime = sdk_lattice::runtime::native::Runtime::new()?;
    let (reader, mut peer) = UnixStream::pair()?;
    reader.set_nonblocking(true)?;
    let reader = runtime.handle().reactor().register(reader)?;
    peer.write_all(b"a")?;
    let mut bytes = [0; 1];
    let deadline = Instant::now() + Duration::from_secs(2);
    assert_eq!(
        runtime.block_on_until(
            deadline,
            reader.read_with(|mut socket| socket.read(&mut bytes))
        )??,
        1
    );
    assert_eq!(&bytes, b"a");
    Ok(())
}

#[cfg(feature = "https")]
mod https {
    use super::*;
    use sdk_lattice::{
        http::http1::TlsProvider,
        tls::{
            model::TlsVersion,
            platform::{ClientHandshake, DuplexTlsSession, TlsSession},
        },
        transport::platform::{TcpConnection, TcpConnector},
    };
    use std::{future::Ready, net::SocketAddr};

    struct Connection(Arc<Mutex<Exchange>>, SocketAddr);

    impl TcpConnection for Connection {
        type Reader = Reader;
        type Writer = Writer;

        fn local_addr(&self) -> io::Result<SocketAddr> {
            Ok(([127, 0, 0, 1], 0).into())
        }

        fn peer_addr(&self) -> io::Result<SocketAddr> {
            Ok(self.1)
        }

        fn split(self) -> (Reader, Writer) {
            (
                Reader {
                    exchange: Arc::clone(&self.0),
                    response: b"",
                },
                Writer(self.0),
            )
        }
    }

    struct Connector(Arc<Mutex<Exchange>>);

    impl TcpConnector for Connector {
        type Connection = Connection;

        async fn connect(&self, remote: SocketAddr) -> io::Result<Connection> {
            Ok(Connection(Arc::clone(&self.0), remote))
        }
    }

    struct Rejected;

    impl ClientHandshake<Reader, Writer> for Rejected {
        type Session = NeverSession;

        async fn connect(&self, _: Reader, _: Writer) -> io::Result<Self::Session> {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "peer rejected by provider",
            ))
        }
    }

    enum NeverSession {}

    impl AsyncRead for NeverSession {
        async fn read_append(&mut self, _: &mut Vec<u8>) -> io::Result<usize> {
            match *self {}
        }
    }

    impl AsyncWrite for NeverSession {
        async fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            match *self {}
        }
        async fn flush(&mut self) -> io::Result<()> {
            match *self {}
        }
    }

    impl TlsSession for NeverSession {
        fn version(&self) -> TlsVersion {
            match *self {}
        }
        fn alpn(&self) -> Option<&[u8]> {
            match *self {}
        }
        async fn close(self) -> io::Result<()> {
            match self {}
        }
    }

    impl DuplexTlsSession for NeverSession {
        type Reader = Reader;
        type Writer = Writer;
        type Driver = Ready<io::Result<()>>;
        fn into_duplex(self) -> io::Result<(Reader, Writer, Self::Driver)> {
            match self {}
        }
    }

    #[test]
    fn rejected_tls_handshake_never_writes_plaintext() {
        let wire = Arc::new(Mutex::new(Exchange::default()));
        let provider = TlsProvider::new(
            Connector(Arc::clone(&wire)),
            ([127, 0, 0, 1], 443).into(),
            Rejected,
        );
        let now = Instant::now();
        let client = Http1Client::new(provider, FixedClock(now));
        let error = send(&client, now + Duration::from_secs(1), 32).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        let wire = wire.lock().unwrap();
        assert!(wire.request.is_empty());
        assert!(!wire.flushed);
    }
    #[cfg(feature = "dns-lattice-http")]
    #[test]
    fn native_doh_uses_the_sdk_https_client_and_keeps_its_deadline() {
        use sdk_lattice::dns::{
            core::Error as DnsError,
            upstream::{DohTransport, LatticeDohTransport},
        };

        let wire = Arc::new(Mutex::new(Exchange::default()));
        let provider = TlsProvider::new(
            Connector(Arc::clone(&wire)),
            ([127, 0, 0, 1], 443).into(),
            Rejected,
        );
        let client = Http1Client::new(provider, FixedClock(Instant::now()));
        let doh = LatticeDohTransport::new(client, "local.invalid", "/dns-query").unwrap();
        assert!(matches!(
            complete(doh.exchange(&[], Duration::ZERO, 512)),
            Err(DnsError::Timeout)
        ));
        assert!(matches!(
            complete(doh.exchange(&[], Duration::from_secs(1), 512)),
            Err(DnsError::Transport(_))
        ));
        assert!(wire.lock().unwrap().request.is_empty());
    }
}
