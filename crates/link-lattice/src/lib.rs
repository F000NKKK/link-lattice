#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

pub use link_lattice_arp as arp;
pub use link_lattice_ethernet as ethernet;
pub use link_lattice_model as model;

#[cfg(all(target_os = "macos", feature = "macos"))]
pub use link_lattice_backend_darwin as native;
#[cfg(all(target_os = "linux", feature = "linux"))]
pub use link_lattice_backend_linux as native;
#[cfg(all(windows, feature = "windows"))]
pub use link_lattice_backend_windows as native;

pub use link_lattice_platform as platform;
pub use platform::{Capability, CapabilityProvider, LinkControl};

/// Failure to locate or decode ARP inside an Ethernet frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArpFrameError {
    /// Ethernet header or VLAN encapsulation is malformed.
    Ethernet(ethernet::FrameError),
    /// The innermost EtherType is not ARP.
    NotArp,
    /// The ARP payload is truncated or uses another address format.
    Packet(arp::PacketError),
}

impl core::fmt::Display for ArpFrameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Ethernet(error) => core::fmt::Display::fmt(error, f),
            Self::NotArp => f.write_str("Ethernet payload is not ARP"),
            Self::Packet(error) => core::fmt::Display::fmt(error, f),
        }
    }
}

impl core::error::Error for ArpFrameError {}

/// Decodes an ARP packet carried by an Ethernet II frame, including VLAN/QinQ.
///
/// The returned packet borrows the original frame storage. No allocation or
/// payload copy is performed.
pub fn parse_arp<'a>(
    frame: &ethernet::EthernetFrameRef<'a>,
) -> Result<arp::ArpPacketRef<'a>, ArpFrameError> {
    let payload = frame.encapsulated().map_err(ArpFrameError::Ethernet)?;
    if payload.ether_type() != ethernet::EtherType::ARP {
        return Err(ArpFrameError::NotArp);
    }
    arp::ArpPacketRef::parse(payload.payload()).map_err(ArpFrameError::Packet)
}

/// Mutably borrows an ARP packet inside Ethernet II, VLAN or QinQ.
///
/// Validates the encapsulation and ARP format before granting access to the
/// original packet bytes. Ethernet addresses, VLAN headers and trailing padding
/// remain in the caller's storage. No network I/O or allocation is performed.
pub fn parse_arp_mut<'a>(
    frame: &'a mut ethernet::EthernetFrameMut<'_>,
) -> Result<arp::ArpPacketMut<'a>, ArpFrameError> {
    let payload = frame.encapsulated_mut().map_err(ArpFrameError::Ethernet)?;
    if payload.ether_type() != ethernet::EtherType::ARP {
        return Err(ArpFrameError::NotArp);
    }
    arp::ArpPacketMut::parse(payload.into_payload()).map_err(ArpFrameError::Packet)
}

/// Reports capabilities of the selected native backend.
/// Returns an empty set when no matching native backend is enabled.
pub fn capabilities() -> Capability {
    #[cfg(any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "macos", feature = "macos"),
        all(windows, feature = "windows"),
    ))]
    {
        native::NativeCapabilities.capabilities()
    }
    #[cfg(not(any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "macos", feature = "macos"),
        all(windows, feature = "windows"),
    )))]
    {
        Capability::empty()
    }
}

