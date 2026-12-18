use link_lattice::{
    BoundedArpFrameError,
    arp::{Operation, PACKET_LEN, encode_packet},
    ethernet::{EtherType, EthernetFrameMut, EthernetFrameRef, HEADER_LEN, VlanTag, encode_header},
    model::MacAddress,
    parse_arp_bounded, parse_arp_mut_bounded,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const VLAN_TAGS: usize = 2;
    const ARP_OFFSET: usize = HEADER_LEN + 4 * VLAN_TAGS;
    let sender = MacAddress::new([2, 0, 0, 0, 0, 1]);
    let tags = [
        VlanTag::new(EtherType::SERVICE_VLAN, 100).unwrap(),
        VlanTag::new(EtherType::VLAN, 42).unwrap(),
    ];
    let mut buffer = [0; ARP_OFFSET + PACKET_LEN + 2];
    let payload = encode_header(
        &mut buffer,
        MacAddress::new([255; 6]),
        sender,
        &tags,
        EtherType::ARP,
    )?;
    encode_packet(
        payload,
        Operation::REQUEST,
        sender,
        [192, 0, 2, 1],
        MacAddress::new([0; 6]),
        [192, 0, 2, 2],
    )?
    .fill(0xa5);

    let original = buffer;
    {
        let mut frame = EthernetFrameMut::parse(&mut buffer)?;
        assert!(matches!(
            parse_arp_mut_bounded(&mut frame, 1),
            Err(BoundedArpFrameError::TagLimit)
        ));
    }
    assert_eq!(buffer, original);

    let mut frame = EthernetFrameMut::parse(&mut buffer)?;
    parse_arp_mut_bounded(&mut frame, VLAN_TAGS)?.set_target_ip([192, 0, 2, 3]);

    let frame = EthernetFrameRef::parse(&buffer)?;
    let packet = parse_arp_bounded(&frame, VLAN_TAGS)?;
    assert_eq!(packet.target_ip_bytes(), &[192, 0, 2, 3]);
    assert!(std::ptr::eq(
        packet.as_bytes().as_slice(),
        &buffer[ARP_OFFSET..ARP_OFFSET + PACKET_LEN]
    ));
    assert_eq!(&buffer[..ARP_OFFSET], &original[..ARP_OFFSET]);
    assert_eq!(packet.padding(), &[0xa5, 0xa5]);
    Ok(())
}
