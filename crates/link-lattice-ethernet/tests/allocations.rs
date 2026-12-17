use link_lattice_ethernet::{EtherType, EthernetFrameMut, EthernetFrameRef};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

struct CountingAllocator;

thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}

fn record() {
    let _ = COUNT.try_with(|count| {
        if let Some(value) = count.get() {
            count.set(Some(value + 1));
        }
    });
}

// SAFETY: all allocation operations forward unchanged to System.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record();
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn borrowed_packet_operations_do_not_allocate() {
    let mut bytes = [0u8; 64];
    bytes[12..14].copy_from_slice(&0x88a8u16.to_be_bytes());
    bytes[16..18].copy_from_slice(&0x8100u16.to_be_bytes());
    bytes[20..22].copy_from_slice(&0x0800u16.to_be_bytes());

    COUNT.with(|count| count.set(Some(0)));
    for _ in 0..1024 {
        let frame = EthernetFrameRef::parse(black_box(&bytes)).unwrap();
        let inner = frame.encapsulated().unwrap();
        black_box(frame.source());
        black_box(frame.destination());
        black_box(inner.payload());
        for tag in inner.tags() {
            black_box(tag);
        }
        let mut frame = EthernetFrameMut::parse(black_box(&mut bytes)).unwrap();
        frame.set_ether_type(EtherType::SERVICE_VLAN);
        let mut encapsulated = frame.encapsulated_mut_bounded(2).unwrap();
        black_box(encapsulated.set_tag_control(0, 42));
        black_box(encapsulated.payload_mut());
        black_box(encapsulated.into_payload());
    }
    let allocations = COUNT.with(|count| count.replace(None).unwrap());
    assert_eq!(allocations, 0);
}