/// Checks whether the selected backend implements every requested capability.
pub fn supports(requested: Capability) -> bool {
    capabilities().contains(requested)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_arp_inside_vlan_ethernet_without_copying() {
        let mut bytes = [0u8; ethernet::HEADER_LEN + 4 + arp::PACKET_LEN];
        let tag = ethernet::VlanTag::new(ethernet::EtherType::VLAN, 42).unwrap();
        let payload = ethernet::encode_header(
            &mut bytes,
            model::MacAddress::new([2; 6]),
            model::MacAddress::new([4; 6]),
            &[tag],
            ethernet::EtherType::ARP,
        )
        .unwrap();
        arp::encode_packet(
            payload,
            arp::Operation::REQUEST,
            model::MacAddress::new([2, 0, 0, 0, 0, 1]),
            [192, 0, 2, 1],
            model::MacAddress::new([0; 6]),
            [192, 0, 2, 2],
        )
        .unwrap();

        let base = bytes.as_ptr();
        let frame = ethernet::EthernetFrameRef::parse(&bytes).unwrap();
        let packet = parse_arp(&frame).unwrap();
        assert_eq!(packet.operation(), arp::Operation::REQUEST);
        assert_eq!(packet.sender_ip_bytes(), &[192, 0, 2, 1]);
        assert_eq!(
            packet.as_bytes().as_ptr(),
            base.wrapping_add(ethernet::HEADER_LEN + 4)
        );
    }

    #[test]
    fn mutates_arp_inside_qinq_without_touching_ethernet_headers() {
        let mut bytes = [0xa5; ethernet::HEADER_LEN + 8 + arp::PACKET_LEN + 2];
        let tags = [
            ethernet::VlanTag::new(ethernet::EtherType::SERVICE_VLAN, 100).unwrap(),
            ethernet::VlanTag::new(ethernet::EtherType::VLAN, 200).unwrap(),
        ];
        let payload = ethernet::encode_header(
            &mut bytes,
            model::MacAddress::new([2; 6]),
            model::MacAddress::new([4; 6]),
            &tags,
            ethernet::EtherType::ARP,
        )
        .unwrap();
        arp::encode_packet(
            payload,
            arp::Operation::REQUEST,
            model::MacAddress::new([2; 6]),
            [192, 0, 2, 1],
            model::MacAddress::new([0; 6]),
            [192, 0, 2, 2],
        )
        .unwrap();
        let original = bytes;
        let base = bytes.as_ptr();
        let mut frame = ethernet::EthernetFrameMut::parse(&mut bytes).unwrap();
        let mut packet = parse_arp_mut(&mut frame).unwrap();
        assert_eq!(
            packet.as_ref().as_bytes().as_ptr(),
            base.wrapping_add(ethernet::HEADER_LEN + 8)
        );
        packet.set_operation(arp::Operation::REPLY);
        packet.set_target_mac(model::MacAddress::new([6; 6]));
        assert_eq!(bytes[..22], original[..22]);
        let frame = ethernet::EthernetFrameRef::parse(&bytes).unwrap();
        let packet = parse_arp(&frame).unwrap();
        assert_eq!(packet.operation(), arp::Operation::REPLY);
        assert_eq!(packet.target_mac(), model::MacAddress::new([6; 6]));
        assert_eq!(packet.padding(), &[0xa5; 2]);
    }

    #[test]
    fn mutable_arp_rejects_invalid_input_without_writing() {
        let mut bytes = [0; ethernet::HEADER_LEN];
        bytes[12..14].copy_from_slice(&ethernet::EtherType::IPV4.get().to_be_bytes());
        let original = bytes;
        let mut frame = ethernet::EthernetFrameMut::parse(&mut bytes).unwrap();
        assert!(matches!(
            parse_arp_mut(&mut frame),
            Err(ArpFrameError::NotArp)
        ));
        assert_eq!(bytes, original);

        bytes[12..14].copy_from_slice(&ethernet::EtherType::ARP.get().to_be_bytes());
        let original = bytes;
        let mut frame = ethernet::EthernetFrameMut::parse(&mut bytes).unwrap();
        assert!(matches!(
            parse_arp_mut(&mut frame),
            Err(ArpFrameError::Packet(arp::PacketError::Truncated))
        ));
        assert_eq!(bytes, original);

        bytes[12..14].copy_from_slice(&ethernet::EtherType::VLAN.get().to_be_bytes());
        let original = bytes;
        let mut frame = ethernet::EthernetFrameMut::parse(&mut bytes).unwrap();
        assert!(matches!(
            parse_arp_mut(&mut frame),
            Err(ArpFrameError::Ethernet(ethernet::FrameError::Truncated))
        ));
        assert_eq!(bytes, original);
    }

    #[test]
    fn parse_arp_rejects_non_arp_and_malformed_vlan_frames() {
        let mut bytes = [0u8; ethernet::HEADER_LEN];
        bytes[12..14].copy_from_slice(&ethernet::EtherType::IPV4.get().to_be_bytes());
        let frame = ethernet::EthernetFrameRef::parse(&bytes).unwrap();
        assert!(matches!(parse_arp(&frame), Err(ArpFrameError::NotArp)));

        bytes[12..14].copy_from_slice(&ethernet::EtherType::VLAN.get().to_be_bytes());
        let frame = ethernet::EthernetFrameRef::parse(&bytes).unwrap();
        assert!(matches!(
            parse_arp(&frame),
            Err(ArpFrameError::Ethernet(ethernet::FrameError::Truncated))
        ));
    }

    #[test]
    fn facade_reports_selected_backend() {
        #[cfg(any(
            all(target_os = "linux", feature = "linux"),
            all(target_os = "macos", feature = "macos"),
            all(windows, feature = "windows"),
        ))]
        assert_eq!(capabilities(), native::NativeCapabilities.capabilities());
        #[cfg(not(any(
            all(target_os = "linux", feature = "linux"),
            all(target_os = "macos", feature = "macos"),
            all(windows, feature = "windows"),
        )))]
        assert_eq!(capabilities(), Capability::empty());
        assert_eq!(
            supports(Capability::MAC_READ),
            capabilities().contains(Capability::MAC_READ)
        );
        #[cfg(any(
            all(target_os = "linux", feature = "linux"),
            all(windows, feature = "windows"),
        ))]
        assert!(supports(Capability::CARRIER_READ));
        #[cfg(not(any(
            all(target_os = "linux", feature = "linux"),
            all(windows, feature = "windows"),
        )))]
        assert!(!supports(Capability::CARRIER_READ));
    }
}
