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
