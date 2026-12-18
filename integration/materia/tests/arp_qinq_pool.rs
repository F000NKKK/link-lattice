use async_lattice::memory::AsyncSlabPool;
use link_lattice::{
    BoundedArpFrameError,
    arp::{Operation, encode_packet},
    ethernet::{EtherType, EthernetFrame, VlanTag, encode_header},
    model::MacAddress,
    parse_arp, parse_arp_bounded, parse_arp_mut, parse_arp_mut_bounded,
};
use mem_materia::native::SlabPool;
use std::alloc::Layout;

fn edit_bounded_qinq_arp_in_the_original_slot<B>(mut lease: B, assert_slot_in_use: impl Fn()) -> B
where
    B: AsRef<[u8]> + AsMut<[u8]>,
{
    let pointer = lease.as_ref().as_ptr();
    let sender = MacAddress::new([2, 0, 0, 0, 0, 1]);
    let target = MacAddress::new([2, 0, 0, 0, 0, 2]);
    let tags = [
        VlanTag::new(EtherType::SERVICE_VLAN, 0xa02a).unwrap(),
        VlanTag::new(EtherType::VLAN, 0x1007).unwrap(),
    ];
    let payload = encode_header(
        lease.as_mut(),
        MacAddress::new([255; 6]),
        sender,
        &tags,
        EtherType::ARP,
    )
    .unwrap();
    encode_packet(
        payload,
        Operation::REQUEST,
        sender,
        [192, 0, 2, 1],
        MacAddress::new([0; 6]),
        [192, 0, 2, 2],
    )
    .unwrap()
    .fill(0xa5);
    let initial: [u8; 64] = lease.as_ref().try_into().unwrap();
    let mut frame = EthernetFrame::from_owner(lease).unwrap_or_else(|(error, _)| panic!("{error}"));

    assert_slot_in_use();
    assert!(matches!(
        parse_arp_bounded(&frame.view().unwrap(), 1),
        Err(BoundedArpFrameError::TagLimit)
    ));
    assert!(matches!(
        parse_arp_mut_bounded(&mut frame.view_mut().unwrap(), 1),
        Err(BoundedArpFrameError::TagLimit)
    ));
    assert_slot_in_use();

    let lease = frame.into_owner();
    assert_eq!(lease.as_ref().as_ptr(), pointer);
    assert_eq!(lease.as_ref(), initial);
    let mut frame = EthernetFrame::from_owner(lease).unwrap_or_else(|(error, _)| panic!("{error}"));
    let mut view = frame.view_mut().unwrap();
    let mut arp = parse_arp_mut_bounded(&mut view, 2).unwrap();
    assert_eq!(arp.as_ref().as_bytes().as_ptr(), pointer.wrapping_add(22));
    arp.set_operation(Operation::REPLY);
    arp.set_target_mac(target);

    let view = frame.view().unwrap();
    let inner = view.encapsulated_bounded(2).unwrap();
    assert!(inner.tags().eq(tags));
    assert_eq!(view.destination_bytes().as_ptr(), pointer);
    assert_eq!(inner.payload().as_ptr(), pointer.wrapping_add(22));
    let arp = parse_arp_bounded(&view, 2).unwrap();
    assert_eq!(arp.as_bytes().as_ptr(), pointer.wrapping_add(22));
    assert_eq!(arp.operation(), Operation::REPLY);
    assert_eq!(arp.target_mac(), target);
    assert!(arp.padding().iter().all(|&b| b == 0xa5));

    let lease = frame.into_owner();
    assert_eq!(lease.as_ref().as_ptr(), pointer);
    let mut expected = initial;
    expected[28..30].copy_from_slice(&Operation::REPLY.get().to_be_bytes());
    expected[40..46].copy_from_slice(&target.octets());
    assert_eq!(lease.as_ref(), expected);
    assert_slot_in_use();
    lease
}

