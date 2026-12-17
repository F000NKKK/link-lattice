#![no_main]

use libfuzzer_sys::fuzz_target;
use link_lattice_arp::{ArpPacketRef, Operation, PACKET_LEN, encode_packet};

fuzz_target!(|bytes: &[u8]| {
    // Exercise the parser on arbitrary untrusted input.
    let _ = ArpPacketRef::parse(bytes);

    // Also derive a structurally valid Ethernet/IPv4 ARP packet from every
    // input so the field and round-trip paths receive continuous coverage.
    let mut packet = [0u8; PACKET_LEN];
    packet[..6].copy_from_slice(&[0, 1, 8, 0, 6, 4]);
    let copied = bytes.len().min(PACKET_LEN - 6);
    packet[6..6 + copied].copy_from_slice(&bytes[..copied]);

    let parsed = ArpPacketRef::parse(&packet).expect("constructed ARP format is valid");
    assert_eq!(parsed.as_bytes().as_ptr(), packet.as_ptr());
    assert_eq!(parsed.padding().as_ptr(), packet[PACKET_LEN..].as_ptr());
    assert_eq!(parsed.sender_mac_bytes().as_ptr(), packet[8..].as_ptr());
    assert_eq!(parsed.sender_ip_bytes().as_ptr(), packet[14..].as_ptr());
    assert_eq!(parsed.target_mac_bytes().as_ptr(), packet[18..].as_ptr());
    assert_eq!(parsed.target_ip_bytes().as_ptr(), packet[24..].as_ptr());

    let mut encoded = [0u8; PACKET_LEN];
    let remainder = encode_packet(
        &mut encoded,
        parsed.operation(),
        parsed.sender_mac(),
        *parsed.sender_ip_bytes(),
        parsed.target_mac(),
        *parsed.target_ip_bytes(),
    )
    .expect("fixed output buffer has the required size");
    assert!(remainder.is_empty());
    assert_eq!(encoded, packet);
    let reparsed = ArpPacketRef::parse(&encoded).expect("encoded packet remains valid");
    assert_eq!(reparsed.operation(), parsed.operation());
});
