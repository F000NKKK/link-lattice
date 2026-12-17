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

fn main() {
    for size in [64, 1514, 9014] {
        let mut bytes = vec![0u8; size];
        bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        println!("untagged/{size}");
        measure("link-lattice", || {
            let frame = EthernetFrameRef::parse(black_box(&bytes)).unwrap();
            black_box(frame.source());
            black_box(frame.destination());
            black_box(frame.ether_type());
            black_box(frame.payload());
        });
        measure("etherparse", || {
            let frame = Ethernet2Slice::from_slice(black_box(&bytes)).unwrap();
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
