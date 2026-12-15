#![cfg(feature = "quic")]

use async_lattice::io::{AsyncRead, AsyncWrite, write_all};
use sdk_lattice::protocols::quic::{
    model::{ApplicationErrorCode, Direction, EndpointRole, StreamId},
    platform::{Bidirectional, ReceiveStream, SendStream},
};
use std::{
    future::Future,
    io,
    pin::pin,
    task::{Context, Poll, Waker},
};

struct WriteHalf(StreamId, Vec<u8>);

impl AsyncWrite for WriteHalf {
    async fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.1.extend_from_slice(data);
        Ok(data.len())
    }
    async fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl SendStream for WriteHalf {
    fn id(&self) -> StreamId {
        self.0
    }
    async fn finish(self) -> io::Result<()> {
        Ok(())
    }
    fn reset(self, _: ApplicationErrorCode) -> io::Result<()> {
        Ok(())
    }
}

struct ReadHalf(StreamId, &'static [u8]);

impl AsyncRead for ReadHalf {
    async fn read_append(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        let n = self.1.len().min(buf.capacity() - buf.len());
        buf.extend_from_slice(&self.1[..n]);
        self.1 = &self.1[n..];
        Ok(n)
    }
}

impl ReceiveStream for ReadHalf {
    fn id(&self) -> StreamId {
        self.0
    }
    fn stop(self, _: ApplicationErrorCode) -> io::Result<()> {
        Ok(())
    }
}

fn immediate<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("in-memory fixture unexpectedly needed a runtime"),
    }
}

#[test]
fn quic_directions_implement_the_same_io_traits_exported_by_the_sdk() -> io::Result<()> {
    let stream = StreamId::from_parts(3, EndpointRole::Client, Direction::Bidirectional).unwrap();
    let halves: Bidirectional<WriteHalf, ReadHalf> =
        (WriteHalf(stream, Vec::new()), ReadHalf(stream, b"reply"));
    let (mut send, mut receive) = halves;
    assert_eq!(send.id(), receive.id());
    assert_eq!(send.id().get(), 12);
    immediate(write_all(&mut send, b"request"))?;
    assert_eq!(send.1, b"request");
    immediate(send.finish())?;
    let mut buffer = Vec::with_capacity(8);
    assert_eq!(immediate(receive.read_append(&mut buffer))?, 5);
    assert_eq!(buffer, b"reply");
    assert_eq!(immediate(receive.read_append(&mut buffer))?, 0);
    Ok(())
}

#[test]
fn the_sdk_uses_quic_wire_values_for_its_checked_stream_ids() {
    use sdk_lattice::protocols::quic::model::{VarInt, VarIntWidth};

    let id = StreamId::from_parts(32, EndpointRole::Server, Direction::Unidirectional).unwrap();
    let mut buffer = [0x55; 6];
    let encoded = VarInt::from(id);
    assert_eq!(encoded.encode(&mut buffer).unwrap().len(), 4);
    let (decoded, width, tail) = VarInt::decode(&buffer).unwrap();
    assert_eq!(width, VarIntWidth::Two);
    assert_eq!(StreamId::from(decoded), id);
    assert_eq!(tail, &[0x55; 4]);
}

#[test]
fn the_sdk_exposes_only_the_invariant_quic_prefix_before_version_specific_io() {
    use sdk_lattice::protocols::quic::wire::{LongHeaderRef, VERSION_1};
    let packet = [0xc0, 0, 0, 0, 1, 2, 0x11, 0x22, 1, 0x33, 0xf0];
    let header = LongHeaderRef::parse(&packet)
        .unwrap()
        .validate_v1_ids()
        .unwrap();
    assert_eq!(header.version(), VERSION_1);
    assert_eq!(header.destination_id(), &[0x11, 0x22]);
    assert_eq!(header.source_id(), &[0x33]);
    assert_eq!(header.remainder().as_ptr(), packet[10..].as_ptr());
}

#[test]
fn short_header_uses_connection_context_without_copying() {
    use sdk_lattice::protocols::quic::wire::ShortHeaderRef;

    let packet = [0x40, 0xff, 0x01, 0x9a];
    let view = ShortHeaderRef::parse_v1(&packet, 2).unwrap();
    assert_eq!(view.destination_id(), &packet[1..3]);
    assert_eq!(view.remainder().as_ptr(), packet[3..].as_ptr());
}

#[test]
fn restores_truncated_packet_number_through_sdk() {
    use sdk_lattice::protocols::quic::model::{PacketNumber, PacketNumberWidth};

    let (number, rest) = PacketNumber::decode(
        &[0x02, 0x10],
        PacketNumberWidth::One,
        PacketNumber::new(0xfe),
    )
    .unwrap();
    assert_eq!(number.get(), 0x102);
    assert_eq!(rest, &[0x10]);
}

#[test]
fn reads_handshake_data_through_the_sdk_frame_facade() {
    use sdk_lattice::protocols::quic::wire::FrameRef;

    let packet = [6, 0, 1, 0x16, 1];
    let (frame, suffix) = FrameRef::parse(&packet).unwrap();
    let FrameRef::Crypto { offset, data } = frame else {
        panic!("expected CRYPTO");
    };
    assert_eq!(offset.get(), 0);
    assert_eq!(data.as_ptr(), packet[3..].as_ptr());
    assert_eq!(FrameRef::parse(suffix), Ok((FrameRef::Ping, &[][..])));
}

