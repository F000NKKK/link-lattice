use link_lattice_arp::{ArpPacket, Operation, PACKET_LEN, PacketError};
use mem_materia::native::SlabPool;
use std::alloc::Layout;

const REQUEST: [u8; PACKET_LEN] = [
    0, 1, 8, 0, 6, 4, 0, 1, 2, 0, 0, 0, 0, 1, 192, 0, 2, 1, 0, 0, 0, 0, 0, 0, 192, 0, 2, 2,
];

#[test]
fn pooled_arp_keeps_its_original_slot_until_owner_release() {
    let pool = SlabPool::new(Layout::from_size_align(64, 64).unwrap(), 1).unwrap();
    let mut lease = pool.try_acquire().unwrap();
    lease.as_mut().fill(0xa5);
    lease.as_mut()[..PACKET_LEN].copy_from_slice(&REQUEST);
    let base = lease.as_ref().as_ptr();
    let mut packet = ArpPacket::from_owner(lease)
        .unwrap_or_else(|(error, _)| panic!("valid pooled ARP packet rejected: {error}"));
    packet.view_mut().unwrap().set_operation(Operation::REPLY);
    let view = packet.view().unwrap();
    assert_eq!(view.operation(), Operation::REPLY);
    assert_eq!(view.as_bytes().as_ptr(), base);
    assert_eq!(view.padding().as_ptr(), base.wrapping_add(PACKET_LEN));
    assert_eq!(view.padding(), &[0xa5; 64 - PACKET_LEN]);
    assert!(pool.try_acquire().is_err());
    let lease = packet.into_owner();
    assert_eq!(lease.as_ref().as_ptr(), base);
    assert!(pool.try_acquire().is_err());
    drop(lease);
    assert!(pool.try_acquire().is_ok());
}

#[test]
fn rejected_arp_returns_its_original_slot_on_each_error() {
    for (size, expected) in [
        (PACKET_LEN - 1, PacketError::Truncated),
        (PACKET_LEN, PacketError::UnsupportedFormat),
    ] {
        let pool = SlabPool::new(Layout::from_size_align(size, 64).unwrap(), 1).unwrap();
        let mut lease = pool.try_acquire().unwrap();
        lease.as_mut().copy_from_slice(&REQUEST[..size]);
        if expected == PacketError::UnsupportedFormat {
            lease.as_mut()[0] = 1;
        }
        let base = lease.as_ref().as_ptr();
        let Err((error, lease)) = ArpPacket::from_owner(lease) else {
            panic!("malformed pooled ARP packet accepted");
        };
        assert_eq!(error, expected);
        assert_eq!(lease.as_ref().as_ptr(), base);
        assert!(pool.try_acquire().is_err());
        drop(lease);
        assert!(pool.try_acquire().is_ok());
    }
}

#[test]
fn dropping_pooled_arp_directly_reclaims_the_slot() {
    let pool = SlabPool::new(Layout::from_size_align(PACKET_LEN, 64).unwrap(), 1).unwrap();
    let mut lease = pool.try_acquire().unwrap();
    lease.as_mut().copy_from_slice(&REQUEST);
    let packet = ArpPacket::from_owner(lease)
        .unwrap_or_else(|(error, _)| panic!("valid pooled ARP packet rejected: {error}"));
    assert!(pool.try_acquire().is_err());
    drop(packet);
    assert!(pool.try_acquire().is_ok());
}
