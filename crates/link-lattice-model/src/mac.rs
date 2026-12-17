use std::fmt;

/// A MAC (Ethernet hardware) address.
///
/// Stored as six octets in transmission order. No OS dependency — this is
/// pure data, shared by frame codecs and native interface backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MacAddress([u8; 6]);

impl MacAddress {
    /// Creates a MAC address from six octets in transmission order.
    #[inline]
    pub const fn new(octets: [u8; 6]) -> Self {
        Self(octets)
    }

    /// Decodes exactly six octets; other link-address lengths are not MACs.
    /// No allocation and no mutation-policy validation are performed.
    #[inline]
    pub fn from_slice(octets: &[u8]) -> Option<Self> {
        octets.try_into().ok().map(Self::new)
    }

    /// Whether this value can be used as a nonzero unicast interface address.
    /// Drivers may impose additional restrictions.
    #[inline]
    pub const fn is_interface_address(&self) -> bool {
        self.0[0] & 1 == 0
            && (self.0[0] != 0
                || self.0[1] != 0
                || self.0[2] != 0
                || self.0[3] != 0
                || self.0[4] != 0
                || self.0[5] != 0)
    }

    /// Returns the six octets in transmission order.
    #[inline]
    pub const fn octets(&self) -> [u8; 6] {
        self.0
    }
}

impl From<[u8; 6]> for MacAddress {
    #[inline]
    fn from(octets: [u8; 6]) -> Self {
        Self::new(octets)
    }
}

impl From<MacAddress> for [u8; 6] {
    #[inline]
    fn from(mac: MacAddress) -> Self {
        mac.octets()
    }
}

impl fmt::Display for MacAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{g:02x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_in_colon_hex() {
        let mac = MacAddress::new([0x02, 0x42, 0xab, 0xcd, 0xef, 0x01]);
        assert_eq!(mac.to_string(), "02:42:ab:cd:ef:01");
    }

    #[test]
    fn exact_slice_decoding_accepts_observed_addresses() {
        for len in [0, 1, 5, 7, 8, 20] {
            assert_eq!(MacAddress::from_slice(&[0; 20][..len]), None);
        }
        assert_eq!(
            MacAddress::from_slice(&[0; 6]),
            Some(MacAddress::new([0; 6]))
        );
        assert_eq!(
            MacAddress::from_slice(&[0xff; 6]),
            Some(MacAddress::new([0xff; 6]))
        );
    }

    #[test]
    fn interface_addresses_are_nonzero_unicast() {
        assert!(MacAddress::new([2, 0, 0, 0, 0, 0]).is_interface_address());
        assert!(MacAddress::new([0, 0, 0, 0, 0, 1]).is_interface_address());
        assert!(!MacAddress::new([0; 6]).is_interface_address());
        assert!(!MacAddress::new([0xff; 6]).is_interface_address());
        assert!(!MacAddress::new([1, 0, 0, 0, 0, 1]).is_interface_address());
    }

    #[test]
    fn interface_policy_covers_every_first_octet() {
        for first in 0..=u8::MAX {
            let address = MacAddress::new([first, 0, 0, 0, 0, 1]);
            assert_eq!(address.is_interface_address(), first % 2 == 0);
        }
    }

    #[test]
    fn every_octet_contributes_to_nonzero_address() {
        for index in 0..6 {
            for value in 1..=u8::MAX {
                let mut octets = [0; 6];
                octets[index] = value;
                let address = MacAddress::new(octets);
                assert_eq!(
                    address.is_interface_address(),
                    index != 0 || value % 2 == 0
                );
                assert_eq!(MacAddress::from_slice(&octets), Some(address));
                assert_eq!(address.octets(), octets);
            }
        }
    }

    #[test]
    fn octets_round_trip() {
        let octets = [0xff; 6];
        let mac = MacAddress::new(octets);
        assert_eq!(mac.octets(), octets);
        assert_eq!(<[u8; 6]>::from(MacAddress::from(octets)), octets);
    }
}
