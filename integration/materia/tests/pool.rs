use link_lattice_ethernet::{EtherType, EthernetFrame, FrameError};
use mem_materia::native::SlabPool;
use std::alloc::Layout;

#[test]
fn pooled_frame_preserves_storage_and_releases_slot() {
    let pool = SlabPool::new(Layout::from_size_align(64, 64).unwrap(), 1).unwrap();
    let mut lease = pool.try_acquire().unwrap();
    lease.as_mut()[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
    let pointer = lease.as_ref().as_ptr();
    let mut frame = EthernetFrame::from_owner(lease).unwrap_or_else(|(error, _)| {
        panic!("valid pooled frame rejected: {error}")
    });
    frame.view_mut().unwrap().set_ether_type(EtherType::IPV6);
    assert_eq!(frame.view().unwrap().ether_type(), EtherType::IPV6);
    assert_eq!(frame.view().unwrap().destination_bytes().as_ptr(), pointer);
    assert!(pool.try_acquire().is_err());
    let lease = frame.into_owner();
    assert_eq!(lease.as_ref().as_ptr(), pointer);
    drop(lease);
    assert!(pool.try_acquire().is_ok());
}

#[test]
fn invalid_frame_returns_original_pool_lease() {
    let pool = SlabPool::new(Layout::from_size_align(13, 64).unwrap(), 1).unwrap();
    let lease = pool.try_acquire().unwrap();
    let pointer = lease.as_ref().as_ptr();
    let Err((FrameError::Truncated, lease)) = EthernetFrame::from_owner(lease) else {
        panic!("truncated frame accepted");
    };
    assert_eq!(lease.as_ref().as_ptr(), pointer);
    drop(lease);
    assert!(pool.try_acquire().is_ok());
}

#[test]
fn concurrent_frames_recycle_all_pool_slots() {
    const WORKERS: usize = 8;
    const ITERATIONS: usize = 1024;
    let pool = SlabPool::new(Layout::from_size_align(64, 64).unwrap(), WORKERS).unwrap();
    let barrier = std::sync::Barrier::new(WORKERS);
    std::thread::scope(|scope| {
        for worker in 0..WORKERS {
            let pool = &pool;
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                for iteration in 0..ITERATIONS {
                    let mut lease = loop {
                        match pool.try_acquire() {
                            Ok(lease) => break lease,
                            Err(mem_materia::native::PoolError::Exhausted) => {
                                std::thread::yield_now();
                            }
                            Err(error) => panic!("pool acquisition failed: {error}"),
                        }
                    };
                    let bytes = lease.as_mut();
                    bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
                    bytes[14] = worker as u8;
                    bytes[15] = iteration as u8;
                    let pointer = lease.as_ref().as_ptr();
                    let frame = EthernetFrame::from_owner(lease)
                        .unwrap_or_else(|(error, _)| panic!("invalid frame: {error}"));
                    let view = frame.view().unwrap();
                    assert_eq!(view.payload()[..2], [worker as u8, iteration as u8]);
                    assert_eq!(view.destination_bytes().as_ptr(), pointer);
                    drop(frame);
                }
            });
        }
    });
    let leases: Vec<_> = (0..WORKERS).map(|_| pool.try_acquire().unwrap()).collect();
    assert!(pool.try_acquire().is_err());
    drop(leases);
    assert!(pool.try_acquire().is_ok());
}
