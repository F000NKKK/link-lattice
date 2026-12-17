//! Allocation-free ARP wire codec for Ethernet and IPv4.
//!
//! No neighbor cache, interface policy or network I/O is performed.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use link_lattice_model::MacAddress;

/// Length of an Ethernet/IPv4 ARP packet, excluding Ethernet padding.
pub const PACKET_LEN: usize = 28;

/// ARP operation code, preserving unknown wire values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation(u16);

impl Operation {
    /// Address resolution request.
    pub const REQUEST: Self = Self(1);
    /// Address resolution reply.
    pub const REPLY: Self = Self(2);

    /// Constructs an operation from its wire value in host byte order.
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    /// Returns the original operation code.
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// ARP decoding or encoding failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketError {
    /// The input or destination buffer is incomplete.
    Truncated,
    /// Hardware type, protocol type or address lengths do not match Ethernet/IPv4.
    UnsupportedFormat,
}

impl core::fmt::Display for PacketError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated ARP packet"),
            Self::UnsupportedFormat => f.write_str("unsupported ARP address format"),
        }
    }
}

impl core::error::Error for PacketError {}

/// ARP packet borrowing the original Ethernet/IPv4 address fields.
///
/// Bytes after the 28-byte packet are treated as padding. Operation codes and
/// address values are preserved without applying neighbor discovery policy.
#[derive(Debug, Clone, Copy)]
pub struct ArpPacketRef<'a> {
    packet: &'a [u8; PACKET_LEN],
    padding: &'a [u8],
}

impl<'a> ArpPacketRef<'a> {
    /// Validates the address format and minimum packet length.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, PacketError> {
        let header = bytes.get(..8).ok_or(PacketError::Truncated)?;
        if header[..6] != [0, 1, 8, 0, 6, 4] {
            return Err(PacketError::UnsupportedFormat);
        }
        let (packet, padding) = bytes
            .split_first_chunk::<PACKET_LEN>()
            .ok_or(PacketError::Truncated)?;
        Ok(Self { packet, padding })
    }

    /// Operation code in host byte order.
    pub fn operation(&self) -> Operation {
        Operation::new(u16::from_be_bytes([self.packet[6], self.packet[7]]))
    }

    /// Borrows the sender hardware address.
    pub fn sender_mac_bytes(&self) -> &'a [u8; 6] {
        self.packet[8..14].try_into().expect("fixed packet layout")
    }

    /// Sender hardware address as a canonical Link value.
    pub fn sender_mac(&self) -> MacAddress {
        MacAddress::new(*self.sender_mac_bytes())
    }

    /// Borrows the sender IPv4 wire octets.
    pub fn sender_ip_bytes(&self) -> &'a [u8; 4] {
        self.packet[14..18].try_into().expect("fixed packet layout")
    }

    /// Borrows the target hardware address.
    pub fn target_mac_bytes(&self) -> &'a [u8; 6] {
        self.packet[18..24].try_into().expect("fixed packet layout")
    }

    /// Target hardware address as a canonical Link value.
    pub fn target_mac(&self) -> MacAddress {
        MacAddress::new(*self.target_mac_bytes())
    }

    /// Borrows the target IPv4 wire octets.
    pub fn target_ip_bytes(&self) -> &'a [u8; 4] {
        self.packet[24..28].try_into().expect("fixed packet layout")
    }

    /// Borrows the complete packet without padding.
    pub fn as_bytes(&self) -> &'a [u8; PACKET_LEN] {
        self.packet
    }

    /// Borrows trailing bytes (typically Ethernet padding).
    pub fn padding(&self) -> &'a [u8] {
        self.padding
    }
}

/// Encodes an Ethernet/IPv4 ARP packet into caller-owned storage.
///
/// Returns the untouched remainder of the buffer. A short buffer is not
/// modified. IPv4 addresses are wire octets, not a second canonical IP type.
pub fn encode_packet(
    bytes: &mut [u8],
    operation: Operation,
    sender_mac: MacAddress,
    sender_ip: [u8; 4],
    target_mac: MacAddress,
    target_ip: [u8; 4],
) -> Result<&mut [u8], PacketError> {
    let (packet, remainder) = bytes
        .split_first_chunk_mut::<PACKET_LEN>()
        .ok_or(PacketError::Truncated)?;
    packet[..6].copy_from_slice(&[0, 1, 8, 0, 6, 4]);
    packet[6..8].copy_from_slice(&operation.get().to_be_bytes());
    packet[8..14].copy_from_slice(&sender_mac.octets());
    packet[14..18].copy_from_slice(&sender_ip);
    packet[18..24].copy_from_slice(&target_mac.octets());
    packet[24..28].copy_from_slice(&target_ip);
    Ok(remainder)
}

