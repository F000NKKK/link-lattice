#![doc = include_str!("../README.md")]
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
    /// IEEE 802.1Q customer VLAN tag.
    pub const VLAN: Self = Self(0x8100);
    /// IEEE 802.1ad service VLAN tag.
    pub const SERVICE_VLAN: Self = Self(0x88a8);

    /// Whether this type introduces a supported VLAN tag.
    #[inline]
    pub const fn is_vlan(self) -> bool {
        Self::is_vlan_value(self.0)
    }

    #[inline]
    const fn is_vlan_value(value: u16) -> bool {
        matches!(value, 0x8100 | 0x88a8)
    }

    /// Accepts only Ethernet II type values.
    #[inline]
    pub const fn new(value: u16) -> Option<Self> {
        if value >= 1536 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// Wire value in host byte order.
    #[inline]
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

/// Failure to decode encapsulation within a caller-defined tag budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundedFrameError {
    /// Malformed Ethernet encapsulation.
    Frame(FrameError),
    /// The configured VLAN depth was exceeded.
    TagLimit,
}

impl From<FrameError> for BoundedFrameError {
    fn from(error: FrameError) -> Self {
        Self::Frame(error)
    }
}

impl core::fmt::Display for BoundedFrameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Frame(error) => core::fmt::Display::fmt(error, f),
            Self::TagLimit => f.write_str("VLAN tag limit exceeded"),
        }
    }
}

impl std::error::Error for BoundedFrameError {}

/// Failure to encode an Ethernet II header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderEncodeError {
    /// The destination buffer cannot contain the complete header.
    BufferTooSmall,
    /// The final EtherType would introduce another VLAN tag.
    VlanPayloadType,
}

impl core::fmt::Display for HeaderEncodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BufferTooSmall => f.write_str("Ethernet header buffer too small"),
            Self::VlanPayloadType => f.write_str("final EtherType must not be a VLAN tag"),
        }
    }
}

impl std::error::Error for HeaderEncodeError {}

/// Writes an Ethernet II header with optional VLAN tags in outer-to-inner order.
///
/// Returns the remaining writable payload in the original buffer. No allocation,
/// payload copy, padding or FCS generation is performed. On error the entire
/// buffer is unchanged. Reserved VLAN control values are preserved verbatim.
pub fn encode_header<'a>(
    bytes: &'a mut [u8],
    destination: MacAddress,
    source: MacAddress,
    tags: &[VlanTag],
    payload_type: EtherType,
) -> Result<&'a mut [u8], HeaderEncodeError> {
    if payload_type.is_vlan() {
        return Err(HeaderEncodeError::VlanPayloadType);
    }
    let header_len = tags
        .len()
        .checked_mul(4)
        .and_then(|len| len.checked_add(HEADER_LEN))
        .ok_or(HeaderEncodeError::BufferTooSmall)?;
    if bytes.len() < header_len {
        return Err(HeaderEncodeError::BufferTooSmall);
    }
    let (header, payload) = bytes.split_at_mut(header_len);
    header[..6].copy_from_slice(&destination.octets());
    header[6..12].copy_from_slice(&source.octets());
    let fields = &mut header[12..];
    let (tag_fields, final_type) = fields.split_at_mut(tags.len() * 4);
    let (tag_fields, remainder) = tag_fields.as_chunks_mut::<4>();
    debug_assert!(remainder.is_empty());
    for (field, tag) in tag_fields.iter_mut().zip(tags) {
        field[..2].copy_from_slice(&tag.kind.get().to_be_bytes());
        field[2..].copy_from_slice(&tag.control.to_be_bytes());
    }
    final_type.copy_from_slice(&payload_type.get().to_be_bytes());
    Ok(payload)
}

/// Validated, borrowed frame. Payload may include Ethernet padding.
#[derive(Debug)]
pub struct EthernetFrameRef<'a> {
    header: &'a [u8; HEADER_LEN],
    payload: &'a [u8],
}

impl<'a> EthernetFrameRef<'a> {
    /// Parses one frame without copying payload bytes.
    #[inline]
    pub fn parse(bytes: &'a [u8]) -> Result<Self, FrameError> {
        let (header, payload) = bytes
            .split_first_chunk::<HEADER_LEN>()
            .ok_or(FrameError::Truncated)?;
        EtherType::new(u16::from_be_bytes([header[12], header[13]]))
            .ok_or(FrameError::NotEthernetIi)?;
        Ok(Self { header, payload })
    }

