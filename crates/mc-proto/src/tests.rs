use crate::buf::PacketBuf;
use crate::frame;
use std::io::Cursor;

// Official VarInt test vectors from the protocol wiki
#[test]
fn varint_known_vectors() {
    let cases: &[(i32, &[u8])] = &[
        (0, &[0x00]),
        (1, &[0x01]),
        (2, &[0x02]),
        (127, &[0x7f]),
        (128, &[0x80, 0x01]),
        (255, &[0xff, 0x01]),
        (25565, &[0xdd, 0xc7, 0x01]),
        (2097151, &[0xff, 0xff, 0x7f]),
        (2147483647, &[0xff, 0xff, 0xff, 0xff, 0x07]),
        (-1, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
        (-2147483648, &[0x80, 0x80, 0x80, 0x80, 0x08]),
    ];
    for (value, bytes) in cases {
        let mut buf = PacketBuf::new();
        buf.write_varint(*value);
        assert_eq!(buf.as_slice(), *bytes, "encode {value}");
        assert_eq!(PacketBuf::varint_len(*value), bytes.len(), "len {value}");
        let mut rb = PacketBuf::from_vec(bytes.to_vec());
        assert_eq!(rb.read_varint().unwrap(), *value, "decode {value}");
    }
}

#[test]
fn varlong_roundtrip() {
    for v in [0i64, 1, -1, 127, 128, i64::MAX, i64::MIN, 9223372036854775807] {
        let mut buf = PacketBuf::new();
        buf.write_varlong(v);
        let mut rb = PacketBuf::from_vec(buf.into_vec());
        assert_eq!(rb.read_varlong().unwrap(), v);
    }
}

#[test]
fn fixed_width_and_string() {
    let mut b = PacketBuf::new();
    b.write_u16(0xBEEF);
    b.write_i32(-123456);
    b.write_i64(i64::MIN);
    b.write_f64(1234.5678);
    b.write_bool(true);
    b.write_string("안녕 minecraft");
    let mut r = PacketBuf::from_vec(b.into_vec());
    assert_eq!(r.read_u16().unwrap(), 0xBEEF);
    assert_eq!(r.read_i32().unwrap(), -123456);
    assert_eq!(r.read_i64().unwrap(), i64::MIN);
    assert!((r.read_f64().unwrap() - 1234.5678).abs() < 1e-9);
    assert!(r.read_bool().unwrap());
    assert_eq!(r.read_string().unwrap(), "안녕 minecraft");
    assert_eq!(r.remaining(), 0);
}

#[test]
fn position_pack_roundtrip() {
    // includes the wiki example + negative coordinates
    let cases = [
        (0i32, 0i32, 0i32),
        (1, 2, 3),
        (-1, -1, -1),
        (18357644, 831, -20882616), // wiki example
        (-33554432, -2048, 33554431), // boundary values
    ];
    for (x, y, z) in cases {
        let mut b = PacketBuf::new();
        b.write_position(x, y, z);
        let mut r = PacketBuf::from_vec(b.into_vec());
        assert_eq!(r.read_position().unwrap(), (x, y, z), "pos {x},{y},{z}");
    }
}

#[test]
fn uuid_roundtrip() {
    let id = 0x1234_5678_9abc_def0_0fed_cba9_8765_4321u128;
    let mut b = PacketBuf::new();
    b.write_uuid(id);
    let mut r = PacketBuf::from_vec(b.into_vec());
    assert_eq!(r.read_uuid().unwrap(), id);
}

#[test]
fn eof_is_error() {
    let mut r = PacketBuf::from_vec(vec![0x01]);
    assert!(r.read_i32().is_err());
}

// ── Framing ──
#[test]
fn frame_uncompressed_roundtrip() {
    let body = b"hello-body";
    let wire = frame::encode(0x2A, body, None);
    let mut cur = Cursor::new(wire);
    let (id, mut pb) = frame::read_frame(&mut cur, None).unwrap();
    assert_eq!(id, 0x2A);
    assert_eq!(pb.read_rest(), body);
}

#[test]
fn frame_compressed_small_below_threshold() {
    // below the threshold it is sent with dataLen=0 (uncompressed)
    let body = b"tiny";
    let wire = frame::encode(0x01, body, Some(256));
    let mut cur = Cursor::new(wire);
    let (id, mut pb) = frame::read_frame(&mut cur, Some(256)).unwrap();
    assert_eq!(id, 0x01);
    assert_eq!(pb.read_rest(), body);
}

#[test]
fn frame_compressed_large_roundtrip() {
    // at or above the threshold it is zlib-compressed → decompress round trip
    let body = vec![0xABu8; 5000];
    let wire = frame::encode(0x33, &body, Some(256));
    assert!(wire.len() < body.len(), "compression should shrink it");
    let mut cur = Cursor::new(wire);
    let (id, mut pb) = frame::read_frame(&mut cur, Some(256)).unwrap();
    assert_eq!(id, 0x33);
    assert_eq!(pb.read_rest(), body);
}

#[test]
fn multiple_frames_in_stream() {
    let mut stream = Vec::new();
    stream.extend(frame::encode(1, b"aaa", None));
    stream.extend(frame::encode(2, b"bbbb", None));
    let mut cur = Cursor::new(stream);
    let (id1, mut p1) = frame::read_frame(&mut cur, None).unwrap();
    let (id2, mut p2) = frame::read_frame(&mut cur, None).unwrap();
    assert_eq!((id1, p1.read_rest()), (1, b"aaa".to_vec()));
    assert_eq!((id2, p2.read_rest()), (2, b"bbbb".to_vec()));
}

#[test]
fn partial_frame_waits_then_parses() {
    let body: Vec<u8> = (0..200u8).collect();
    for threshold in [None, Some(64)] {
        let wire = frame::encode(0x27, &body, threshold);
        // Every strict prefix (a read timeout mid-frame) must report "incomplete", never an error.
        for cut in 0..wire.len() {
            assert!(frame::try_parse_frame(&wire[..cut], threshold).unwrap().is_none(), "cut {cut}");
        }
        let (used, id, mut pb) = frame::try_parse_frame(&wire, threshold).unwrap().unwrap();
        assert_eq!((used, id), (wire.len(), 0x27));
        assert_eq!(pb.read_rest(), body);
    }
}

#[test]
fn back_to_back_frames_are_split_correctly() {
    let mut wire = frame::encode(1, b"abc", None);
    wire.extend(frame::encode(2, b"defg", None));
    let (used, id, _) = frame::try_parse_frame(&wire, None).unwrap().unwrap();
    assert_eq!(id, 1);
    let (_, id2, mut pb) = frame::try_parse_frame(&wire[used..], None).unwrap().unwrap();
    assert_eq!(id2, 2);
    assert_eq!(pb.read_rest(), b"defg");
}

/// The client's receive loop in miniature: bytes arrive in pieces of any size (read timeouts
/// and short reads), frames are parsed from the front of an inbox, and nothing may be lost or
/// misread at any split. Sizes cross the threshold both ways and include a chunk-sized packet.
#[test]
fn compressed_stream_parses_across_arbitrary_chunk_splits() {
    let mut seed: u32 = 0x1234_5678;
    let mut rnd = move |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 8) % n.max(1)
    };
    let threshold = Some(256);
    let mut bodies: Vec<(i32, Vec<u8>)> = Vec::new();
    for i in 0..300 {
        let len = match i % 4 {
            0 => rnd(200) as usize,
            1 => rnd(2000) as usize,
            2 => rnd(40_000) as usize,
            _ => if i == 150 { 300_000 } else { rnd(64) as usize },
        };
        // mostly repetitive bytes (compresses), sometimes noise (stays large)
        let body: Vec<u8> = (0..len).map(|k| if i % 3 == 0 { rnd(256) as u8 } else { (k % 7) as u8 }).collect();
        bodies.push((0x20 + (i % 50) as i32, body));
    }
    let mut wire = Vec::new();
    for (id, body) in &bodies {
        wire.extend(frame::encode(*id, body, threshold));
    }
    let mut inbox: Vec<u8> = Vec::new();
    let mut got: Vec<(i32, Vec<u8>)> = Vec::new();
    let mut pos = 0;
    while pos < wire.len() {
        let n = (1 + rnd(9000) as usize).min(wire.len() - pos);
        inbox.extend_from_slice(&wire[pos..pos + n]);
        pos += n;
        while let Some((used, id, mut pb)) = frame::try_parse_frame(&inbox, threshold).expect("no decode error") {
            inbox.drain(..used);
            got.push((id, pb.read_rest()));
        }
    }
    assert!(inbox.is_empty(), "{} bytes left over", inbox.len());
    assert_eq!(got.len(), bodies.len());
    for (i, ((id, body), (gid, gbody))) in bodies.iter().zip(&got).enumerate() {
        assert_eq!((id, body.len()), (gid, gbody.len()), "packet {i}");
        assert!(body == gbody, "packet {i} differs");
    }
}

/// A compressed frame whose body is no zlib stream: the error names the frame (live R14 ended on
/// a bare "corrupt deflate stream", which says nothing about where the stream went wrong).
#[test]
fn a_bad_compressed_frame_error_names_its_lengths() {
    // frame of 5 bytes: VarInt(data length 5) then four bytes that are not a zlib stream
    let wire = [5u8, 5, 0xFF, 0xFF, 0xFF, 0xFF];
    let Err(e) = frame::try_parse_frame(&wire, Some(256)) else { panic!("a bad frame decoded") };
    let err = e.to_string();
    assert!(err.contains("corrupt deflate stream"), "{err}");
    assert!(err.contains("5 bytes") && err.contains("data length 5"), "{err}");
}
