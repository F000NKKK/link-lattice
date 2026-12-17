//! Cost of revalidating an owner's current slice, rather than a cached borrow.
use link_lattice_ethernet::{EthernetFrame, EthernetFrameRef, HEADER_LEN};
use std::{hint::black_box, time::Instant};

fn measure(label: &str, mut work: impl FnMut()) {
    const ITERATIONS: usize = 10_000_000;
    for _ in 0..100_000 {
        work();
    }
    let start = Instant::now();
    for _ in 0..ITERATIONS {
        work();
    }
    println!(
        "{label}: {:.2} ns/iteration",
        start.elapsed().as_secs_f64() * 1e9 / ITERATIONS as f64
    );
}

fn read(frame: &EthernetFrameRef<'_>) {
    black_box(frame.ether_type());
    black_box(frame.payload());
}

fn main() {
    let mut bytes = [0; 1514];
    bytes[12..HEADER_LEN].copy_from_slice(&0x0800u16.to_be_bytes());
    let mut owned = EthernetFrame::from_owner(bytes).unwrap();
    let cached = owned.view().unwrap();
    measure("cached validated view", || read(black_box(&cached)));
    measure("owner.view()", || read(&black_box(&owned).view().unwrap()));
    let writable = owned.view_mut().unwrap();
    measure("cached mutable view.as_ref()", || {
        read(&black_box(&writable).as_ref())
    });
    measure("owner.view_mut().as_ref()", || {
        read(&black_box(&mut owned).view_mut().unwrap().as_ref())
    });
}
