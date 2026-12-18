//! Reproducible single-threaded codec throughput baseline.
use link_lattice_ethernet::{EthernetFrameRef, HEADER_LEN};
use std::hint::black_box;
use std::time::Instant;

fn measure(label: &str, bytes: &[u8], iterations: u64) {
    let run = |count| {
        for _ in 0..count {
            let frame = EthernetFrameRef::parse(black_box(bytes)).unwrap();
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
    run(100_000);
    let start = Instant::now();
    run(iterations);
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "{label}: {:.2} ns/frame, {:.0} frames/s",
        elapsed * 1e9 / iterations as f64,
        iterations as f64 / elapsed
    );
}

fn main() {
    let iterations = 10_000_000;
    for size in [64, 1514, 9014] {
        let mut bytes = vec![0; size];
        bytes[12..HEADER_LEN].copy_from_slice(&0x0800u16.to_be_bytes());
        measure(&format!("untagged/{size}"), &bytes, iterations);
        bytes[12..14].copy_from_slice(&0x8100u16.to_be_bytes());
        bytes[16..18].copy_from_slice(&0x0800u16.to_be_bytes());
        measure(&format!("single-tagged/{size}"), &bytes, iterations);
        bytes[12..14].copy_from_slice(&0x88a8u16.to_be_bytes());
        bytes[16..18].copy_from_slice(&0x8100u16.to_be_bytes());
        bytes[20..22].copy_from_slice(&0x0800u16.to_be_bytes());
        measure(&format!("double-tagged/{size}"), &bytes, iterations);
    }
}