    /// Destination hardware address, borrowed from the original frame.
    #[inline]
    pub fn destination_bytes(&self) -> &'a [u8; 6] {
        self.header[..6].try_into().expect("validated header")
    }

    /// Source hardware address, borrowed from the original frame.
    #[inline]
    pub fn source_bytes(&self) -> &'a [u8; 6] {
        self.header[6..12].try_into().expect("validated header")
    }

    /// Destination hardware address as a canonical scalar value.
    #[inline]
    pub fn destination(&self) -> MacAddress {
        MacAddress::new(*self.destination_bytes())
    }

    /// Source hardware address as a canonical scalar value.
    #[inline]
    pub fn source(&self) -> MacAddress {
        MacAddress::new(*self.source_bytes())
    }

    /// Outer EtherType; VLAN encapsulation is decoded separately.
    #[inline]
    pub fn ether_type(&self) -> EtherType {
        EtherType(u16::from_be_bytes([self.header[12], self.header[13]]))
    }

    /// Decodes stacked IEEE 802.1Q/802.1ad tags without copying.
    /// The original outer type and payload methods retain their semantics.
    #[inline]
    pub fn encapsulated(&self) -> Result<EncapsulatedRef<'a>, FrameError> {
        match self.decode_encapsulation::<false>(0) {
            Ok(inner) => Ok(inner),
            Err(BoundedFrameError::Frame(error)) => Err(error),
            Err(BoundedFrameError::TagLimit) => unreachable!("unbounded decoder"),
        }
    }

    /// Decodes encapsulation with a caller-defined maximum VLAN depth.
    ///
    /// Returns an error before scanning beyond the allowed number of tags.
    /// Untagged frames are accepted even when the limit is zero.
    pub fn encapsulated_bounded(
        &self,
        max_tags: usize,
    ) -> Result<EncapsulatedRef<'a>, BoundedFrameError> {
        self.decode_encapsulation::<true>(max_tags)
    }

    #[inline]
    fn decode_encapsulation<const BOUNDED: bool>(
        &self,
        max_tags: usize,
    ) -> Result<EncapsulatedRef<'a>, BoundedFrameError> {
        let outer_type = self.ether_type();
        let mut kind = outer_type.get();
        let original = self.payload();
        let mut payload = original;
        let mut remaining = max_tags;
        while EtherType::is_vlan_value(kind) {
            if BOUNDED {
                if remaining == 0 {
                    return Err(BoundedFrameError::TagLimit);
                }
                remaining -= 1;
            }
            let (tag, rest) = payload
                .split_first_chunk::<4>()
                .ok_or(FrameError::Truncated)?;
            kind = u16::from_be_bytes([tag[2], tag[3]]);
            payload = rest;
        }
        // Every supported TPID is an EtherType. Only the field that terminates
        // the VLAN chain can fall in the IEEE 802.3 length/undefined range.
        let inner_type = EtherType::new(kind).ok_or(FrameError::NotEthernetIi)?;
        Ok(EncapsulatedRef {
            outer_type,
            inner_type,
            tag_bytes: &original[..original.len() - payload.len()],
            payload,
        })
    }

    /// Borrows the payload without allocating.
    #[inline]
    pub fn payload(&self) -> &'a [u8] {
        self.payload
    }
}

/// A VLAN tag's protocol identifier and tag control information.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VlanTag {
    kind: EtherType,
    control: u16,
}

impl VlanTag {
    /// Constructs a tag from a supported TPID and raw 16-bit control field.
    ///
    /// Preserves reserved wire values; does not impose a VLAN policy.
    pub const fn new(kind: EtherType, control: u16) -> Option<Self> {
        if kind.is_vlan() {
            Some(Self { kind, control })
        } else {
            None
        }
    }

    /// Raw tag control information (TCI), in host byte order.
    pub const fn control(self) -> u16 {
        self.control
    }

    /// Tag protocol identifier (TPID).
    #[inline]
    pub const fn ether_type(self) -> EtherType {
        self.kind
    }

    /// Priority code point (PCP).
    pub const fn priority(self) -> u8 {
        (self.control >> 13) as u8
    }

    /// Drop eligible indicator (DEI).
    pub const fn drop_eligible(self) -> bool {
        self.control & 0x1000 != 0
    }

    /// Twelve-bit VLAN identifier (VID), including reserved wire values.
    pub const fn id(self) -> u16 {
        self.control & 0x0fff
    }
}

/// Validated encapsulated payload and borrowed VLAN tag bytes.
/// Tag semantics and FCS are not validated.
#[derive(Debug, Clone, Copy)]
pub struct EncapsulatedRef<'a> {
    outer_type: EtherType,
    inner_type: EtherType,
    tag_bytes: &'a [u8],
    payload: &'a [u8],
}

