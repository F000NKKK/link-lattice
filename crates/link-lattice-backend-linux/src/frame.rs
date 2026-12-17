//! Nonblocking Linux AF_PACKET Ethernet frame I/O.
//!
//! The socket is bound to one interface and receives all EtherTypes delivered
//! to that interface by the normal packet path. Promiscuous mode is not enabled.
//! Opening a raw packet socket requires CAP_NET_RAW (or equivalent authority).

use std::{
    ffi::CString,
    io, mem,
    os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
};

const ETH_P_ALL: u16 = 0x0003;
const ETHERNET_HEADER_LEN: usize = 14;

/// Linux packet classification returned by the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketType {
    /// Packet addressed to this host.
    Host,
    /// Link-layer broadcast packet.
    Broadcast,
    /// Link-layer multicast packet.
    Multicast,
    /// Packet addressed to another host, visible to a promiscuous socket.
    OtherHost,
    /// Packet transmitted by this host.
    Outgoing,
    /// Packet looped back by the packet socket path.
    Loopback,
    /// Packet injected by a user packet socket.
    User,
    /// Packet injected by a kernel packet socket.
    Kernel,
    /// An unknown kernel packet classification.
    Other(u8),
}

impl PacketType {
    fn from_raw(value: u8) -> Self {
        match value {
            0 => Self::Host,
            1 => Self::Broadcast,
            2 => Self::Multicast,
            3 => Self::OtherHost,
            4 => Self::Outgoing,
            5 => Self::Loopback,
            6 => Self::User,
            7 => Self::Kernel,
            value => Self::Other(value),
        }
    }
}

/// Metadata supplied by Linux for one received packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameMetadata {
    /// Interface index on which the packet was observed.
    pub interface_index: u32,
    /// EtherType in host byte order.
    pub protocol: u16,
    /// Kernel packet classification.
    pub packet_type: PacketType,
    /// Linux hardware type (for example, ARPHRD_ETHER).
    pub hardware_type: u16,
    /// Number of valid bytes in hardware_address.
    pub hardware_address_len: u8,
    /// Source hardware address supplied by the packet socket.
    pub hardware_address: [u8; 8],
}

/// Result of a nonblocking receive into caller-owned storage.
///
/// len is the complete packet length reported by the kernel. When truncated
/// is true, only the prefix fitting in the supplied buffer was copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivedFrame {
    /// Complete packet length, which may exceed the receive buffer length.
    pub len: usize,
    /// Whether the supplied buffer was too small for the complete packet.
    pub truncated: bool,
    /// Link-layer metadata supplied by Linux.
    pub metadata: FrameMetadata,
}

/// A nonblocking raw Ethernet socket bound to one Linux interface.
///
/// All frame bytes are supplied and received through caller-owned buffers.
/// The descriptor is exposed through AsFd so an external executor can register
/// readiness without transferring ownership. The socket does not allocate per
/// packet, wait for readiness, change link state, enable promiscuous mode, or
/// select an asynchronous runtime.
#[derive(Debug)]
pub struct FrameSocket {
    fd: OwnedFd,
    interface_index: u32,
    receive_protocol: u16,
}

impl AsFd for FrameSocket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl FrameSocket {
    /// Opens a raw packet socket by interface name.
    ///
    /// The interface name must be nonempty and shorter than IFNAMSIZ.
    /// Opening a raw packet socket requires CAP_NET_RAW.
    pub fn open(interface: &str) -> io::Result<Self> {
        Self::open_protocol(interface, ETH_P_ALL)
    }

    /// Opens a nonblocking packet socket filtered to one EtherType.
    ///
    /// protocol is expressed in host byte order. The filter is applied by the
    /// kernel before packets reach the receive queue. Opening a raw socket
    /// requires CAP_NET_RAW.
    pub fn open_protocol(interface: &str, protocol: u16) -> io::Result<Self> {
        Self::open_index_with_protocol(resolve_interface_index(interface)?, protocol)
    }

    /// Opens a raw packet socket by a nonzero interface index.
    ///
    /// The socket receives all EtherTypes delivered to the selected interface.
    /// Opening it requires CAP_NET_RAW.
    pub fn open_index(interface_index: u32) -> io::Result<Self> {
        Self::open_index_with_protocol(interface_index, ETH_P_ALL)
    }

