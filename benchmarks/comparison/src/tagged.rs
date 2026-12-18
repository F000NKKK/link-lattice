use super::{Decoder, Scenario, measure};
use etherparse::{Ethernet2Slice, SingleVlanSlice};
use link_lattice_ethernet::EthernetFrameRef;
use pnet_packet::{ethernet::EthernetPacket, vlan::VlanPacket};
use std::hint::black_box;

type Fields<'a> = ([u8; 6], [u8; 6], u16, usize, &'a [u8]);

pub(super) fn add_tags(frame: &mut [u8], scenario: Scenario) {
    match scenario {
        Scenario::Vlan => frame[12..18].copy_from_slice(&[0x81, 0x00, 0x10, 7, 0x08, 0x00]),
        Scenario::QinQ => {
            frame[12..22].copy_from_slice(&[0x88, 0xa8, 0x20, 42, 0x81, 0x00, 0x10, 7, 0x08, 0x00])
        }
        Scenario::Untagged => unreachable!("tagged benchmark requires VLAN"),
    }
}

#[inline]
fn link(bytes: &[u8]) -> Fields<'_> {
    let frame = EthernetFrameRef::parse(bytes).unwrap();
    let inner = frame.encapsulated().unwrap();
    (
        frame.source().octets(),
        frame.destination().octets(),
        inner.ether_type().get(),
        inner.tags().len(),
        inner.payload(),
    )
}

#[inline]
fn is_tag(kind: u16) -> bool {
    matches!(kind, 0x8100 | 0x88a8)
}

#[inline]
fn etherparse(bytes: &[u8]) -> Fields<'_> {
    let frame = Ethernet2Slice::from_slice_without_fcs(bytes).unwrap();
    let mut kind = frame.ether_type().0;
    let mut payload = frame.payload().payload;
    let mut tags = 0;
    while is_tag(kind) {
        let tag = SingleVlanSlice::from_slice(payload).unwrap();
        kind = tag.ether_type().0;
        payload = tag.payload_slice();
        tags += 1;
    }
    (frame.source(), frame.destination(), kind, tags, payload)
}

#[inline]
fn pnet(bytes: &[u8]) -> Fields<'_> {
    // The generated packet's payload borrow is tied to the packet value.
    // Reborrow the same input at its validated header boundary on each step.
    let frame = EthernetPacket::new(bytes).unwrap();
    let mut kind = frame.get_ethertype().0;
    let mut payload = &bytes[EthernetPacket::minimum_packet_size()..];
    let mut tags = 0;
    while is_tag(kind) {
        let tag = VlanPacket::new(payload).unwrap();
        kind = tag.get_ethertype().0;
        payload = &payload[VlanPacket::minimum_packet_size()..];
        tags += 1;
    }
    (
        frame.get_source().octets(),
        frame.get_destination().octets(),
        kind,
        tags,
        payload,
    )
}

pub(super) fn verify_fields(bytes: &[u8], scenario: Scenario) {
    let tag_count = scenario.tag_count();
    let expected = (
        bytes[6..12].try_into().unwrap(),
        bytes[..6].try_into().unwrap(),
        0x0800,
        tag_count,
        &bytes[14 + 4 * tag_count..],
    );
    for actual in [link(bytes), etherparse(bytes), pnet(bytes)] {
        assert_eq!(actual, expected);
        assert!(std::ptr::eq(actual.4, expected.4));
    }
}

pub(super) fn benchmark<'a>(decoder: Decoder, mut next: impl FnMut() -> &'a [u8]) {
    match decoder {
        Decoder::Link => measure("link-lattice", || {
            black_box(link(black_box(next())));
        }),
        Decoder::Etherparse => measure("etherparse", || {
            black_box(etherparse(black_box(next())));
        }),
        Decoder::Pnet => measure("pnet_packet", || {
            black_box(pnet(black_box(next())));
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame_corpus;

    #[test]
    fn all_three_decode_vlan_and_qinq_and_borrow_the_same_payload() {
        for scenario in [Scenario::Vlan, Scenario::QinQ] {
            let mut frame = frame_corpus(64, 1);
            add_tags(&mut frame, scenario);
            verify_fields(&frame, scenario);
        }
    }
}