impl<'a> EncapsulatedRef<'a> {
    /// EtherType following the final VLAN tag, or the outer type if untagged.
    #[inline]
    pub fn ether_type(&self) -> EtherType {
        self.inner_type
    }

    /// Original payload after all VLAN tags, possibly including padding.
    #[inline]
    pub fn payload(&self) -> &'a [u8] {
        self.payload
    }

    /// VLAN tags in outer-to-inner order, with no intermediate collection.
    #[inline]
    pub fn tags(&self) -> impl ExactSizeIterator<Item = VlanTag> + 'a {
        let outer_type = self.outer_type;
        let (tags, remainder) = self.tag_bytes.as_chunks::<4>();
        debug_assert!(remainder.is_empty());
        tags.iter().enumerate().map(move |(index, bytes)| {
            let kind = if index == 0 {
                outer_type
            } else {
                let previous = &tags[index - 1];
                EtherType(u16::from_be_bytes([previous[2], previous[3]]))
            };
            VlanTag {
                kind,
                control: u16::from_be_bytes([bytes[0], bytes[1]]),
            }
        })
    }
}

/// Validated mutable VLAN encapsulation borrowing the original frame.
///
/// Tag control fields and the innermost payload can be edited in place.
/// Protocol identifiers and the number of tags cannot be changed through
/// this view, so its decoded layout remains valid for the duration of the borrow.
pub struct EncapsulatedMut<'a> {
    outer_type: EtherType,
    inner_type: EtherType,
    tag_bytes: &'a mut [u8],
    payload: &'a mut [u8],
}

impl<'a> EncapsulatedMut<'a> {
    /// EtherType following the final VLAN tag, or the outer type if untagged.
    pub fn ether_type(&self) -> EtherType {
        self.inner_type
    }

    /// Borrows the current tags and payload without releasing the mutable view.
    pub fn as_ref(&self) -> EncapsulatedRef<'_> {
        EncapsulatedRef {
            outer_type: self.outer_type,
            inner_type: self.inner_type,
            tag_bytes: self.tag_bytes,
            payload: self.payload,
        }
    }

    /// Replaces the raw TCI of the tag at the outer-to-inner index.
    ///
    /// Returns None without changing the frame when the index is out of range.
    /// All sixteen control bits, including reserved values, are preserved.
    pub fn set_tag_control(&mut self, index: usize, control: u16) -> Option<()> {
        let (tags, remainder) = self.tag_bytes.as_chunks_mut::<4>();
        debug_assert!(remainder.is_empty());
        tags.get_mut(index)?[..2].copy_from_slice(&control.to_be_bytes());
        Some(())
    }

    /// Mutably borrows the innermost payload, possibly including padding.
    pub fn payload_mut(&mut self) -> &mut [u8] {
        self.payload
    }

    /// Consumes the view and returns the original mutable innermost payload.
    pub fn into_payload(self) -> &'a mut [u8] {
        self.payload
    }
}

/// Mutable Ethernet II frame, preserving header invariants.
pub struct EthernetFrameMut<'a> {
    header: &'a mut [u8; HEADER_LEN],
    payload: &'a mut [u8],
}

impl<'a> EthernetFrameMut<'a> {
    /// Validates before allowing mutation.
    #[inline]
    pub fn parse(bytes: &'a mut [u8]) -> Result<Self, FrameError> {
        let (header, payload) = bytes
            .split_first_chunk_mut::<HEADER_LEN>()
            .ok_or(FrameError::Truncated)?;
        EtherType::new(u16::from_be_bytes([header[12], header[13]]))
            .ok_or(FrameError::NotEthernetIi)?;
        Ok(Self { header, payload })
    }

    /// Updates the destination address in place.
    pub fn set_destination(&mut self, address: MacAddress) {
        self.header[..6].copy_from_slice(&address.octets());
    }

    /// Updates the source address in place.
    pub fn set_source(&mut self, address: MacAddress) {
        self.header[6..12].copy_from_slice(&address.octets());
    }

    /// Updates the outer protocol type.
    pub fn set_ether_type(&mut self, kind: EtherType) {
        self.header[12..14].copy_from_slice(&kind.get().to_be_bytes());
    }

