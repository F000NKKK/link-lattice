use link_lattice_model::MacAddress;
use link_lattice_platform::validate_interface_mac;
use std::{
    io, mem,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

const SIOCGIFLLADDR: libc::c_ulong = 0xc020_699e;
const SIOCSIFLLADDR: libc::c_ulong = 0x8020_693c;

fn request(name: &str) -> io::Result<libc::ifreq> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() >= libc::IFNAMSIZ || bytes.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid interface name",
        ));
    }
    // SAFETY: ifreq is a C structure with a zero-initializable union.
    let mut req: libc::ifreq = unsafe { mem::zeroed() };
    for (dst, src) in req.ifr_name.iter_mut().zip(bytes) {
        *dst = *src as libc::c_char;
    }
    Ok(req)
}

fn control_socket() -> io::Result<OwnedFd> {
    // SAFETY: no pointer arguments; success returns a new descriptor.
    let raw = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor is fresh and uniquely owned.
    let socket = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: fcntl operates on the live descriptor.
    if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(socket)
}

/// Decodes a variable-length Darwin AF_LINK sockaddr without requiring
/// a full fixed-size sockaddr_dl or reading beyond its declared length.
/// The caller may pass a longer, padded buffer; padding is ignored.
pub fn mac_from_sockaddr_dl(bytes: &[u8]) -> Option<MacAddress> {
    const HEADER: usize = 8;
    let length = usize::from(*bytes.first()?);
    let bytes = bytes.get(..length)?;
    if bytes.len() < HEADER || i32::from(bytes[1]) != libc::AF_LINK || bytes[6] != 6 {
        return None;
    }
    let start = HEADER + usize::from(bytes[5]);
    let end = start + 6;
    let selector_end = end + usize::from(bytes[7]);
    if selector_end > bytes.len() {
        return None;
    }
    MacAddress::from_slice(bytes.get(start..end)?)
}

fn decode(address: libc::sockaddr) -> io::Result<MacAddress> {
    if address.sa_len != 6 || i32::from(address.sa_family) != libc::AF_LINK {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a six-byte link address",
        ));
    }
    let mut bytes = [0; 6];
    for (dst, src) in bytes.iter_mut().zip(address.sa_data) {
        *dst = src as u8;
    }
    Ok(MacAddress::new(bytes))
}

fn encode(mac: MacAddress) -> libc::sockaddr {
    let mut address = libc::sockaddr {
        sa_len: 6,
        sa_family: libc::AF_LINK as libc::sa_family_t,
        sa_data: [0; 14],
    };
    for (dst, src) in address.sa_data.iter_mut().zip(mac.octets()) {
        *dst = src as libc::c_char;
    }
    address
}

// Darwin libc does not expose these ioctl constants. Encode the native
// ifreq layout as in Net Lattice, rather than copying Linux request numbers.
const fn interface_ioctl(direction: libc::c_ulong, number: libc::c_ulong) -> libc::c_ulong {
    direction
        | ((std::mem::size_of::<libc::ifreq>() as libc::c_ulong & 0x1fff) << 16)
        | ((b'i' as libc::c_ulong) << 8)
        | number
}

const SIOCGIFMTU: libc::c_ulong = interface_ioctl(0xc000_0000, 51);
const SIOCSIFMTU: libc::c_ulong = interface_ioctl(0x8000_0000, 52);
const SIOCGIFFLAGS: libc::c_ulong = interface_ioctl(0xc000_0000, 17);
const SIOCSIFFLAGS: libc::c_ulong = interface_ioctl(0x8000_0000, 16);