#[test]
fn edits_bounded_qinq_arp_in_the_original_async_slot_and_returns_capacity_once() {
    let pool = AsyncSlabPool::new(Layout::from_size_align(64, 64).unwrap(), 1).unwrap();
    let lease = pool.try_acquire().unwrap();
    let pointer = lease.as_ref().as_ptr();
    let lease = edit_bounded_qinq_arp_in_the_original_slot(lease, || {
        assert!(pool.try_acquire().is_err());
    });
    assert_eq!(pool.available(), 0);
    drop(lease);
    assert_eq!(pool.available(), 1);
    let reused = pool.try_acquire().unwrap();
    assert_eq!(reused.as_ref().as_ptr(), pointer);
    assert_eq!(pool.available(), 0);
    drop(reused);
    assert_eq!(pool.available(), 1);
}

#[test]
fn edits_bounded_qinq_arp_in_the_original_materia_slot_and_returns_capacity_once() {
    let pool = SlabPool::new(Layout::from_size_align(64, 64).unwrap(), 1).unwrap();
    let lease = pool.try_acquire().unwrap();
    let pointer = lease.as_ref().as_ptr();
    let lease = edit_bounded_qinq_arp_in_the_original_slot(lease, || {
        assert!(pool.try_acquire().is_err());
    });
    assert!(pool.try_acquire().is_err());
    drop(lease);
    let reused = pool.try_acquire().unwrap();
    assert_eq!(reused.as_ref().as_ptr(), pointer);
    assert!(pool.try_acquire().is_err());
    drop(reused);
    assert!(pool.try_acquire().is_ok());
}

#[test]
fn rejected_qinq_arp_keeps_all_bytes_and_releases_the_same_async_slot() {
    use link_lattice::{
        ArpFrameError,
        arp::{PACKET_LEN, PacketError},
        ethernet::FrameError,
    };

    const INNER: usize = 22;
    let mut valid = [0xa5; 64];
    valid[12..INNER].copy_from_slice(&[0x88, 0xa8, 0, 42, 0x81, 0, 0, 7, 8, 6]);
    valid[INNER..INNER + 8].copy_from_slice(&[0, 1, 8, 0, 6, 4, 0, 1]);

    let mut not_arp = valid;
    not_arp[20..22].copy_from_slice(&EtherType::IPV4.get().to_be_bytes());
    let mut wrong_address_format = valid;
    wrong_address_format[INNER + 4] = 8;
    for (bytes, len, error) in [
        (
            valid,
            INNER - 1,
            ArpFrameError::Ethernet(FrameError::Truncated),
        ),
        (
            valid,
            INNER + PACKET_LEN - 1,
            ArpFrameError::Packet(PacketError::Truncated),
        ),
        (
            wrong_address_format,
            valid.len(),
            ArpFrameError::Packet(PacketError::UnsupportedFormat),
        ),
        (not_arp, valid.len(), ArpFrameError::NotArp),
    ] {
        let pool = AsyncSlabPool::new(Layout::from_size_align(len, 64).unwrap(), 1).unwrap();
        let mut lease = pool.try_acquire().unwrap();
        lease.as_mut().copy_from_slice(&bytes[..len]);
        let pointer = lease.as_ref().as_ptr();
        let mut frame =
            EthernetFrame::from_owner(lease).unwrap_or_else(|(error, _)| panic!("{error}"));

        assert!(matches!(parse_arp(&frame.view().unwrap()), Err(actual) if actual == error));
        assert!(
            matches!(parse_arp_mut(&mut frame.view_mut().unwrap()), Err(actual) if actual == error)
        );
        let bounded_error = BoundedArpFrameError::Arp(error);
        assert!(matches!(
            parse_arp_bounded(&frame.view().unwrap(), 2),
            Err(actual) if actual == bounded_error
        ));
        assert!(matches!(
            parse_arp_mut_bounded(&mut frame.view_mut().unwrap(), 2),
            Err(actual) if actual == bounded_error
        ));
        assert!(pool.try_acquire().is_err());

        let lease = frame.into_owner();
        assert_eq!(lease.as_ref().as_ptr(), pointer);
        assert_eq!(lease.as_ref(), &bytes[..len]);
        assert!(pool.try_acquire().is_err());
        drop(lease);

        let reused = pool.try_acquire().unwrap();
        assert_eq!(reused.as_ref().as_ptr(), pointer);
        assert!(pool.try_acquire().is_err());
        drop(reused);
        assert_eq!(pool.available(), 1);
    }
}
