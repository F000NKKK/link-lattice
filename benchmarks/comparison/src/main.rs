mod tagged;

use etherparse::Ethernet2Slice;
use link_lattice_ethernet::EthernetFrameRef;
use pnet_packet::{Packet, ethernet::EthernetPacket};
use std::{hint::black_box, time::Instant};

fn measure(label: &str, mut decode: impl FnMut()) {
    const N: usize = 10_000_000;
    for _ in 0..100_000 {
        decode();
    }
    let start = Instant::now();
    for _ in 0..N {
        decode();
    }
    let seconds = start.elapsed().as_secs_f64();
    println!("{label}: {:.2} ns/frame", seconds * 1e9 / N as f64);
}

fn verify_fields(bytes: &[u8]) {
    let source: [u8; 6] = bytes[6..12].try_into().unwrap();
    let destination: [u8; 6] = bytes[..6].try_into().unwrap();
    let ether_type = u16::from_be_bytes(bytes[12..14].try_into().unwrap());

    let lattice = EthernetFrameRef::parse(bytes).unwrap();
    assert_eq!(lattice.source_bytes(), &source);
    assert_eq!(lattice.destination_bytes(), &destination);
    assert_eq!(lattice.ether_type().get(), ether_type);
    assert_eq!(lattice.payload(), &bytes[14..]);

    let etherparse = Ethernet2Slice::from_slice_without_fcs(bytes).unwrap();
    assert_eq!(etherparse.source(), source);
    assert_eq!(etherparse.destination(), destination);
    assert_eq!(etherparse.ether_type().0, ether_type);
    assert_eq!(etherparse.payload().payload, &bytes[14..]);

    let pnet = EthernetPacket::new(bytes).unwrap();
    assert_eq!(pnet.get_source().octets(), source);
    assert_eq!(pnet.get_destination().octets(), destination);
    assert_eq!(pnet.get_ethertype().0, ether_type);
    assert_eq!(pnet.payload(), &bytes[14..]);
}

const ORDERS: [[Decoder; 3]; 6] = {
    use Decoder::{Etherparse as E, Link as L, Pnet as P};
    [
        [L, E, P],
        [E, P, L],
        [P, L, E],
        [L, P, E],
        [P, E, L],
        [E, L, P],
    ]
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Decoder {
    Link,
    Etherparse,
    Pnet,
}

fn benchmark<'a>(decoder: Decoder, mut next: impl FnMut() -> &'a [u8]) {
    match decoder {
        Decoder::Link => measure("link-lattice", || {
            let frame = EthernetFrameRef::parse(black_box(next())).unwrap();
            black_box(frame.source());
            black_box(frame.destination());
            black_box(frame.ether_type());
            black_box(frame.payload());
        }),
        Decoder::Etherparse => measure("etherparse", || {
            let frame = Ethernet2Slice::from_slice_without_fcs(black_box(next())).unwrap();
            black_box(frame.source());
            black_box(frame.destination());
            black_box(frame.ether_type());
            black_box(frame.payload().payload);
        }),
        Decoder::Pnet => measure("pnet_packet", || {
            let frame = EthernetPacket::new(black_box(next())).unwrap();
            black_box(frame.get_source());
            black_box(frame.get_destination());
            black_box(frame.get_ethertype());
            black_box(frame.payload());
        }),
    }
}

const BUFFER_COUNTS: [usize; 4] = [1, 64, 4096, 16384];

fn frame_corpus(frame_size: usize, buffers: usize) -> Vec<u8> {
    let mut corpus = vec![0; frame_size * buffers];
    for (index, bytes) in corpus.chunks_exact_mut(frame_size).enumerate() {
        bytes[..12].copy_from_slice(&[0x02, 1, 2, 3, 4, 5, 0x06, 7, 8, 9, 10, 11]);
        bytes[4..6].copy_from_slice(&(index as u16).to_be_bytes());
        bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        bytes[frame_size - 1] = 0xa5;
    }
    corpus
}

fn cyclic_frames<'a>(corpus: &'a [u8], frame_size: usize) -> impl FnMut() -> &'a [u8] {
    let mut offset = 0;
    move || {
        let start = offset;
        let end = start + frame_size;
        offset = if end == corpus.len() { 0 } else { end };
        &corpus[start..end]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scenario {
    Untagged,
    Vlan,
    QinQ,
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Untagged => "untagged",
            Self::Vlan => "vlan",
            Self::QinQ => "qinq",
        }
    }

    fn tag_count(self) -> usize {
        match self {
            Self::Untagged => 0,
            Self::Vlan => 1,
            Self::QinQ => 2,
        }
    }
}