/// Mutable ARP packet view preserving the Ethernet/IPv4 address format.
///
/// The packet and any trailing Ethernet padding remain in the caller's buffer.
pub struct ArpPacketMut<'a> {
    packet: &'a mut [u8; PACKET_LEN],
    padding: &'a mut [u8],
}

impl<'a> ArpPacketMut<'a> {
    /// Validates the address format before granting mutable access.
    pub fn parse(bytes: &'a mut [u8]) -> Result<Self, PacketError> {
        let header = bytes.get(..8).ok_or(PacketError::Truncated)?;
        if header[..6] != [0, 1, 8, 0, 6, 4] {
            return Err(PacketError::UnsupportedFormat);
        }
        let (packet, padding) = bytes
            .split_first_chunk_mut::<PACKET_LEN>()
            .ok_or(PacketError::Truncated)?;
        Ok(Self { packet, padding })
    }

    /// Replaces the operation code without restricting unknown wire values.
    pub fn set_operation(&mut self, operation: Operation) {
        self.packet[6..8].copy_from_slice(&operation.get().to_be_bytes());
    }

    /// Replaces the sender hardware address in place.
    pub fn set_sender_mac(&mut self, address: MacAddress) {
        self.packet[8..14].copy_from_slice(&address.octets());
    }

    /// Replaces the sender IPv4 address in wire byte order.
    pub fn set_sender_ip(&mut self, address: [u8; 4]) {
        self.packet[14..18].copy_from_slice(&address);
    }

    /// Replaces the target hardware address in place.
    pub fn set_target_mac(&mut self, address: MacAddress) {
        self.packet[18..24].copy_from_slice(&address.octets());
    }

    /// Replaces the target IPv4 address in wire byte order.
    pub fn set_target_ip(&mut self, address: [u8; 4]) {
        self.packet[24..28].copy_from_slice(&address);
    }

    /// Mutably borrows trailing Ethernet padding without copying.
    pub fn padding_mut(&mut self) -> &mut [u8] {
        self.padding
    }

    /// Borrows the current packet fields without releasing the mutable view.
    pub fn as_ref(&self) -> ArpPacketRef<'_> {
        ArpPacketRef {
            packet: &*self.packet,
            padding: &*self.padding,
        }
    }
}

/// Ethernet/IPv4 ARP packet retaining its original byte-storage owner.
///
/// The owner can be a pool lease, driver-provided buffer, or other storage
/// exposing the ARP payload. Link does not allocate or copy packet bytes.
/// Trailing padding remains part of the original owner.
pub struct ArpPacket<B>(B);

impl<B: AsRef<[u8]>> ArpPacket<B> {
    /// Validates and takes ownership, returning the original owner on error.
    pub fn from_owner(owner: B) -> Result<Self, (PacketError, B)> {
        match ArpPacketRef::parse(owner.as_ref()) {
            Ok(_) => Ok(Self(owner)),
            Err(error) => Err((error, owner)),
        }
    }

    /// Borrows and validates the owner's current slice without copying.
    ///
    /// An owner may expose different bytes on subsequent calls. Retain this
    /// validated view while inspecting multiple fields.
    pub fn view(&self) -> Result<ArpPacketRef<'_>, PacketError> {
        ArpPacketRef::parse(self.0.as_ref())
    }

    /// Returns the original storage owner, including its trailing padding.
    pub fn into_owner(self) -> B {
        self.0
    }
}

