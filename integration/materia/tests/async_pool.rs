use async_lattice::memory::AsyncSlabPool;
use link_lattice_ethernet::{EtherType, EthernetFrame};
use std::{
    alloc::Layout,
    future::Future,
    task::{Context, Poll, Waker},
};

#[test]
fn frame_ownership_preserves_async_pool_backpressure() {
    let pool = AsyncSlabPool::new(Layout::from_size_align(64, 64).unwrap(), 1).unwrap();
    let mut lease = pool.try_acquire().unwrap();
    lease.as_mut()[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
    let pointer = lease.as_ref().as_ptr() as usize;
    let frame = EthernetFrame::from_owner(lease)
        .unwrap_or_else(|(error, _)| panic!("invalid frame: {error}"));
    assert_eq!(frame.view().unwrap().ether_type(), EtherType::IPV4);
    let mut cx = Context::from_waker(Waker::noop());
    let mut cancelled = Box::pin(pool.acquire());
    let mut successor = std::pin::pin!(pool.acquire());
    assert!(cancelled.as_mut().poll(&mut cx).is_pending());
    assert!(successor.as_mut().poll(&mut cx).is_pending());
    drop(cancelled);
    std::thread::spawn(move || {
        assert_eq!(
            frame.view().unwrap().destination_bytes().as_ptr() as usize,
            pointer
        );
        drop(frame);
    })
    .join()
    .unwrap();
    let Poll::Ready(Ok(lease)) = successor.as_mut().poll(&mut cx) else {
        panic!("cancelled waiter stranded packet capacity");
    };
    assert_eq!(lease.as_ref().as_ptr() as usize, pointer);
    assert_eq!(pool.available(), 0);
    drop(lease);
    assert_eq!(pool.available(), 1);
}