fn options(mut args: impl Iterator<Item = String>) -> Option<(usize, usize, Scenario)> {
    let order = match args.next() {
        None => 0,
        Some(arg) => arg.parse::<usize>().ok().filter(|&i| i < ORDERS.len())?,
    };
    let buffers = match args.next() {
        None => 1,
        Some(arg) => arg
            .parse::<usize>()
            .ok()
            .filter(|n| BUFFER_COUNTS.contains(n))?,
    };
    let scenario = match args.next().as_deref() {
        None => Scenario::Untagged,
        Some("vlan") => Scenario::Vlan,
        Some("qinq") => Scenario::QinQ,
        Some(_) => return None,
    };
    args.next().is_none().then_some((order, buffers, scenario))
}

fn main() {
    let Some((order, buffers, scenario)) = options(std::env::args().skip(1)) else {
        eprintln!(
            "usage: link-lattice-comparison [order (0–5) [buffers (1, 64, 4096, 16384) [vlan|qinq]]]"
        );
        std::process::exit(2);
    };
    for size in [64, 1514, 9014] {
        let mut corpus = frame_corpus(size, buffers);
        if scenario != Scenario::Untagged {
            for frame in corpus.chunks_exact_mut(size) {
                tagged::add_tags(frame, scenario);
                tagged::verify_fields(frame, scenario);
            }
        } else {
            for frame in corpus.chunks_exact(size) {
                verify_fields(frame);
            }
        }
        let name = scenario.name();
        if buffers == 1 {
            println!("{name}/{size}");
        } else {
            println!("{name}/{size} buffers={buffers} bytes={}", corpus.len());
        }
        for decoder in ORDERS[order] {
            match (scenario, buffers) {
                (Scenario::Untagged, 1) => benchmark(decoder, || &corpus),
                (Scenario::Untagged, _) => benchmark(decoder, cyclic_frames(&corpus, size)),
                (_, 1) => tagged::benchmark(decoder, || &corpus),
                (_, _) => tagged::benchmark(decoder, cyclic_frames(&corpus, size)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_set_uses_distinct_frames_and_wraps_without_copying() {
        let corpus = frame_corpus(64, 64);
        let mut next = cyclic_frames(&corpus, 64);
        for _ in 0..2 {
            for (index, expected) in corpus.as_chunks::<64>().0.iter().enumerate() {
                let frame = next();
                assert!(std::ptr::eq(frame, expected.as_slice()));
                assert_eq!(&frame[4..6], &(index as u16).to_be_bytes());
                verify_fields(frame);
            }
        }
    }

    #[test]
    fn rejects_unbounded_corpus_sizes() {
        let parse = |args: &[&str]| options(args.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(parse(&[]), Some((0, 1, Scenario::Untagged)));
        assert_eq!(parse(&["5", "16384"]), Some((5, 16384, Scenario::Untagged)));
        assert_eq!(parse(&["0", "0"]), None);
        assert_eq!(parse(&["0", "9999999999999999999"]), None);
        assert_eq!(parse(&["6"]), None);
        assert_eq!(parse(&["0", "64", "extra"]), None);
        assert_eq!(parse(&["1", "64", "vlan"]), Some((1, 64, Scenario::Vlan)));
        assert_eq!(parse(&["1", "64", "qinq"]), Some((1, 64, Scenario::QinQ)));
        assert_eq!(parse(&["1", "64", "qinq", "extra"]), None);
    }

    #[test]
    fn each_decoder_occupies_each_position_twice() {
        for decoder in ORDERS[0] {
            for position in 0..3 {
                assert_eq!(
                    ORDERS.iter().filter(|row| row[position] == decoder).count(),
                    2
                );
            }
        }
        for (i, row) in ORDERS.iter().enumerate() {
            assert!(ORDERS[..i].iter().all(|other| other != row));
            assert_ne!(row[0], row[1]);
            assert_ne!(row[1], row[2]);
            assert_ne!(row[2], row[0]);
        }
    }
}