fn read_flags(socket: &OwnedFd, req: &mut libc::ifreq) -> io::Result<libc::c_short> {
    // SAFETY: socket and writable ifreq are live for the ioctl.
    if unsafe { libc::ioctl(socket.as_raw_fd(), SIOCGIFFLAGS, &raw mut *req) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful SIOCGIFFLAGS initialized the flags member.
    Ok(unsafe { req.ifr_ifru.ifru_flags })
}

fn with_admin_state(flags: libc::c_short, up: bool) -> libc::c_short {
    let mask = libc::IFF_UP as libc::c_short;
    if up { flags | mask } else { flags & !mask }
}

/// Reads the administrative up/down state, not operational carrier state.
pub fn admin_up(name: &str) -> io::Result<bool> {
    let mut req = request(name)?;
    let socket = control_socket()?;
    Ok(read_flags(&socket, &mut req)? & libc::IFF_UP as libc::c_short != 0)
}

/// Requests administrative up/down while preserving other observed flags.
///
/// Concurrent changes to flags by other processes may race this operation.
pub fn set_admin_up(name: &str, up: bool) -> io::Result<()> {
    let mut req = request(name)?;
    let socket = control_socket()?;
    let flags = read_flags(&socket, &mut req)?;
    let desired = with_admin_state(flags, up);
    if flags == desired {
        return Ok(());
    }
    req.ifr_ifru.ifru_flags = desired;
    // SAFETY: socket and initialized ifreq are live for the ioctl.
    if unsafe { libc::ioctl(socket.as_raw_fd(), SIOCSIFFLAGS, &req) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Reads the configured interface MTU in bytes.
pub fn mtu(name: &str) -> io::Result<u32> {
    let mut req = request(name)?;
    let socket = control_socket()?;
    // SAFETY: the live descriptor and writable ifreq match SIOCGIFMTU.
    if unsafe { libc::ioctl(socket.as_raw_fd(), SIOCGIFMTU, &mut req) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful SIOCGIFMTU initialized the MTU union member.
    u32::try_from(unsafe { req.ifr_ifru.ifru_mtu }).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// Changes the interface MTU without changing administrative state.
pub fn set_mtu(name: &str, mtu: u32) -> io::Result<()> {
    let mut req = request(name)?;
    let mtu = native_mtu(mtu)?;
    req.ifr_ifru.ifru_mtu = mtu;
    let socket = control_socket()?;
    // SAFETY: the live descriptor and initialized ifreq match SIOCSIFMTU.
    if unsafe { libc::ioctl(socket.as_raw_fd(), SIOCSIFMTU, &req) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn native_mtu(mtu: u32) -> io::Result<libc::c_int> {
    if mtu == 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    libc::c_int::try_from(mtu).map_err(|_| io::ErrorKind::InvalidInput.into())
}

/// Reads the six-byte address of an existing named interface.
///
/// Uses XNU's private-header SIOCGIFLLADDR; unsupported kernels and other
/// OS errors are returned without fallback. Does not create an interface.
pub fn mac_address(name: &str) -> io::Result<MacAddress> {
    let mut req = request(name)?;
    let socket = control_socket()?;
    // SAFETY: the descriptor is live and req is a writable named ifreq.
    if unsafe { libc::ioctl(socket.as_raw_fd(), SIOCGIFLLADDR, &mut req) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a successful ioctl initialized the address member.
    decode(unsafe { req.ifr_ifru.ifru_addr })
}

/// Sets the six-byte address of an existing named Ethernet interface.
///
/// The OS decides whether the interface permits mutation; errors are
/// preserved. Does not change administrative state or any peer interface.
pub fn set_mac_address(name: &str, mac: MacAddress) -> io::Result<()> {
    let mut req = request(name)?;
    validate_interface_mac(mac)?;
    let socket = control_socket()?;
    req.ifr_ifru.ifru_addr = encode(mac);
    // SAFETY: the descriptor and named ifreq remain live during the ioctl.
    if unsafe { libc::ioctl(socket.as_raw_fd(), SIOCSIFLLADDR, &req) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn administrative_patch_preserves_unrelated_flags() {
        let mask = libc::IFF_UP as libc::c_short;
        for bits in 0..=u16::MAX {
            let flags = bits as libc::c_short;
            assert_eq!(with_admin_state(flags, true), flags | mask);
            assert_eq!(with_admin_state(flags, false), flags & !mask);
        }
    }

    #[test]
    fn mtu_validation_rejects_unrepresentable_values() {
        assert!(native_mtu(0).is_err());
        assert!(native_mtu(u32::MAX).is_err());
        assert_eq!(native_mtu(1500).unwrap(), 1500);
        assert_eq!(
            native_mtu(libc::c_int::MAX as u32).unwrap(),
            libc::c_int::MAX
        );
    }

    #[test]
    fn link_control_reads_loopback_without_claiming_carrier_support() {
        use crate::NativeCapabilities;
        use link_lattice_platform::{Capability, CapabilityProvider, LinkControl};

        let mut backend = NativeCapabilities;
        assert!(backend.supports(Capability::MTU_READ));
        assert!(LinkControl::mtu(&mut backend, "lo0").unwrap() > 0);
        assert!(LinkControl::admin_up(&mut backend, "lo0").unwrap());
        assert!(!backend.supports(Capability::CARRIER_READ));
        assert_eq!(
            LinkControl::carrier_up(&mut backend, "lo0")
                .unwrap_err()
                .kind(),
            io::ErrorKind::Unsupported,
        );
    }

    #[test]
    fn link_control_reads_mac_of_an_existing_ethernet_interface() {
        use crate::NativeCapabilities;
        use link_lattice_platform::LinkControl;
        use std::{ffi::CStr, ptr, slice};

        struct Interfaces(*mut libc::ifaddrs);
        impl Drop for Interfaces {
            fn drop(&mut self) {
                // SAFETY: this pointer was returned by a successful getifaddrs.
                unsafe { libc::freeifaddrs(self.0) };
            }
        }

        let mut addr = ptr::null_mut();
        // SAFETY: the result pointer is writable for getifaddrs.
        assert_eq!(unsafe { libc::getifaddrs(&mut addr) }, 0);
        assert!(!addr.is_null(), "getifaddrs returned no interfaces");
        let interfaces = Interfaces(addr);
        let mut current = interfaces.0;
        let mut found = None;
        while !current.is_null() {
            // SAFETY: each node and its name and address remain live until freeifaddrs.
            let entry = unsafe { &*current };
            current = entry.ifa_next;
            let address = entry.ifa_addr;
            if address.is_null() || entry.ifa_name.is_null() {
                continue;
            }
            // SAFETY: a nonnull sa points to the common Darwin sockaddr header.
            let (family, len) = unsafe { ((*address).sa_family, (*address).sa_len) };
            if i32::from(family) != libc::AF_LINK {
                continue;
            }
            // SAFETY: the AF_LINK sockaddr is allocated for its declared sa_len.
            let bytes = unsafe { slice::from_raw_parts(address.cast::<u8>(), usize::from(len)) };
            const IFT_ETHER: u8 = 0x06;
            // sockaddr_dl places sdl_type at byte 4.
            if bytes.get(4) != Some(&IFT_ETHER) {
                continue;
            }
            if let Some(mac) = mac_from_sockaddr_dl(bytes).filter(|mac| mac.is_interface_address())
            {
                // SAFETY: getifaddrs supplies a NUL-terminated interface name.
                let name = unsafe { CStr::from_ptr(entry.ifa_name) }.to_str().unwrap();
                found = Some((name, mac));
                break;
            }
        }

        let (name, expected) =
            found.expect("Ethernet interface with a unicast MAC from getifaddrs");
        assert_eq!(
            LinkControl::mac_address(&mut NativeCapabilities, name).unwrap(),
            expected
        );
    }

    #[test]
    fn variable_length_link_addresses_respect_declared_bounds() {
        let mut bytes = vec![0; 24];
        bytes[0] = 20;
        bytes[1] = libc::AF_LINK as u8;
        bytes[5] = 6;
        bytes[6] = 6;
        bytes[8..14].copy_from_slice(b"feth42");
        bytes[14..20].copy_from_slice(&[2, 0x80, 0xff, 0, 0, 1]);
        assert_eq!(
            mac_from_sockaddr_dl(&bytes),
            Some(MacAddress::new([2, 0x80, 0xff, 0, 0, 1]))
        );
        assert_eq!(mac_from_sockaddr_dl(&bytes[..19]), None);
        bytes[0] = 19;
        assert_eq!(mac_from_sockaddr_dl(&bytes), None);
        bytes[0] = 20;
        bytes[7] = 1;
        assert_eq!(mac_from_sockaddr_dl(&bytes), None);
        bytes[7] = 0;
        bytes[6] = 0;
        assert_eq!(mac_from_sockaddr_dl(&bytes), None);
        assert_eq!(mac_from_sockaddr_dl(&[]), None);
    }

    #[test]
    fn sockaddr_decoder_checks_every_declared_length() {
        let mut bytes = [0u8; 256];
        bytes[1] = libc::AF_LINK as u8;
        bytes[6] = 6;
        for name_len in 0..=u8::MAX {
            bytes[5] = name_len;
            for declared in 0..=u8::MAX {
                bytes[0] = declared;
                let required = 14 + usize::from(name_len);
                assert_eq!(
                    mac_from_sockaddr_dl(&bytes).is_some(),
                    usize::from(declared) >= required
                );
            }
        }
    }

    #[test]
    fn control_descriptor_is_close_on_exec() {
        let socket = control_socket().unwrap();
        // SAFETY: socket owns a live descriptor and F_GETFD takes no pointer.
        let flags = unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_GETFD) };
        assert!(flags >= 0);
        assert_ne!(flags & libc::FD_CLOEXEC, 0);
    }

    #[test]
    fn address_encoding_preserves_all_octets() {
        let mac = MacAddress::new([2, 0x80, 0xff, 0, 0x42, 0x99]);
        assert_eq!(decode(encode(mac)).unwrap(), mac);
    }

    #[test]
    fn rejects_wrong_length_or_family() {
        let mac = MacAddress::new([2, 0, 0, 0, 0, 1]);
        let mut address = encode(mac);
        address.sa_len = 5;
        assert!(decode(address).is_err());
        let mut address = encode(mac);
        address.sa_family = libc::AF_INET as libc::sa_family_t;
        assert!(decode(address).is_err());
    }

    #[test]
    fn validates_names_before_opening_a_socket() {
        for name in ["", "feth\0x", "1234567890123456"] {
            assert_eq!(
                mac_address(name).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
            assert_eq!(
                set_mac_address(name, MacAddress::new([2; 6]))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::InvalidInput
            );
        }
    }

    #[test]
    #[ignore = "requires explicitly provisioned disposable feth endpoints and privileges"]
    fn real_mac_round_trip() {
        let name = std::env::var("LATTICE_TEST_MAC_INTERFACE")
            .expect("disposable interface name required");
        let peer = std::env::var("LATTICE_TEST_MAC_PEER")
            .expect("disposable peer interface name required");
        assert_ne!(name, peer);
        let before = mac_address(&name).unwrap();
        let peer_before = mac_address(&peer).unwrap();
        let mut octets = [2, 0x4c, 0x41, 0x54, 0, 1];
        if before.octets() == octets || peer_before.octets() == octets {
            octets[5] = 2;
        }
        let target = MacAddress::new(octets);
        set_mac_address(&name, target).unwrap();
        assert_eq!(mac_address(&name).unwrap(), target);
        assert_eq!(mac_address(&peer).unwrap(), peer_before);
        set_mac_address(&name, before).unwrap();
        assert_eq!(mac_address(&name).unwrap(), before);
    }

    #[test]
    fn ioctl_layout_matches_darwin_ifreq() {
        let size = (mem::size_of::<libc::ifreq>() as libc::c_ulong) << 16;
        let group = (b'i' as libc::c_ulong) << 8;
        assert_eq!(SIOCGIFLLADDR, 0xc000_0000 | size | group | 158);
        assert_eq!(SIOCSIFLLADDR, 0x8000_0000 | size | group | 60);
    }
}
