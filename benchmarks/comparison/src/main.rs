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

fn main() {
    for size in [64, 1514, 9014] {
        let mut bytes = vec![0u8; size];
        bytes[..12].copy_from_slice(&[0x02, 1, 2, 3, 4, 5, 0x06, 7, 8, 9, 10, 11]);
        bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        bytes[size - 1] = 0xa5;
        verify_fields(&bytes);
        println!("untagged/{size}");
        measure("link-lattice", || {
            let frame = EthernetFrameRef::parse(black_box(&bytes)).unwrap();
            black_box(frame.source());
            black_box(frame.destination());
            black_box(frame.ether_type());
            black_box(frame.payload());
        });
        measure("etherparse", || {
            let frame = Ethernet2Slice::from_slice_without_fcs(black_box(&bytes)).unwrap();
            black_box(frame.source());
            black_box(frame.destination());
            black_box(frame.ether_type());
            black_box(frame.payload().payload);
        });
        measure("pnet_packet", || {
            let frame = EthernetPacket::new(black_box(&bytes)).unwrap();
            black_box(frame.get_source());
            black_box(frame.get_destination());
            black_box(frame.get_ethertype());
            black_box(frame.payload());
        });
    }
}
