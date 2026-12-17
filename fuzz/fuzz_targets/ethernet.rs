#![no_main]

use libfuzzer_sys::fuzz_target;
use link_lattice_ethernet::{EthernetFrameRef, HEADER_LEN};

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
