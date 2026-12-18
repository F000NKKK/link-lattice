#![no_main]

use libfuzzer_sys::fuzz_target;
use link_lattice_ethernet::{
    BoundedFrameError, EtherType, EthernetFrameMut, EthernetFrameRef, HEADER_LEN, VlanTag,
    encode_header,
};
use link_lattice_model::MacAddress;

fn check(bytes: &[u8]) {
    let mut owned = bytes.to_vec();
    let base = owned.as_ptr();
    let read = EthernetFrameRef::parse(bytes);
    let write = EthernetFrameMut::parse(&mut owned);
    let (frame, mut mutable) = match (read, write) {
        (Ok(frame), Ok(mutable)) => (frame, mutable),
        (Err(read), Err(write)) => {
            assert_eq!(read, write);
            assert_eq!(owned.as_slice(), bytes);
            return;
        }
        _ => panic!("read and write views disagree about the Ethernet header"),
    };

    assert_eq!(frame.destination_bytes(), &bytes[..6]);
    assert_eq!(frame.source_bytes(), &bytes[6..12]);
    assert_eq!(frame.payload(), &bytes[HEADER_LEN..]);
    let inner = match frame.encapsulated() {
        Ok(inner) => inner,
        Err(error) => {
            assert_eq!(mutable.encapsulated_mut().err(), Some(error));
            assert_eq!(owned.as_slice(), bytes);
            return;
        }
    };
    let count = inner.tags().len();
    let offset = HEADER_LEN + count * 4;
    assert_eq!(inner.payload(), &bytes[offset..]);
    assert_eq!(inner.payload().as_ptr(), bytes[offset..].as_ptr());
    assert!(!inner.ether_type().is_vlan());

    if let Some(too_few) = count.checked_sub(1) {
        assert_eq!(
            mutable.encapsulated_mut_bounded(too_few).err(),
            Some(BoundedFrameError::TagLimit)
        );
        assert_eq!(mutable.as_ref().payload(), &bytes[HEADER_LEN..]);
    }
    let mut view = mutable.encapsulated_mut_bounded(count).unwrap();
    assert_eq!(view.ether_type(), inner.ether_type());
    assert!(view.as_ref().tags().eq(inner.tags()));
    assert_eq!(view.payload_mut().as_ptr(), base.wrapping_add(offset));
    let mut expected = bytes.to_vec();
    for (index, tag) in inner.tags().enumerate() {
        let start = 12 + index * 4;
        assert_eq!(
            tag.ether_type().get(),
            u16::from_be_bytes([bytes[start], bytes[start + 1]])
        );
        let updated = !tag.control();
        assert_eq!(view.set_tag_control(index, updated), Some(()));
        expected[start + 2..start + 4].copy_from_slice(&updated.to_be_bytes());
    }
    assert_eq!(view.set_tag_control(count, 0), None);
    if let Some(first) = view.into_payload().first_mut() {
        *first ^= 0xff;
        expected[offset] ^= 0xff;
    }
    assert_eq!(owned, expected);

    let reparsed = EthernetFrameRef::parse(&owned).unwrap();
    let reparsed = reparsed.encapsulated_bounded(count).unwrap();
    assert_eq!(reparsed.ether_type(), inner.ether_type());
    assert_eq!(reparsed.payload(), &expected[offset..]);
    for (before, after) in inner.tags().zip(reparsed.tags()) {
        assert_eq!(before.ether_type(), after.ether_type());
        assert_eq!(!before.control(), after.control());
    }
}

fuzz_target!(|bytes: &[u8]| {
    check(bytes);

    // Every input also exercises an actual edit on a valid, bounded frame.
    // Random input seldom contains the four or more required TPID bytes for QinQ.
    let mut tags = [VlanTag::new(EtherType::VLAN, 0).unwrap(); 7];
    let count = usize::from(bytes.first().copied().unwrap_or(0) & 7);
    for (index, tag) in tags[..count].iter_mut().enumerate() {
        let [kind, control] = [
            bytes.get(index * 2 + 1).copied().unwrap_or(0),
            bytes.get(index * 2 + 2).copied().unwrap_or(0),
        ];
        let tpid = if (index + usize::from(kind)) & 1 == 0 {
            EtherType::SERVICE_VLAN
        } else {
            EtherType::VLAN
        };
        *tag = VlanTag::new(tpid, u16::from_be_bytes([kind, control])).unwrap();
    }
    let mut frame = [0; HEADER_LEN + 7 * 4 + 64];
    let payload_len = bytes.len().min(64);
    let frame = &mut frame[..HEADER_LEN + count * 4 + payload_len];
    let payload = encode_header(
        frame,
        MacAddress::new([2, 0, 0, 0, 0, 1]),
        MacAddress::new([2, 0, 0, 0, 0, 2]),
        &tags[..count],
        EtherType::IPV4,
    )
    .unwrap();
    payload.copy_from_slice(&bytes[..payload_len]);
    check(frame);
});
