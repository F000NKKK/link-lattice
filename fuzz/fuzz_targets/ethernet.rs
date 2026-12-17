#![no_main]

use libfuzzer_sys::fuzz_target;
use link_lattice_ethernet::{EthernetFrameMut, EthernetFrameRef, HEADER_LEN};

fuzz_target!(|bytes: &[u8]| {
    if let Ok(frame) = EthernetFrameRef::parse(bytes) {
        assert_eq!(frame.destination_bytes(), &bytes[..6]);
        assert_eq!(frame.source_bytes(), &bytes[6..12]);
        assert_eq!(frame.payload(), &bytes[HEADER_LEN..]);
        if let Ok(inner) = frame.encapsulated() {
            let count = inner.tags().len();
            let offset = HEADER_LEN + count * 4;
            assert_eq!(inner.payload(), &bytes[offset..]);
            assert_eq!(inner.payload().as_ptr(), bytes[offset..].as_ptr());
            assert!(!inner.ether_type().is_vlan());
            let mut owned = bytes.to_vec();
            let base = owned.as_ptr();
            let mut mutable = EthernetFrameMut::parse(&mut owned).unwrap();
            let mut view = mutable.encapsulated_mut_bounded(count).unwrap();
            assert_eq!(view.ether_type(), inner.ether_type());
            assert_eq!(view.as_ref().tags().len(), count);
            assert_eq!(view.payload_mut().as_ptr(), base.wrapping_add(offset));
            for (index, tag) in inner.tags().enumerate() {
                assert_eq!(view.set_tag_control(index, tag.control()), Some(()));
            }
            assert_eq!(view.set_tag_control(count, 0), None);
            assert_eq!(&*view.into_payload(), inner.payload());
            assert_eq!(owned.as_slice(), bytes);
            for (index, tag) in inner.tags().enumerate() {
                let start = 12 + index * 4;
                assert_eq!(
                    tag.ether_type().get(),
                    u16::from_be_bytes([bytes[start], bytes[start + 1]])
                );
            }
        }
    }
});
