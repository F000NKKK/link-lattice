//! Link-layer facade.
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

pub use model::{Capability, CapabilityProvider};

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
    let payload = frame
        .encapsulated()
        .map_err(ArpFrameError::Ethernet)?;
    if payload.ether_type() != ethernet::EtherType::ARP {
        return Err(ArpFrameError::NotArp);
    }
    arp::ArpPacketRef::parse(payload.payload()).map_err(ArpFrameError::Packet)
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
    }
}