    /// Validates stacked VLAN tags and borrows their controls and inner payload.
    ///
    /// No bytes are modified on failure. The view borrows the original frame.
    pub fn encapsulated_mut(&mut self) -> Result<EncapsulatedMut<'_>, FrameError> {
        match self.decode_encapsulation_mut::<false>(0) {
            Ok(inner) => Ok(inner),
            Err(BoundedFrameError::Frame(error)) => Err(error),
            Err(BoundedFrameError::TagLimit) => unreachable!("unbounded decoder"),
        }
    }

    /// Mutably borrows encapsulation within a caller-defined maximum tag depth.
    ///
    /// Uses the same error precedence and tag budget as the read-only decoder.
    pub fn encapsulated_mut_bounded(
        &mut self,
        max_tags: usize,
    ) -> Result<EncapsulatedMut<'_>, BoundedFrameError> {
        self.decode_encapsulation_mut::<true>(max_tags)
    }

    fn decode_encapsulation_mut<const BOUNDED: bool>(
        &mut self,
        max_tags: usize,
    ) -> Result<EncapsulatedMut<'_>, BoundedFrameError> {
        let (outer_type, inner_type, tag_len) = {
            let frame = self.as_ref();
            let inner = frame.decode_encapsulation::<BOUNDED>(max_tags)?;
            (inner.outer_type, inner.inner_type, inner.tag_bytes.len())
        };
        let (tag_bytes, payload) = self.payload.split_at_mut(tag_len);
        Ok(EncapsulatedMut {
            outer_type,
            inner_type,
            tag_bytes,
            payload,
        })
    }

    /// Mutably borrows the payload.
    pub fn payload_mut(&mut self) -> &mut [u8] {
        self.payload
    }

    /// Borrows the validated frame.
    pub fn as_ref(&self) -> EthernetFrameRef<'_> {
        EthernetFrameRef {
            header: self.header,
            payload: self.payload,
        }
    }
}

/// Ethernet frame retaining its original storage owner.
///
/// A driver ring slot, Materia buffer, vector, or other byte owner can be moved in directly.
pub struct EthernetFrame<B>(B);

impl<B: AsRef<[u8]>> EthernetFrame<B> {
    /// Validates and takes ownership, returning the original owner on error.
    pub fn from_owner(owner: B) -> Result<Self, (FrameError, B)> {
        match EthernetFrameRef::parse(owner.as_ref()) {
            Ok(_) => Ok(Self(owner)),
            Err(error) => Err((error, owner)),
        }
    }

    /// Borrows the frame without copying; validates the current slice.
    ///
    /// An owner may return a different slice on a later call. Cache the
    /// validated reference within one borrow when reading multiple fields.
    pub fn view(&self) -> Result<EthernetFrameRef<'_>, FrameError> {
        EthernetFrameRef::parse(self.0.as_ref())
    }

    /// Returns the original storage owner unchanged.
    pub fn into_owner(self) -> B {
        self.0
    }
}