impl<B: AsRef<[u8]> + AsMut<[u8]>> ArpPacket<B> {
    /// Mutably borrows and validates the owner's current writable slice.
    ///
    /// The writable slice need not be the same as the shared slice.
    /// No bytes are modified when validation fails.
    pub fn view_mut(&mut self) -> Result<ArpPacketMut<'_>, PacketError> {
        ArpPacketMut::parse(self.0.as_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static REQUEST: [u8; PACKET_LEN] = [
        0, 1, 8, 0, 6, 4, 0, 1, 2, 0, 0, 0, 0, 1, 192, 0, 2, 1, 0, 0, 0, 0, 0, 0, 192, 0, 2, 2,
    ];

    #[test]
    fn owned_packet_preserves_storage_and_padding() {
        let mut bytes = vec![0xa5; PACKET_LEN + 4].into_boxed_slice();
        bytes[..PACKET_LEN].copy_from_slice(&REQUEST);
        let base = bytes.as_ptr();
        let mut packet = ArpPacket::from_owner(bytes).unwrap();
        assert_eq!(packet.view().unwrap().as_bytes().as_ptr(), base);
        packet.view_mut().unwrap().set_operation(Operation::REPLY);
        packet.view_mut().unwrap().padding_mut()[1] = 42;
        let view = packet.view().unwrap();
        assert_eq!(view.operation(), Operation::REPLY);
        assert_eq!(view.as_bytes().as_ptr(), base);
        assert_eq!(view.padding().as_ptr(), base.wrapping_add(PACKET_LEN));
        assert_eq!(view.padding(), &[0xa5, 42, 0xa5, 0xa5]);
        let bytes = packet.into_owner();
        assert_eq!(bytes.as_ptr(), base);
        assert_eq!(bytes.len(), PACKET_LEN + 4);
    }

    #[test]
    fn rejected_packet_returns_the_unchanged_storage_owner() {
        for (mut bytes, expected) in [
            (REQUEST[..PACKET_LEN - 1].to_vec(), PacketError::Truncated),
            (REQUEST.to_vec(), PacketError::UnsupportedFormat),
        ] {
            if expected == PacketError::UnsupportedFormat {
                bytes[0] = 1;
            }
            let original = bytes.clone();
            let base = bytes.as_ptr();
            let Err((error, bytes)) = ArpPacket::from_owner(bytes) else {
                panic!("malformed packet accepted");
            };
            assert_eq!(error, expected);
            assert_eq!(bytes.as_ptr(), base);
            assert_eq!(bytes, original);
        }
    }

    #[test]
    fn validates_each_current_owner_slice() {
        use std::cell::Cell;

        struct Owner<'a> {
            read_valid: &'a Cell<bool>,
            write_valid: &'a Cell<bool>,
            packet: [u8; PACKET_LEN],
            invalid: [u8; PACKET_LEN],
        }

        impl AsRef<[u8]> for Owner<'_> {
            fn as_ref(&self) -> &[u8] {
                if self.read_valid.get() {
                    &self.packet
                } else {
                    &self.packet[..PACKET_LEN - 1]
                }
            }
        }