#[test]
fn reads_stream_data_without_copying_through_sdk() {
    use sdk_lattice::protocols::quic::wire::FrameRef;

    let bytes = [0x0f, 4, 8, 2, b'o', b'k', 1];
    let (frame, remaining) = FrameRef::parse(&bytes).unwrap();
    let FrameRef::Stream {
        id,
        offset,
        data,
        fin,
    } = frame
    else {
        panic!("expected stream data");
    };
    assert_eq!((id.get(), offset.get(), fin), (4, 8, true));
    assert_eq!(data.as_ptr(), bytes[4..].as_ptr());
    assert_eq!(FrameRef::parse(remaining), Ok((FrameRef::Ping, &[][..])));
}

#[test]
fn reads_acknowledged_packet_ranges_through_sdk() {
    use sdk_lattice::protocols::quic::wire::{AckRange, FrameRef};

    let (FrameRef::Ack(frame), remaining) = FrameRef::parse(&[2, 8, 0, 1, 1, 0, 0, 1]).unwrap()
    else {
        panic!("expected ACK")
    };
    assert_eq!(
        frame.ranges().collect::<Vec<_>>(),
        [
            AckRange {
                smallest: 7,
                largest: 8
            },
            AckRange {
                smallest: 5,
                largest: 5
            }
        ]
    );
    assert_eq!(FrameRef::parse(remaining), Ok((FrameRef::Ping, &[][..])));
}

#[test]
fn round_trips_ack_encoding_through_sdk() {
    use sdk_lattice::protocols::quic::{
        model::VarInt,
        wire::{AckRange, FrameRef, ack_encoded_len, encode_ack},
    };

    let ranges = [AckRange {
        smallest: 6,
        largest: 8,
    }];
    let mut buffer = [0xaa; 16];
    let len = ack_encoded_len(&ranges, VarInt::ZERO, None).unwrap();
    let tail = encode_ack(&ranges, VarInt::ZERO, None, &mut buffer).unwrap();
    assert!(tail.iter().all(|&byte| byte == 0xaa));
    let (FrameRef::Ack(frame), &[]) = FrameRef::parse(&buffer[..len]).unwrap() else {
        panic!("expected exactly one acknowledgment")
    };
    assert_eq!(frame.ranges().collect::<Vec<_>>(), ranges);
}

#[test]
fn turns_retained_packet_history_into_ack_through_sdk() {
    use sdk_lattice::protocols::quic::{
        model::{AckAdmission, AckHistory, PacketNumber, VarInt},
        wire::{AckRange, FrameRef, encode_ack},
    };

    let mut history = AckHistory::<4>::new();
    for number in [9, 5, 6, 8] {
        assert_eq!(
            history.record(PacketNumber::new(number).unwrap()),
            AckAdmission::New
        );
    }
    assert_eq!(
        history.record(PacketNumber::new(8).unwrap()),
        AckAdmission::Duplicate
    );
    let mut bytes = [0; 32];
    let remaining = encode_ack(history.ranges(), VarInt::ZERO, None, &mut bytes)
        .unwrap()
        .len();
    let (FrameRef::Ack(frame), &[]) = FrameRef::parse(&bytes[..32 - remaining]).unwrap() else {
        panic!("expected exactly one acknowledgment")
    };
    assert_eq!(
        frame.ranges().collect::<Vec<_>>(),
        [
            AckRange {
                smallest: 8,
                largest: 9
            },
            AckRange {
                smallest: 5,
                largest: 6
            },
        ]
    );
}

#[test]
fn the_sdk_exposes_recovery_deadlines_without_starting_a_runtime() {
    use sdk_lattice::protocols::quic::model::{
        AckDelayPolicy, AckRange, PacketNumber, PacketNumberSpace, ProbeBackoff, ProbePhase,
        RecoveryAction, RecoveryDeadline, RecoveryTimers, RttEstimator, RttSample, SentPacket,
        SentPackets, SpaceTimers,
    };
    use std::time::Duration;

    let ms = Duration::from_millis;
    let mut sent = SentPackets::new(2);
    for (number, timestamp) in [(0, ms(9)), (1, ms(10))] {
        sent.record_ack_eliciting_send(SentPacket {
            number: PacketNumber::new(number).unwrap(),
            sent_at: timestamp,
        })
        .unwrap();
    }
    let mut backoff = ProbeBackoff::default();
    backoff.probe_sent();
    let evidence = sent
        .apply_ack_with_evidence(
            [AckRange {
                smallest: 1,
                largest: 1,
            }]
            .into_iter(),
            |packet| assert_eq!(packet.number.get(), 1),
        )
        .unwrap();
    let mut rtt = RttEstimator::default();
    let now = ms(26);
    rtt.observe(
        RttSample::from_ack(
            now,
            evidence.largest_newly_acked.map(|p| p.sent_at),
            evidence.newly_acked_ack_eliciting,
        )
        .unwrap(),
        Duration::ZERO,
        AckDelayPolicy::Ignore,
    );
    backoff.acknowledged(evidence.largest_newly_acked.is_some(), true);
    assert_eq!(backoff.exponent(), 0);
    let loss_at = sent.detect_losses(now, rtt.loss_thresholds(ms(1)), |_, _| {
        panic!("packet is not yet due for a loss check")
    });
    let timers = RecoveryTimers {
        handshake: SpaceTimers::from_journal(&sent, loss_at),
        ..RecoveryTimers::default()
    };
    assert_eq!(
        timers.next_deadline(now, &rtt, ms(1), ProbePhase::Handshake, backoff.exponent()),
        Some(RecoveryDeadline {
            space: PacketNumberSpace::Handshake,
            at: ms(27),
            action: RecoveryAction::DetectLoss,
        })
    );
    assert_eq!(sent.outstanding().len(), 1);
}