impl<B: AsRef<[u8]> + AsMut<[u8]>> EthernetFrame<B> {
    /// Mutably borrows the current slice after structural validation.
    ///
    /// A valid shared view does not certify the slice returned by `AsMut`.
    /// Read through the resulting view or use its `as_ref` without revalidation.
    pub fn view_mut(&mut self) -> Result<EthernetFrameMut<'_>, FrameError> {
        EthernetFrameMut::parse(self.0.as_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipping_tags_preserves_tpid_and_remaining_length() {
        let mut bytes = [0; HEADER_LEN + 16];
        let known = [
            VlanTag::new(EtherType::VLAN, 17).unwrap(),
            VlanTag::new(EtherType::SERVICE_VLAN, 42).unwrap(),
            VlanTag::new(EtherType::VLAN, 0x1007).unwrap(),
            VlanTag::new(EtherType::SERVICE_VLAN, 99).unwrap(),
        ];
        encode_header(
            &mut bytes,
            MacAddress::new([2; 6]),
            MacAddress::new([4; 6]),
            &known,
            EtherType::IPV4,
        )
        .unwrap();
        let inner = EthernetFrameRef::parse(&bytes)
            .unwrap()
            .encapsulated()
            .unwrap();
        let mut tags = inner.tags();
        assert_eq!(tags.nth(1), Some(known[1]));
        assert_eq!(tags.len(), 2);
        assert_eq!(tags.next(), Some(known[2]));
        assert_eq!(tags.next(), Some(known[3]));
        assert_eq!(tags.len(), 0);
        assert!(tags.next().is_none());

        let mut tags = inner.tags();
        assert!(tags.nth(usize::MAX).is_none());
        assert_eq!(tags.len(), 0);
        assert!(tags.next().is_none());
    }

    #[test]
    fn mutable_encapsulation_preserves_layout_and_storage() {
        let mut bytes = [0xa5; HEADER_LEN + 8 + 4];
        let tags = [
            VlanTag::new(EtherType::SERVICE_VLAN, 12).unwrap(),
            VlanTag::new(EtherType::VLAN, 34).unwrap(),
        ];
        encode_header(
            &mut bytes,
            MacAddress::new([2; 6]),
            MacAddress::new([4; 6]),
            &tags,
            EtherType::IPV4,
        )
        .unwrap();
        let base = bytes.as_ptr();
        let mut frame = EthernetFrameMut::parse(&mut bytes).unwrap();
        let mut inner = frame.encapsulated_mut_bounded(2).unwrap();
        assert_eq!(inner.ether_type(), EtherType::IPV4);
        assert_eq!(inner.as_ref().tags().len(), 2);
        assert_eq!(inner.set_tag_control(0, 0xffff), Some(()));
        assert_eq!(inner.set_tag_control(1, 0x7123), Some(()));
        assert_eq!(inner.set_tag_control(2, 0), None);
        assert_eq!(inner.set_tag_control(usize::MAX, 0), None);
        {
            let read = inner.as_ref();
            let mut tags = read.tags();
            assert_eq!(tags.next().unwrap().control(), 0xffff);
            assert_eq!(tags.next().unwrap().control(), 0x7123);
            assert!(tags.next().is_none());
        }
        assert_eq!(inner.payload_mut().as_ptr(), base.wrapping_add(22));
        inner.payload_mut()[0] = 42;
        let payload = inner.into_payload();
        payload[1] = 43;
        assert_eq!(payload.as_ptr(), base.wrapping_add(22));
        let read = EthernetFrameRef::parse(&bytes).unwrap();
        assert_eq!(read.destination(), MacAddress::new([2; 6]));
        assert_eq!(read.source(), MacAddress::new([4; 6]));
        assert_eq!(read.ether_type(), EtherType::SERVICE_VLAN);
        let decoded = read.encapsulated().unwrap();
        assert_eq!(decoded.ether_type(), EtherType::IPV4);
        assert_eq!(decoded.payload(), &[42, 43, 0xa5, 0xa5]);
        assert!(
            decoded
                .tags()
                .map(|tag| tag.ether_type())
                .eq([EtherType::SERVICE_VLAN, EtherType::VLAN])
        );
    }

    #[test]
    fn mutable_encapsulation_rejects_bad_layout_before_mutation() {
        let mut bytes = [0; HEADER_LEN + 4];
        bytes[12..14].copy_from_slice(&EtherType::VLAN.get().to_be_bytes());
        bytes[16..18].copy_from_slice(&EtherType::VLAN.get().to_be_bytes());
        let original = bytes;
        let mut frame = EthernetFrameMut::parse(&mut bytes).unwrap();
        assert!(matches!(
            frame.encapsulated_mut_bounded(1),
            Err(BoundedFrameError::TagLimit)
        ));
        assert!(matches!(
            frame.encapsulated_mut(),
            Err(FrameError::Truncated)
        ));
        assert_eq!(bytes, original);

        bytes[16..18].copy_from_slice(&1500u16.to_be_bytes());
        let original = bytes;
        let mut frame = EthernetFrameMut::parse(&mut bytes).unwrap();
        assert!(matches!(
            frame.encapsulated_mut(),
            Err(FrameError::NotEthernetIi)
        ));
        assert_eq!(bytes, original);
    }

    #[test]
    fn mutable_untagged_payload_accepts_zero_tag_budget() {
        let mut bytes = [0; HEADER_LEN + 1];
        bytes[12..14].copy_from_slice(&EtherType::ARP.get().to_be_bytes());
        let base = bytes.as_ptr();
        let mut frame = EthernetFrameMut::parse(&mut bytes).unwrap();
        let mut inner = frame.encapsulated_mut_bounded(0).unwrap();
        assert_eq!(inner.as_ref().tags().len(), 0);
        assert_eq!(inner.set_tag_control(0, 1), None);
        assert_eq!(inner.ether_type(), EtherType::ARP);
        let payload = inner.into_payload();
        assert_eq!(payload.as_ptr(), base.wrapping_add(HEADER_LEN));
        payload[0] = 1;
        assert_eq!(bytes[HEADER_LEN], 1);
    }

    #[test]
    fn header_encoding_round_trips_without_touching_payload() {
        let destination = MacAddress::new([2; 6]);
        let source = MacAddress::new([4; 6]);
        let tags = [
            VlanTag::new(EtherType::SERVICE_VLAN, 0xb064).unwrap(),
            VlanTag::new(EtherType::VLAN, 0xffff).unwrap(),
        ];
        for count in 0..=tags.len() {
            let mut bytes = [0xa5; 25];
            let base = bytes.as_ptr();
            let offset = HEADER_LEN + count * 4;
            let payload = encode_header(
                &mut bytes,
                destination,
                source,
                &tags[..count],
                EtherType::IPV6,
            )
            .unwrap();
            assert_eq!(payload.as_ptr(), base.wrapping_add(offset));
            assert!(payload.iter().all(|&byte| byte == 0xa5));
            payload[0] = 42;

            let frame = EthernetFrameRef::parse(&bytes).unwrap();
            let inner = frame.encapsulated().unwrap();
            assert_eq!(frame.destination(), destination);
            assert_eq!(frame.source(), source);
            assert_eq!(inner.ether_type(), EtherType::IPV6);
            assert!(inner.tags().eq(tags[..count].iter().copied()));
            assert_eq!(inner.payload().as_ptr(), base.wrapping_add(offset));
            assert_eq!(inner.payload()[0], 42);
        }
        assert_eq!(tags[1].control(), 0xffff);
        assert!(VlanTag::new(EtherType::ARP, 0).is_none());
    }

    #[test]
    fn header_encoding_errors_leave_storage_unchanged() {
        let address = MacAddress::new([0; 6]);
        let tags = [VlanTag::new(EtherType::VLAN, 1).unwrap()];
        let mut bytes = [0xa5; HEADER_LEN + 4];
        for len in 0..bytes.len() {
            assert_eq!(
                encode_header(&mut bytes[..len], address, address, &tags, EtherType::ARP),
                Err(HeaderEncodeError::BufferTooSmall)
            );
            assert_eq!(bytes, [0xa5; HEADER_LEN + 4]);
        }
        assert_eq!(
            encode_header(&mut bytes, address, address, &tags, EtherType::VLAN),
            Err(HeaderEncodeError::VlanPayloadType)
        );
        assert_eq!(bytes, [0xa5; HEADER_LEN + 4]);
        assert!(
            encode_header(&mut bytes, address, address, &tags, EtherType::ARP)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn mutable_view_preserves_disjoint_storage() {
        let mut bytes = [0u8; HEADER_LEN + 3];
        bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        let base = bytes.as_ptr();
        let mut frame = EthernetFrameMut::parse(&mut bytes).unwrap();
        frame.set_destination(MacAddress::new([2; 6]));
        frame.set_source(MacAddress::new([4; 6]));
        frame.set_ether_type(EtherType::IPV6);
        frame.payload_mut().copy_from_slice(&[1, 2, 3]);
        let view = frame.as_ref();
        assert_eq!(view.destination_bytes().as_ptr(), base);
        assert_eq!(view.source_bytes(), &[4; 6]);
        assert_eq!(view.destination_bytes(), &[2; 6]);
        assert_eq!(view.ether_type(), EtherType::IPV6);
        assert_eq!(view.payload().as_ptr(), base.wrapping_add(HEADER_LEN));
        assert_eq!(view.payload(), &[1, 2, 3]);
    }

    #[test]
    fn exhaustive_outer_type_classification() {
        let mut bytes = [0; HEADER_LEN];
        for value in 0..=u16::MAX {
            bytes[12..14].copy_from_slice(&value.to_be_bytes());
            match EthernetFrameRef::parse(&bytes) {
                Ok(frame) => {
                    assert!(value >= 1536);
                    assert_eq!(frame.ether_type().get(), value);
                }
                Err(error) => {
                    assert!(value < 1536);
                    assert_eq!(error, FrameError::NotEthernetIi);
                }
            }
        }
    }

    #[test]
    fn every_truncated_vlan_prefix_is_rejected() {
        let mut bytes = [0; HEADER_LEN + 12];
        bytes[12..14].copy_from_slice(&0x88a8u16.to_be_bytes());
        bytes[16..18].copy_from_slice(&0x8100u16.to_be_bytes());
        bytes[20..22].copy_from_slice(&0x88a8u16.to_be_bytes());
        bytes[24..26].copy_from_slice(&0x0800u16.to_be_bytes());
        for len in 0..bytes.len() {
            if len < HEADER_LEN {
                assert!(matches!(
                    EthernetFrameRef::parse(&bytes[..len]),
                    Err(FrameError::Truncated)
                ));
            } else {
                let frame = EthernetFrameRef::parse(&bytes[..len]).unwrap();
                assert!(matches!(frame.encapsulated(), Err(FrameError::Truncated)));
            }
        }
        let frame = EthernetFrameRef::parse(&bytes).unwrap();
        let inner = frame.encapsulated().unwrap();
        assert_eq!(inner.tags().len(), 3);
        assert_eq!(inner.ether_type(), EtherType::IPV4);
        assert!(inner.payload().is_empty());
    }

    #[test]
    fn arbitrary_frame_inputs_preserve_borrowed_ranges() {
        let mut state = 0x1234_5678u32;
        let mut bytes = [0u8; 256];
        for len in 0..=bytes.len() {
            for _ in 0..32 {
                for byte in &mut bytes[..len] {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    *byte = state as u8;
                }
                let input = &bytes[..len];
                if let Ok(frame) = EthernetFrameRef::parse(input) {
                    assert_eq!(frame.destination_bytes(), &input[..6]);
                    assert_eq!(frame.source_bytes(), &input[6..12]);
                    assert_eq!(frame.payload().as_ptr(), input[HEADER_LEN..].as_ptr());
                    if let Ok(inner) = frame.encapsulated() {
                        let count = inner.tags().len();
                        let offset = HEADER_LEN + count * 4;
                        assert_eq!(inner.payload(), &input[offset..]);
                        assert_eq!(inner.payload().as_ptr(), input[offset..].as_ptr());
                        assert!(!inner.ether_type().is_vlan());
                    }
                }
            }
        }
    }

    #[test]
    fn qinq_inner_type_matches_ethernet_ii_boundary() {
        let mut bytes = [0; HEADER_LEN + 8];
        bytes[12..14].copy_from_slice(&EtherType::SERVICE_VLAN.get().to_be_bytes());
        bytes[16..18].copy_from_slice(&EtherType::VLAN.get().to_be_bytes());
        for value in [0u16, 1499, 1500, 1501, 1535, 1536, 1537, u16::MAX] {
            bytes[20..22].copy_from_slice(&value.to_be_bytes());
            let frame = EthernetFrameRef::parse(&bytes).unwrap();
            if value < 1536 {
                assert!(matches!(
                    frame.encapsulated(),
                    Err(FrameError::NotEthernetIi)
                ));
                assert!(matches!(
                    frame.encapsulated_bounded(2),
                    Err(BoundedFrameError::Frame(FrameError::NotEthernetIi))
                ));
            } else {
                for view in [
                    frame.encapsulated().unwrap(),
                    frame.encapsulated_bounded(2).unwrap(),
                ] {
                    assert_eq!(view.ether_type().get(), value);
                    assert_eq!(view.tags().len(), 2);
                    assert!(core::ptr::eq(view.payload(), &bytes[22..]));
                }
            }
            assert!(matches!(
                frame.encapsulated_bounded(1),
                Err(BoundedFrameError::TagLimit)
            ));
        }
    }

    #[test]
    fn bounded_vlan_decoding_enforces_exact_budget() {
        let mut bytes = [0; 22];
        bytes[12..14].copy_from_slice(&0x88a8u16.to_be_bytes());
        bytes[16..18].copy_from_slice(&0x8100u16.to_be_bytes());
        bytes[20..22].copy_from_slice(&0x0800u16.to_be_bytes());
        let frame = EthernetFrameRef::parse(&bytes).unwrap();
        for limit in [0, 1] {
            assert!(matches!(
                frame.encapsulated_bounded(limit),
                Err(BoundedFrameError::TagLimit)
            ));
        }
        for limit in [2, 3, usize::MAX] {
            let inner = frame.encapsulated_bounded(limit).unwrap();
            assert_eq!(inner.tags().len(), 2);
            assert_eq!(inner.ether_type(), EtherType::IPV4);
        }
        let truncated = EthernetFrameRef::parse(&bytes[..21]).unwrap();
        assert!(matches!(
            truncated.encapsulated_bounded(2),
            Err(BoundedFrameError::Frame(FrameError::Truncated))
        ));
        bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        let frame = EthernetFrameRef::parse(&bytes).unwrap();
        assert_eq!(frame.encapsulated_bounded(0).unwrap().tags().len(), 0);
    }

    #[test]
    fn deep_vlan_stack_preserves_order_and_bounds() {
        const TAGS: usize = 4096;
        let mut bytes = vec![0; HEADER_LEN + TAGS * 4 + 1];
        for index in 0..TAGS {
            let start = 12 + index * 4;
            let kind = if index % 2 == 0 { 0x88a8u16 } else { 0x8100u16 };
            bytes[start..start + 2].copy_from_slice(&kind.to_be_bytes());
            bytes[start + 2..start + 4].copy_from_slice(&(index as u16).to_be_bytes());
        }
        let end = 12 + TAGS * 4;
        bytes[end..end + 2].copy_from_slice(&0x0800u16.to_be_bytes());
        bytes[end + 2] = 42;
        let frame = EthernetFrameRef::parse(&bytes).unwrap();
        let inner = frame.encapsulated().unwrap();
        assert_eq!(inner.tags().len(), TAGS);
        for (index, tag) in inner.tags().enumerate() {
            assert_eq!(tag.id(), index as u16);
            assert_eq!(
                tag.ether_type(),
                if index % 2 == 0 {
                    EtherType::SERVICE_VLAN
                } else {
                    EtherType::VLAN
                }
            );
        }
        assert_eq!(inner.payload(), &[42]);
        assert_eq!(inner.payload().as_ptr(), bytes[end + 2..].as_ptr());
    }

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
    fn stacked_tags_borrow_the_original_payload() {
        let mut bytes = [0; 25];
        bytes[12..14].copy_from_slice(&0x88a8u16.to_be_bytes());
        bytes[14..16].copy_from_slice(&0xb064u16.to_be_bytes());
        bytes[16..18].copy_from_slice(&0x8100u16.to_be_bytes());
        bytes[18..20].copy_from_slice(&200u16.to_be_bytes());
        bytes[20..22].copy_from_slice(&0x86ddu16.to_be_bytes());
        let frame = EthernetFrameRef::parse(&bytes).unwrap();
        let inner = frame.encapsulated().unwrap();
        assert_eq!(frame.ether_type(), EtherType::SERVICE_VLAN);
        assert_eq!(inner.ether_type(), EtherType::IPV6);
        assert_eq!(inner.payload().as_ptr(), bytes[22..].as_ptr());
        let skipped = inner.tags().nth(1).unwrap();
        assert_eq!(skipped.ether_type(), EtherType::VLAN);
        assert_eq!(skipped.id(), 200);
        let mut tags = inner.tags();
        assert_eq!(tags.len(), 2);
        let outer = tags.next().unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(outer.ether_type(), EtherType::SERVICE_VLAN);
        assert_eq!(outer.priority(), 5);
        assert!(outer.drop_eligible());
        assert_eq!(outer.id(), 100);
        let inner = tags.next().unwrap();
        assert_eq!(inner.ether_type(), EtherType::VLAN);
        assert_eq!(inner.id(), 200);
        assert_eq!(tags.len(), 0);
        assert!(tags.next().is_none());
        assert!(tags.next().is_none());
    }

    #[test]
    fn rejects_incomplete_and_length_coded_vlan_encapsulation() {
        let mut bytes = [0; 18];
        bytes[12..14].copy_from_slice(&0x8100u16.to_be_bytes());
        let frame = EthernetFrameRef::parse(&bytes[..17]).unwrap();
        assert!(matches!(frame.encapsulated(), Err(FrameError::Truncated)));
        let frame = EthernetFrameRef::parse(&bytes).unwrap();
        assert!(matches!(
            frame.encapsulated(),
            Err(FrameError::NotEthernetIi)
        ));
        bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        let frame = EthernetFrameRef::parse(&bytes).unwrap();
        let inner = frame.encapsulated().unwrap();
        assert_eq!(inner.tags().len(), 0);
        assert_eq!(inner.payload().as_ptr(), bytes[14..].as_ptr());
    }

    #[test]
    fn non_vector_owner_and_mac_ranges_preserve_original_storage() {
        let mut bytes = vec![0; 17].into_boxed_slice();
        bytes[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        let address = bytes.as_ptr();
        let mut frame = EthernetFrame::from_owner(bytes).unwrap();
        frame
            .view_mut()
            .unwrap()
            .set_source(MacAddress::new([2; 6]));
        let view = frame.view().unwrap();
        assert_eq!(view.destination_bytes().as_ptr(), address);
        assert_eq!(view.source_bytes(), &[2; 6]);
        assert_eq!(view.source_bytes().as_ptr(), address.wrapping_add(6));
        assert_eq!(view.payload().as_ptr(), address.wrapping_add(14));
        let owner = frame.into_owner();
        assert_eq!(owner.as_ptr(), address);

        let invalid = vec![0; 13].into_boxed_slice();
        let address = invalid.as_ptr();
        let Err((FrameError::Truncated, returned)) = EthernetFrame::from_owner(invalid) else {
            panic!("invalid frame must return its original owner");
        };
        assert_eq!(returned.as_ptr(), address);
    }

    #[test]
    fn ownership_and_mutation_preserve_allocation() {
        let mut bytes = vec![0; 17];
        bytes[12..14].copy_from_slice(&EtherType::IPV4.get().to_be_bytes());
        let ptr = bytes.as_ptr();
        let mut frame = EthernetFrame::from_owner(bytes).unwrap();
        frame
            .view_mut()
            .unwrap()
            .set_source(MacAddress::new([1; 6]));
        frame
            .view_mut()
            .unwrap()
            .payload_mut()
            .copy_from_slice(&[1, 2, 3]);
        assert_eq!(frame.view().unwrap().source(), MacAddress::new([1; 6]));
        assert_eq!(frame.view().unwrap().payload(), &[1, 2, 3]);
        let bytes = frame.into_owner();
        assert_eq!(bytes.as_ptr(), ptr);
    }
}
