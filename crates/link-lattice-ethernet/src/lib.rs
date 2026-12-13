//! Borrowed Ethernet II frame views (without preamble or FCS).
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use link_lattice_model::MacAddress;

/// Ethernet II header size, excluding VLAN tags.
pub const HEADER_LEN: usize = 14;

/// EtherType, distinct from IEEE 802.3 length fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EtherType(u16);

impl EtherType {
    /// IPv4 payload.
    pub const IPV4: Self = Self(0x0800);
    /// ARP payload.
    pub const ARP: Self = Self(0x0806);
    /// IPv6 payload.
    pub const IPV6: Self = Self(0x86dd);

    /// Accepts only Ethernet II type values.
    pub const fn new(value: u16) -> Option<Self> {
        if value >= 1536 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// Wire value in host byte order.
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Frame validation failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The fixed header is incomplete.
    Truncated,
    /// Length-coded or reserved header value, not Ethernet II.
    NotEthernetIi,
}

impl core::fmt::Display for FrameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated Ethernet header"),
            Self::NotEthernetIi => f.write_str("not an Ethernet II frame"),
        }
    }
}

impl std::error::Error for FrameError {}

/// Validated, borrowed frame. Payload may include Ethernet padding.
#[derive(Debug)]
pub struct EthernetFrameRef<'a> {
    bytes: &'a [u8],
}

impl<'a> EthernetFrameRef<'a> {
    /// Parses one frame without copying payload bytes.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, FrameError> {
        if bytes.len() < HEADER_LEN {
            return Err(FrameError::Truncated);
        }
        EtherType::new(u16::from_be_bytes([bytes[12], bytes[13]]))
            .ok_or(FrameError::NotEthernetIi)?;
        Ok(Self { bytes })
    }

    /// Destination hardware address.
    pub fn destination(&self) -> MacAddress {
        MacAddress::new(self.bytes[..6].try_into().expect("validated header"))
    }

    /// Source hardware address.
    pub fn source(&self) -> MacAddress {
        MacAddress::new(self.bytes[6..12].try_into().expect("validated header"))
    }

    /// Outer EtherType; VLAN encapsulation is decoded separately.
    pub fn ether_type(&self) -> EtherType {
        EtherType(u16::from_be_bytes([self.bytes[12], self.bytes[13]]))
    }

    /// Borrows the payload without allocating.
    pub fn payload(&self) -> &'a [u8] {
        &self.bytes[HEADER_LEN..]
    }
}

/// Mutable Ethernet II frame, preserving header invariants.
pub struct EthernetFrameMut<'a> {
    bytes: &'a mut [u8],
}

impl<'a> EthernetFrameMut<'a> {
    /// Validates before allowing mutation.
    pub fn parse(bytes: &'a mut [u8]) -> Result<Self, FrameError> {
        EthernetFrameRef::parse(bytes)?;
        Ok(Self { bytes })
    }

    /// Updates the destination address in place.
    pub fn set_destination(&mut self, address: MacAddress) {
        self.bytes[..6].copy_from_slice(&address.octets());
    }

    /// Updates the source address in place.
    pub fn set_source(&mut self, address: MacAddress) {
        self.bytes[6..12].copy_from_slice(&address.octets());
    }

    /// Updates the outer protocol type.
    pub fn set_ether_type(&mut self, kind: EtherType) {
        self.bytes[12..14].copy_from_slice(&kind.get().to_be_bytes());
    }

    /// Mutably borrows the payload.
    pub fn payload_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[HEADER_LEN..]
    }

    /// Borrows the validated frame.
    pub fn as_ref(&self) -> EthernetFrameRef<'_> {
        EthernetFrameRef { bytes: self.bytes }
    }
}

/// Owned frame; parsing transfers the allocation without copying it.
pub struct EthernetFrame(Vec<u8>);

impl EthernetFrame {
    /// Validates and takes ownership, returning the original buffer on error.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, (FrameError, Vec<u8>)> {
        match EthernetFrameRef::parse(&bytes) {
            Ok(_) => Ok(Self(bytes)),
            Err(error) => Err((error, bytes)),
        }
    }

    /// Borrows the validated frame.
    pub fn as_ref(&self) -> EthernetFrameRef<'_> {
        EthernetFrameRef { bytes: &self.0 }
    }

    /// Mutably borrows the validated frame.
    pub fn as_mut(&mut self) -> EthernetFrameMut<'_> {
        EthernetFrameMut { bytes: &mut self.0 }
    }

    /// Returns the original allocation.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_headers() {
        assert!(matches!(
            EthernetFrameRef::parse(&[0; 13]),
            Err(FrameError::Truncated)
        ));
        assert!(matches!(
            EthernetFrameRef::parse(&[0; 14]),
            Err(FrameError::NotEthernetIi)
        ));
    }

    #[test]
    fn ownership_and_mutation_preserve_allocation() {
        let mut bytes = vec![0; 17];
        bytes[12..14].copy_from_slice(&EtherType::IPV4.get().to_be_bytes());
        let ptr = bytes.as_ptr();
        let mut frame = EthernetFrame::from_bytes(bytes).unwrap();
        frame.as_mut().set_source(MacAddress::new([1; 6]));
        frame.as_mut().payload_mut().copy_from_slice(&[1, 2, 3]);
        assert_eq!(frame.as_ref().source(), MacAddress::new([1; 6]));
        assert_eq!(frame.as_ref().payload(), &[1, 2, 3]);
        let bytes = frame.into_bytes();
        assert_eq!(bytes.as_ptr(), ptr);
    }
}