        impl AsMut<[u8]> for Owner<'_> {
            fn as_mut(&mut self) -> &mut [u8] {
                if self.write_valid.get() {
                    &mut self.packet
                } else {
                    &mut self.invalid
                }
            }
        }

        let read_valid = Cell::new(true);
        let write_valid = Cell::new(true);
        let mut packet = ArpPacket::from_owner(Owner {
            read_valid: &read_valid,
            write_valid: &write_valid,
            packet: REQUEST,
            invalid: [0; PACKET_LEN],
        })
        .unwrap_or_else(|(error, _)| panic!("valid owner rejected: {error}"));

        read_valid.set(false);
        assert!(matches!(packet.view(), Err(PacketError::Truncated)));
        read_valid.set(true);

        write_valid.set(false);
        assert!(packet.view().is_ok());
        assert!(matches!(
            packet.view_mut(),
            Err(PacketError::UnsupportedFormat)
        ));
        assert_eq!(packet.view().unwrap().as_bytes(), &REQUEST);

        write_valid.set(true);
        packet.view_mut().unwrap().set_operation(Operation::REPLY);
        assert_eq!(packet.view().unwrap().operation(), Operation::REPLY);
        assert_eq!(packet.into_owner().invalid, [0; PACKET_LEN]);
    }

    #[test]
    fn known_request_borrows_original_fields() {
        let packet = ArpPacketRef::parse(&REQUEST).unwrap();
        assert_eq!(packet.operation(), Operation::REQUEST);
        assert_eq!(packet.sender_mac(), MacAddress::new([2, 0, 0, 0, 0, 1]));
        assert_eq!(packet.target_mac(), MacAddress::new([0; 6]));
        assert_eq!(packet.sender_ip_bytes(), &[192, 0, 2, 1]);
        assert_eq!(packet.target_ip_bytes(), &[192, 0, 2, 2]);
        assert_eq!(packet.sender_mac_bytes().as_ptr(), REQUEST[8..].as_ptr());
        assert_eq!(packet.sender_ip_bytes().as_ptr(), REQUEST[14..].as_ptr());
        assert_eq!(packet.target_mac_bytes().as_ptr(), REQUEST[18..].as_ptr());
        assert_eq!(packet.target_ip_bytes().as_ptr(), REQUEST[24..].as_ptr());
        assert!(packet.padding().is_empty());
    }

    #[test]
    fn rejects_every_truncated_prefix_and_unsupported_format() {
        for len in 0..PACKET_LEN {
            assert!(matches!(
                ArpPacketRef::parse(&REQUEST[..len]),
                Err(PacketError::Truncated)
            ));
        }
        for index in 0..6 {
            let mut bytes = REQUEST;
            bytes[index] ^= 1;
            assert!(matches!(
                ArpPacketRef::parse(&bytes),
                Err(PacketError::UnsupportedFormat)
            ));
        }
    }

    #[test]
    fn encode_preserves_padding_and_unknown_operations() {
        for operation in [Operation::REQUEST, Operation::REPLY, Operation::new(0xffff)] {
            let mut bytes = [0xa5; 46];
            let base = bytes.as_ptr();
            let padding = encode_packet(
                &mut bytes,
                operation,
                MacAddress::new([2, 0, 0, 0, 0, 1]),
                [192, 0, 2, 1],
                MacAddress::new([0; 6]),
                [192, 0, 2, 2],
            )
            .unwrap();
            assert_eq!(padding.as_ptr(), base.wrapping_add(PACKET_LEN));
            assert_eq!(padding, &[0xa5; 18]);
            let packet = ArpPacketRef::parse(&bytes).unwrap();
            assert_eq!(packet.operation(), operation);
            assert_eq!(packet.padding(), &[0xa5; 18]);
            if operation == Operation::REQUEST {
                assert_eq!(packet.as_bytes(), &REQUEST);
            }
        }
    }

    #[test]
    fn mutable_view_updates_fields_without_moving_storage() {
        let mut bytes = [0xa5; PACKET_LEN + 4];
        bytes[..PACKET_LEN].copy_from_slice(&REQUEST);
        let base = bytes.as_ptr();
        let mut packet = ArpPacketMut::parse(&mut bytes).unwrap();
        packet.set_operation(Operation::REPLY);
        packet.set_sender_mac(MacAddress::new([2, 4, 6, 8, 10, 12]));
        packet.set_sender_ip([198, 51, 100, 1]);
        packet.set_target_mac(MacAddress::new([1, 3, 5, 7, 9, 11]));
        packet.set_target_ip([198, 51, 100, 2]);
        packet.padding_mut()[0] = 42;

        let view = packet.as_ref();
        assert_eq!(view.as_bytes().as_ptr(), base);
        assert_eq!(view.operation(), Operation::REPLY);
        assert_eq!(view.sender_mac(), MacAddress::new([2, 4, 6, 8, 10, 12]));
        assert_eq!(view.sender_ip_bytes(), &[198, 51, 100, 1]);
        assert_eq!(view.target_mac(), MacAddress::new([1, 3, 5, 7, 9, 11]));
        assert_eq!(view.target_ip_bytes(), &[198, 51, 100, 2]);
        assert_eq!(view.padding(), &[42, 0xa5, 0xa5, 0xa5]);
        assert_eq!(view.padding().as_ptr(), base.wrapping_add(PACKET_LEN));
    }

    #[test]
    fn mutable_view_rejects_invalid_input_without_mutation() {
        for len in 0..PACKET_LEN {
            let mut bytes = REQUEST[..len].to_vec();
            let original = bytes.clone();
            assert!(matches!(
                ArpPacketMut::parse(&mut bytes),
                Err(PacketError::Truncated)
            ));
            assert_eq!(bytes, original);
        }

        let mut bytes = REQUEST;
        bytes[0] ^= 1;
        let original = bytes;
        assert!(matches!(
            ArpPacketMut::parse(&mut bytes),
            Err(PacketError::UnsupportedFormat)
        ));
        assert_eq!(bytes, original);
    }

    #[test]
    fn short_output_is_unchanged() {
        let mut bytes = [0xa5; PACKET_LEN];
        for len in 0..PACKET_LEN {
            assert_eq!(
                encode_packet(
                    &mut bytes[..len],
                    Operation::REPLY,
                    MacAddress::new([1; 6]),
                    [1; 4],
                    MacAddress::new([2; 6]),
                    [2; 4],
                ),
                Err(PacketError::Truncated)
            );
            assert_eq!(bytes, [0xa5; PACKET_LEN]);
        }
    }
}
