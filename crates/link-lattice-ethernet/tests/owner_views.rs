use std::cell::Cell;

use link_lattice_ethernet::{EtherType, EthernetFrame, FrameError, HEADER_LEN};

#[derive(Clone, Copy, Debug)]
enum Selection {
    Ethernet,
    Truncated,
    LengthField,
}

// AsRef and AsMut neither promise repeatability nor have to expose one buffer.
#[derive(Debug)]
struct ChangingOwner<'a> {
    readable: &'a Cell<Selection>,
    writable: &'a Cell<Selection>,
    ethernet: [u8; HEADER_LEN + 1],
    length_frame: [u8; HEADER_LEN],
}

impl AsRef<[u8]> for ChangingOwner<'_> {
    fn as_ref(&self) -> &[u8] {
        match self.readable.get() {
            Selection::Ethernet => &self.ethernet,
            Selection::Truncated => &self.ethernet[..HEADER_LEN - 1],
            Selection::LengthField => &self.length_frame,
        }
    }
}

impl AsMut<[u8]> for ChangingOwner<'_> {
    fn as_mut(&mut self) -> &mut [u8] {
        match self.writable.get() {
            Selection::Ethernet => &mut self.ethernet,
            Selection::Truncated => &mut self.ethernet[..HEADER_LEN - 1],
            Selection::LengthField => &mut self.length_frame,
        }
    }
}

#[test]
fn validates_each_current_owner_view_and_keeps_original_storage() {
    let readable = Cell::new(Selection::Ethernet);
    let writable = Cell::new(Selection::Ethernet);
    let mut ethernet = [0; HEADER_LEN + 1];
    ethernet[12..14].copy_from_slice(&EtherType::IPV4.get().to_be_bytes());
    let mut frame = EthernetFrame::from_owner(ChangingOwner {
        readable: &readable,
        writable: &writable,
        ethernet,
        length_frame: [0; HEADER_LEN],
    })
    .unwrap();
    let original_payload = frame.view().unwrap().payload().as_ptr();

    for (selection, expected) in [
        (Selection::Truncated, FrameError::Truncated),
        (Selection::LengthField, FrameError::NotEthernetIi),
    ] {
        readable.set(selection);
        assert!(matches!(frame.view(), Err(error) if error == expected));

        // A valid shared view cannot certify an independently selected mutable view.
        readable.set(Selection::Ethernet);
        writable.set(selection);
        assert!(matches!(frame.view_mut(), Err(error) if error == expected));
        assert_eq!(frame.view().unwrap().payload(), &[0]);
    }

    writable.set(Selection::Ethernet);
    frame.view_mut().unwrap().payload_mut()[0] = 0xa5;
    let borrowed_again = frame.view().unwrap();
    assert_eq!(borrowed_again.payload().as_ptr(), original_payload);
    assert_eq!(borrowed_again.payload(), &[0xa5]);

    let owner = frame.into_owner();
    assert_eq!(owner.ethernet[HEADER_LEN], 0xa5);
    assert_eq!(owner.length_frame, [0; HEADER_LEN]);
}