    /// Opens a nonblocking packet socket by interface index and EtherType.
    ///
    /// protocol is expressed in host byte order. Zero is rejected because it
    /// would create a socket that receives no protocol traffic.
    pub fn open_index_with_protocol(
        interface_index: u32,
        protocol: u16,
    ) -> io::Result<Self> {
        if protocol == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "zero packet protocol",
            ));
        }
        if interface_index == 0 || libc::c_int::try_from(interface_index).is_err() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid interface index",
            ));
        }
        // AF_PACKET expects the protocol in network byte order.
        // SAFETY: socket has no pointer arguments; ownership is taken below.
        let raw_fd = unsafe {
            libc::socket(
                libc::AF_PACKET,
                libc::SOCK_RAW | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
                protocol.to_be() as libc::c_int,
            )
        };
        if raw_fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: raw_fd is a newly created, uniquely owned descriptor.
        let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };

        // SAFETY: zero is a valid initial representation for sockaddr_ll;
        // every field used by bind is initialized before the syscall.
        let mut address: libc::sockaddr_ll = unsafe { mem::zeroed() };
        address.sll_family = libc::AF_PACKET as libc::c_ushort;
        address.sll_protocol = protocol.to_be();
        address.sll_ifindex = interface_index as libc::c_int;
        // SAFETY: address is a fully initialized sockaddr_ll of the given size.
        let result = unsafe {
            libc::bind(
                fd.as_raw_fd(),
                (&address as *const libc::sockaddr_ll).cast(),
                mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
            )
        };
        if result < 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(Self {
            fd,
            interface_index,
            receive_protocol: protocol,
        })
    }

    /// Returns the interface index to which this socket is bound.
    pub const fn interface_index(&self) -> u32 {
        self.interface_index
    }

    /// Returns the receive EtherType filter in host byte order.
    ///
    /// ETH_P_ALL (3) means that all EtherTypes are accepted.
    pub const fn receive_protocol(&self) -> u16 {
        self.receive_protocol
    }

    /// Sends one complete Ethernet frame without waiting for socket readiness.
    ///
    /// Frames shorter than the 14-byte Ethernet II header are rejected.
    /// WouldBlock is returned when the kernel transmit queue cannot accept
    /// the frame immediately. The caller retains ownership of frame storage.
    pub fn try_send(&self, frame: &[u8]) -> io::Result<usize> {
        let protocol = ethernet_protocol(frame)?;
        // SAFETY: zero is a valid initial representation for sockaddr_ll;
        // all fields consumed by sendto are initialized below.
        let mut address: libc::sockaddr_ll = unsafe { mem::zeroed() };
        address.sll_family = libc::AF_PACKET as libc::c_ushort;
        address.sll_protocol = protocol.to_be();
        address.sll_ifindex = self.interface_index as libc::c_int;
        address.sll_halen = 6;
        address.sll_addr[..6].copy_from_slice(&frame[..6]);

        // SAFETY: frame is readable for frame.len() bytes, address is a valid
        // sockaddr_ll, and the descriptor remains owned by self.
        let sent = unsafe {
            libc::sendto(
                self.fd.as_raw_fd(),
                frame.as_ptr().cast(),
                frame.len(),
                libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
                (&address as *const libc::sockaddr_ll).cast(),
                mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
            )
        };
        if sent < 0 {
            return Err(io::Error::last_os_error());
        }
        let sent = sent as usize;
        if sent != frame.len() {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "packet socket accepted only part of an Ethernet frame",
            ));
        }
        Ok(sent)
    }

    /// Receives one packet without waiting for socket readiness.
    ///
    /// MSG_TRUNC makes len report the complete packet length even when the
    /// caller's buffer is too small. The copied prefix remains in buffer and
    /// the returned truncated flag prevents accidental parsing of that prefix.
    /// WouldBlock means no packet is currently queued.
    pub fn try_receive(&self, buffer: &mut [u8]) -> io::Result<ReceivedFrame> {
        if buffer.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "receive buffer must not be empty",
            ));
        }
        // SAFETY: zero is a valid initial representation for sockaddr_ll;
        // recvfrom initializes the address and address_len.
        let mut address: libc::sockaddr_ll = unsafe { mem::zeroed() };
        let mut address_len = mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t;
        // SAFETY: buffer is writable for buffer.len() bytes, address and
        // address_len are writable, and the descriptor remains owned by self.
        let received = unsafe {
            libc::recvfrom(
                self.fd.as_raw_fd(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                libc::MSG_DONTWAIT | libc::MSG_TRUNC,
                (&mut address as *mut libc::sockaddr_ll).cast(),
                &mut address_len,
            )
        };
        if received < 0 {
            return Err(io::Error::last_os_error());
        }
        if address_len < mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t
            || address.sll_family != libc::AF_PACKET as libc::c_ushort
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "kernel returned invalid packet address metadata",
            ));
        }
        let interface_index = u32::try_from(address.sll_ifindex).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "kernel returned invalid packet interface index",
            )
        })?;
        let len = received as usize;
        Ok(ReceivedFrame {
            len,
            truncated: len > buffer.len(),
            metadata: FrameMetadata {
                interface_index,
                protocol: u16::from_be(address.sll_protocol),
                packet_type: PacketType::from_raw(address.sll_pkttype),
                hardware_type: address.sll_hatype,
                hardware_address_len: address.sll_halen,
                hardware_address: address.sll_addr,
            },
        })
    }
}

