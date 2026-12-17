//! Header decoding across distinct buffers, not wire throughput.
use link_lattice_ethernet::EthernetFrameRef;
use std::{hint::black_box, time::Instant};

fn main() {
    const ITERATIONS: usize = 2_000_000;
    for size in [64usize, 1514, 9014] {
        for count in [64usize, 4096, 16384] {
            for tagged in [false, true] {
                let mut storage = vec![0u8; size * count];
                for (index, frame) in storage.chunks_exact_mut(size).enumerate() {
                    frame[..6].copy_from_slice(&(index as u64).to_le_bytes()[..6]);
                    if tagged {
                        frame[12..14].copy_from_slice(&0x88a8u16.to_be_bytes());
                        frame[16..18].copy_from_slice(&0x8100u16.to_be_bytes());
                        frame[20..22].copy_from_slice(&0x0800u16.to_be_bytes());
                    } else {
                        frame[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
                    }
                }
                let run = |iterations| {
                    for i in 0..iterations {
                        let index = i & (count - 1);
                        let offset = index * size;
                        let frame = EthernetFrameRef::parse(black_box(
                            &storage[offset..offset + size],
                        ))
                        .unwrap();
                        let inner = frame.encapsulated().unwrap();
                        black_box(frame.source());
                        black_box(frame.destination());
                        black_box(inner.ether_type());
                        black_box(inner.payload());
                        for tag in inner.tags() {
                            black_box(tag);
                        }
                    }
                };
                run(count);
                let start = Instant::now();
                run(ITERATIONS);
                let seconds = start.elapsed().as_secs_f64();
                println!(
                    "size={size} buffers={count} bytes={} tagged={tagged}: {:.2} ns/frame, {:.0} frames/s",
                    storage.len(),
                    seconds * 1e9 / ITERATIONS as f64,
                    ITERATIONS as f64 / seconds
                );
            }
        }
    }
}