fn resolve_interface_index(interface: &str) -> io::Result<u32> {
    if interface.is_empty()
        || interface.len() >= libc::IFNAMSIZ
        || interface.as_bytes().contains(&0)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid interface name",
        ));
    }
    let name = CString::new(interface)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid interface name"))?;
    // SAFETY: name is NUL-terminated and remains alive for this call.
    let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
    if index == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(index)
}

fn ethernet_protocol(frame: &[u8]) -> io::Result<u16> {
    if frame.len() < ETHERNET_HEADER_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Ethernet frame is shorter than its 14-byte header",
        ));
    }
    Ok(u16::from_be_bytes([frame[12], frame[13]]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn socket_exposes_borrowed_descriptor_for_readiness_registration() {
        fn assert_as_fd<T: AsFd>() {}
        assert_as_fd::<FrameSocket>();
    }

    #[test]
    fn packet_type_decoding_preserves_unknown_values() {
        assert_eq!(PacketType::from_raw(0), PacketType::Host);
        assert_eq!(PacketType::from_raw(1), PacketType::Broadcast);
        assert_eq!(PacketType::from_raw(2), PacketType::Multicast);
        assert_eq!(PacketType::from_raw(3), PacketType::OtherHost);
        assert_eq!(PacketType::from_raw(4), PacketType::Outgoing);
        assert_eq!(PacketType::from_raw(5), PacketType::Loopback);
        assert_eq!(PacketType::from_raw(6), PacketType::User);
        assert_eq!(PacketType::from_raw(7), PacketType::Kernel);
        assert_eq!(PacketType::from_raw(255), PacketType::Other(255));
    }

    #[test]
    fn validates_frame_header_before_sending() {
        assert_eq!(
            ethernet_protocol(&[0; 13]).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        let mut frame = [0u8; ETHERNET_HEADER_LEN];
        frame[12..14].copy_from_slice(&0x88b5u16.to_be_bytes());
        assert_eq!(ethernet_protocol(&frame).unwrap(), 0x88b5);
    }

    #[test]
    fn rejects_invalid_open_arguments_without_privileges() {
        assert_eq!(
            FrameSocket::open("").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            FrameSocket::open_index(0).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            FrameSocket::open_index_with_protocol(1, 0)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    #[ignore = "requires CAP_NET_RAW and a disposable interface from LATTICE_TEST_FRAME_INTERFACE"]
    fn real_packet_round_trip() {
        let interface = std::env::var("LATTICE_TEST_FRAME_INTERFACE")
            .expect("CI supplies a disposable Ethernet receive interface");
        let send_interface = std::env::var("LATTICE_TEST_FRAME_SEND_INTERFACE")
            .expect("CI supplies a disposable Ethernet send interface");
        let receiver = FrameSocket::open_protocol(&interface, 0x88b5).unwrap();
        let sender = FrameSocket::open(&send_interface).unwrap();
        assert_eq!(receiver.receive_protocol(), 0x88b5);
        let mut frame = [0u8; 60];
        frame[..6].fill(0xff);
        frame[6..12].copy_from_slice(&[0x02, 0, 0, 0, 0, 1]);
        frame[12..14].copy_from_slice(&0x88b5u16.to_be_bytes());
        frame[14..].fill(0x5a);

        let mut filtered = frame;
        filtered[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        assert_eq!(sender.try_send(&filtered).unwrap(), filtered.len());
        assert_eq!(sender.try_send(&frame).unwrap(), frame.len());

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut received = [0u8; 2048];
        while Instant::now() < deadline {
            match receiver.try_receive(&mut received) {
                Ok(packet) => {
                    assert_eq!(
                        packet.metadata.protocol, 0x88b5,
                        "kernel delivered a frame outside the selected EtherType filter"
                    );
                    if !packet.truncated
                        && packet.len == frame.len()
                        && packet.metadata.interface_index == receiver.interface_index()
                        && packet.metadata.packet_type == PacketType::Broadcast
                        && received[..frame.len()] == frame
                    {
                        return;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("packet receive failed: {error}"),
            }
        }
        panic!("transmitted frame was not observed on its bound interface");
    }
}
