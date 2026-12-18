//! Synchronous rtnetlink control plane: link lookups and link changes.
//!
//! One blocking `NETLINK_ROUTE` socket, owned by the device and used only for
//! control calls, never on the packet path. No
//! async runtime is involved, so every call here is legal from any thread,
//! inside or outside a runtime.
//!
//! Protocol rules:
//!
//! - every request carries `NLM_F_REQUEST | NLM_F_ACK` and a fresh sequence
//!   number, and a call completes only on the kernel's `NLMSG_ERROR` answer
//!   with that sequence number (an ACK, or a NACK decoded to its errno);
//! - messages with another sequence number (left over from an interrupted
//!   earlier call) are skipped, and datagrams not sent by the kernel are
//!   dropped;
//! - each change is its own `RTM_NEWLINK` message, so a failure names
//!   exactly one attribute (Linux may apply one attribute of a merged
//!   message and reject the next);
//! - the administrative state is changed through `ifi_change = IFF_UP`, an
//!   atomic set rather than a read-modify-write of the flags.
//!
//! The socket lives in the network namespace it was opened in. Once the
//! device moves to another namespace or is deleted, the kernel answers
//! `ENODEV`, preserved as a raw OS error.

use std::{
    io,
    os::fd::AsRawFd,
    time::{Duration, Instant},
};

use link_lattice_model::MacAddress;
use link_lattice_platform::validate_interface_mac;
use netlink_packet_core::{
    NLM_F_ACK, NLM_F_REQUEST, NetlinkBuffer, NetlinkHeader, NetlinkMessage, NetlinkPayload,
};
use netlink_packet_route::RouteNetlinkMessage;
use netlink_packet_route::link::{LinkAttribute, LinkFlags, LinkLayerType, LinkMessage};
use netlink_sys::protocols::NETLINK_ROUTE;
use netlink_sys::{Socket, SocketAddr};

use std::io::Result;

/// Which link a lookup names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkQuery<'a> {
    /// By interface name (`IFLA_IFNAME`). The caller has already checked the
    /// name against the kernel's rules.
    Name(&'a str),
    /// By interface index.
    Index(u32),
}

/// One attribute change, sent as its own `RTM_NEWLINK` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkChange {
    /// Set `IFLA_MTU`.
    Mtu(u32),
    /// Set the hardware address (`IFLA_ADDRESS`).
    Mac(MacAddress),
    /// Set (`true`) or clear (`false`) `IFF_UP`, touching no other flag.
    AdminUp(bool),
}

/// The state of one link, decoded from an `RTM_NEWLINK` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The interface index.
    pub index: u32,
    /// The interface name (`IFLA_IFNAME`).
    pub name: String,
    /// `IFLA_MTU`.
    pub mtu: u32,
    /// The raw `ifi_flags` (`IFF_*` bits), including the administrative `IFF_UP` flag.
    pub flags: u32,
    /// Kernel-reported carrier state (`IFLA_CARRIER`), independent of `IFF_UP`.
    /// `None` means the kernel or driver did not report carrier state.
    pub carrier_up: Option<bool>,
    /// The hardware address, or `None` when the link has none (a TUN
    /// interface's address length is zero, so the kernel sends no
    /// `IFLA_ADDRESS`).
    pub mac: Option<MacAddress>,
}

/// A blocking rtnetlink socket connected to the kernel.
#[derive(Debug)]
pub struct RouteSocket {
    socket: Socket,
    sequence: u32,
    datagram: Vec<u8>,
    timeout: Duration,
}

impl RouteSocket {
    /// Opens a socket in the caller's current network namespace.
    ///
    /// Extended ACKs and capped ACKs are requested best effort: they only
    /// change the diagnostic payload of `NLMSG_ERROR`, never its errno, so a
    /// kernel that refuses either option is still usable.
    pub fn open() -> Result<Self> {
        Self::open_with_timeout(Duration::from_secs(5))
    }

    /// Opens a control socket with a finite transaction timeout.
    ///
    /// A timeout does not imply that a requested mutation was not applied.
    /// The caller must observe the effective state before retrying a mutation.
    pub fn open_with_timeout(timeout: Duration) -> Result<Self> {
        let native_timeout = socket_timeout(timeout)?;
        let socket = syscall(|| Socket::new(NETLINK_ROUTE))?;
        for option in [libc::SO_RCVTIMEO, libc::SO_SNDTIMEO] {
            // SAFETY: socket is live and timeout is an initialized timeval.
            let result = unsafe {
                libc::setsockopt(
                    socket.as_raw_fd(),
                    libc::SOL_SOCKET,
                    option,
                    (&native_timeout as *const libc::timeval).cast(),
                    std::mem::size_of::<libc::timeval>() as libc::socklen_t,
                )
            };
            if result < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        // Connecting to the kernel's address (port 0) autobinds the socket
        // and makes the kernel refuse unicasts to it from any other port.
        syscall(|| socket.connect(&SocketAddr::new(0, 0)))?;
        let _ = socket.set_ext_ack(true);
        let _ = socket.set_cap_ack(true);
        Ok(Self {
            socket,
            sequence: 0,
            datagram: Vec::new(),
            timeout,
        })
    }

    /// Looks one link up (`RTM_GETLINK`). A missing link is
    /// reported by the kernel.
    pub fn get_link(&mut self, query: LinkQuery<'_>) -> Result<Link> {
        match query {
            LinkQuery::Index(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "zero interface index",
                ));
            }
            LinkQuery::Name(name)
                if name.is_empty()
                    || name.len() >= libc::IFNAMSIZ
                    || name.as_bytes().contains(&0) =>
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid interface name",
                ));
            }
            _ => {}
        }
        let sequence = self.next_sequence();
        let reply = self.exchange(&encode_query(query, sequence), sequence)?;
        finish_lookup(query, reply)
    }

    /// Applies one change to the link with `index` (`RTM_NEWLINK`).
    ///
    /// Success means the kernel acknowledged the request, without a readback.
    pub fn set_link(&mut self, index: u32, change: LinkChange) -> Result<()> {
        validate_change(index, change)?;
        self.send_change(index, change)
    }

    fn send_change(&mut self, index: u32, change: LinkChange) -> Result<()> {
        let sequence = self.next_sequence();
        self.exchange(&encode_change(index, change, sequence), sequence)
            .map(drop)
    }

    fn set_verified(&mut self, index: u32, change: LinkChange) -> Result<()> {
        validate_change(index, change)?;
        let query = LinkQuery::Index(index);
        let before = self.get_link(query)?;
        if matches!(change, LinkChange::Mac(_)) {
            observed_mac(&before)?;
        }
        self.send_change(index, change)?;
        verify_effective_change(change, &self.get_link(query)?)
    }

    /// Observes an existing interface's six-byte address in this socket's namespace.
    pub fn mac_address(&mut self, index: u32) -> Result<MacAddress> {
        observed_mac(&self.get_link(LinkQuery::Index(index))?)
    }

    /// Observes the effective MTU of an existing interface.
    pub fn mtu(&mut self, index: u32) -> Result<u32> {
        Ok(self.get_link(LinkQuery::Index(index))?.mtu)
    }

    /// Observes the administrative UP flag, independently of carrier state.
    pub fn admin_up(&mut self, index: u32) -> Result<bool> {
        Ok(self.get_link(LinkQuery::Index(index))?.flags & libc::IFF_UP as u32 != 0)
    }

    /// Observes carrier state independently of the administrative UP flag.
    /// Returns `None` when the kernel or driver does not report `IFLA_CARRIER`.
    pub fn carrier_up(&mut self, index: u32) -> Result<Option<bool>> {
        Ok(self.get_link(LinkQuery::Index(index))?.carrier_up)
    }

    /// Requests an administrative state change and verifies the effective flag.
    ///
    /// Only IFF_UP is changed; the rtnetlink change mask preserves unrelated
    /// flags. A timeout does not establish whether the kernel applied the
    /// request; observe the state before retrying.
    pub fn set_admin_up(&mut self, index: u32, up: bool) -> Result<()> {
        self.set_verified(index, LinkChange::AdminUp(up))
    }

    /// Requests an MTU change and verifies the effective value by index.
    ///
    /// The interface's administrative state is not changed implicitly.
    pub fn set_mtu(&mut self, index: u32, mtu: u32) -> Result<()> {
        self.set_verified(index, LinkChange::Mtu(mtu))
    }

    /// Requests a MAC change and verifies the effective address by index.
    /// No implicit administrative-state changes are performed.
    pub fn set_mac_address(&mut self, index: u32, mac: MacAddress) -> Result<()> {
        self.set_verified(index, LinkChange::Mac(mac))
    }

    fn next_sequence(&mut self) -> u32 {
        // Zero is skipped so a reply can never match an unset field.
        self.sequence = self.sequence.wrapping_add(1).max(1);
        self.sequence
    }

    /// Sends `request` and reads datagrams until the kernel acknowledges
    /// `sequence`. Returns the link reply, if one arrived before the ACK.
    fn exchange(&mut self, request: &[u8], sequence: u32) -> Result<Option<Link>> {
        let started = Instant::now();
        let sent = timed_socket_call(
            &self.socket,
            self.timeout,
            started,
            libc::SO_SNDTIMEO,
            || self.socket.send(request, 0),
        )?;
        if sent != request.len() {
            return Err(malformed());
        }
        let mut reply = Reply::default();
        loop {
            self.receive(started)?;
            if decode_datagram(&self.datagram, sequence, &mut reply)? {
                return Ok(reply.link);
            }
        }
    }

    /// Reads the next datagram sent by the kernel into `self.datagram`,
    /// whole: its size is peeked first, so a large reply is never cut.
    fn receive(&mut self, started: Instant) -> Result<()> {
        loop {
            self.datagram.clear();
            let (size, from) = timed_socket_call(
                &self.socket,
                self.timeout,
                started,
                libc::SO_RCVTIMEO,
                || {
                    self.socket
                        .recv_from(&mut self.datagram, libc::MSG_PEEK | libc::MSG_TRUNC)
                },
            )?;
            self.datagram.clear();
            if from.port_number() != 0 || size == 0 || size > MAX_DATAGRAM {
                // Consume rejected datagrams without allocating their reported size.
                timed_socket_call(
                    &self.socket,
                    self.timeout,
                    started,
                    libc::SO_RCVTIMEO,
                    || self.socket.recv_from(&mut self.datagram, libc::MSG_TRUNC),
                )?;
                if from.port_number() == 0 {
                    return Err(malformed());
                }
                continue;
            }
            reserve_datagram(&mut self.datagram, size)?;
            let (read, from) = timed_socket_call(
                &self.socket,
                self.timeout,
                started,
                libc::SO_RCVTIMEO,
                || self.socket.recv_from(&mut self.datagram, libc::MSG_TRUNC),
            )?;
            if read != size || read > self.datagram.len() {
                return Err(malformed());
            }
            if from.port_number() == 0 {
                return Ok(());
            }
        }
    }
}

fn timed_socket_call<T>(
    socket: &Socket,
    timeout: Duration,
    started: Instant,
    option: libc::c_int,
    mut call: impl FnMut() -> Result<T>,
) -> Result<T> {
    loop {
        let remaining = timeout
            .checked_sub(started.elapsed())
            .filter(|value| !value.is_zero())
            .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))?;
        let native = socket_timeout(remaining)?;
        // SAFETY: socket is live and native is an initialized timeval.
        if unsafe {
            libc::setsockopt(
                socket.as_raw_fd(),
                libc::SOL_SOCKET,
                option,
                (&native as *const libc::timeval).cast(),
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            )
        } < 0
        {
            return Err(io::Error::last_os_error());
        }
        match call() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            result => return result,
        }
    }
}

fn socket_timeout(timeout: Duration) -> Result<libc::timeval> {
    if timeout.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "zero socket timeout",
        ));
    }
    let micros = timeout.as_micros().max(1);
    let seconds = libc::time_t::try_from(micros / 1_000_000)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "socket timeout overflow"))?;
    Ok(libc::timeval {
        tv_sec: seconds,
        tv_usec: (micros % 1_000_000) as libc::suseconds_t,
    })
}

// Bound control-plane allocation independently of the kernel-reported length.
const MAX_DATAGRAM: usize = 1024 * 1024;

fn reserve_datagram(buffer: &mut Vec<u8>, size: usize) -> Result<()> {
    if size == 0 || size > MAX_DATAGRAM {
        return Err(malformed());
    }
    buffer
        .try_reserve(size.saturating_sub(buffer.len()))
        .map_err(io::Error::other)
}

fn malformed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "malformed rtnetlink reply")
}

fn validate_change(index: u32, change: LinkChange) -> Result<()> {
    if matches!(change, LinkChange::Mtu(0)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "MTU must be nonzero",
        ));
    }
    if index == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "zero interface index",
        ));
    }
    if let LinkChange::Mac(mac) = change {
        validate_interface_mac(mac)?;
    }
    Ok(())
}

fn observed_mac(link: &Link) -> Result<MacAddress> {
    link.mac
        .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "no six-byte address"))
}

fn verify_effective_change(change: LinkChange, link: &Link) -> Result<()> {
    let mismatch = match change {
        LinkChange::Mtu(mtu) if link.mtu != mtu => "MTU",
        LinkChange::AdminUp(up) if (link.flags & libc::IFF_UP as u32 != 0) != up => {
            "administrative state"
        }
        LinkChange::Mac(mac) if observed_mac(link)? != mac => "address",
        _ => return Ok(()),
    };
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        format!("driver did not apply the requested {mismatch}"),
    ))
}

fn finish_lookup(query: LinkQuery<'_>, reply: Option<Link>) -> Result<Link> {
    let link = reply.ok_or_else(malformed)?;
    // Only the index identifies the same interface across a rename. A
    // name lookup may use an alias and receive the canonical name.
    if matches!(query, LinkQuery::Index(index) if index != link.index) {
        return Err(malformed());
    }
    Ok(link)
}

/// Retries interrupted socket calls, preserving other native errors.
fn syscall<T>(mut call: impl FnMut() -> Result<T>) -> Result<T> {
    loop {
        match call() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

/// Encodes an `RTM_GETLINK` request.
fn encode_query(query: LinkQuery<'_>, sequence: u32) -> Vec<u8> {
    let mut link = LinkMessage::default();
    match query {
        LinkQuery::Name(name) => link.attributes.push(LinkAttribute::IfName(name.to_owned())),
        LinkQuery::Index(index) => link.header.index = index,
    }
    encode(RouteNetlinkMessage::GetLink(link), sequence)
}

/// Builds the native request body to configure an existing link.
///
/// Use it with a caller-owned rtnetlink socket: this function does not perform
/// I/O, switch namespaces or assign a sequence number. MTU and administrative
/// state can travel in a single request; this does not guarantee atomic
/// application by the kernel. A missing field leaves it unchanged. Only the
/// IFF_UP bit is affected when administrative state is present.
/// The socket owner remains responsible for validating the request and
/// reading back effective state after partial application.
#[must_use]
pub fn link_config_message(index: u32, mtu: Option<u32>, admin_up: Option<bool>) -> LinkMessage {
    let mut link = LinkMessage::default();
    link.header.index = index;
    if let Some(mtu) = mtu {
        link.attributes.push(LinkAttribute::Mtu(mtu));
    }
    if let Some(up) = admin_up {
        link.header.flags = if up {
            LinkFlags::Up
        } else {
            LinkFlags::empty()
        };
        link.header.change_mask = LinkFlags::Up;
    }
    link
}

/// Encodes an `RTM_NEWLINK` request carrying exactly one change.
fn encode_change(index: u32, change: LinkChange, sequence: u32) -> Vec<u8> {
    let link = match change {
        LinkChange::Mtu(mtu) => link_config_message(index, Some(mtu), None),
        LinkChange::AdminUp(up) => link_config_message(index, None, Some(up)),
        LinkChange::Mac(mac) => {
            let mut link = link_config_message(index, None, None);
            link.attributes
                .push(LinkAttribute::Address(mac.octets().to_vec()));
            link
        }
    };
    encode(RouteNetlinkMessage::NewLink(link), sequence)
}

fn encode(message: RouteNetlinkMessage, sequence: u32) -> Vec<u8> {
    let mut header = NetlinkHeader::default();
    header.flags = NLM_F_REQUEST | NLM_F_ACK;
    header.sequence_number = sequence;
    let mut packet = NetlinkMessage::new(header, NetlinkPayload::InnerMessage(message));
    packet.finalize();
    let mut bytes = vec![0; packet.buffer_len()];
    packet.serialize(&mut bytes);
    bytes
}

/// What one exchange has collected so far.
#[derive(Debug, Default)]
struct Reply {
    /// The link from an `RTM_NEWLINK` reply, if one arrived.
    link: Option<Link>,
}

/// Decodes one datagram of the reply to the request with `sequence`.
///
/// Returns `Ok(true)` once the kernel's ACK for `sequence` is seen, and
/// `Ok(false)` when more datagrams are needed. A NACK is returned as its
/// mapped error; a message that breaks the protocol is
/// an invalid-data error.
fn decode_datagram(datagram: &[u8], sequence: u32, reply: &mut Reply) -> Result<bool> {
    let mut rest = datagram;
    while !rest.is_empty() {
        let buffer = NetlinkBuffer::new_checked(rest).map_err(|_| malformed())?;
        let length = buffer.length() as usize;
        if !(16..=rest.len()).contains(&length) {
            return Err(malformed());
        }
        if buffer.sequence_number() == sequence {
            let message = NetlinkMessage::<RouteNetlinkMessage>::deserialize(&rest[..length])
                .map_err(|_| malformed())?;
            match message.payload {
                NetlinkPayload::Error(error) => {
                    return match error.code {
                        None => Ok(true),
                        Some(code) => Err(nack(code.get())),
                    };
                }
                NetlinkPayload::InnerMessage(RouteNetlinkMessage::NewLink(link)) => {
                    // This is a single-interface exchange, not a link dump.
                    if reply.link.is_some() {
                        return Err(malformed());
                    }
                    reply.link = Some(decode_link(link)?);
                }
                NetlinkPayload::Done(_) | NetlinkPayload::Overrun(_) => {
                    return Err(malformed());
                }
                // NLMSG_NOOP and unrelated rtnetlink messages carry nothing
                // this exchange needs.
                _ => {}
            }
        }
        // Messages are 4-byte aligned inside a datagram; the last one may
        // omit its padding.
        let next = length
            .checked_add(3)
            .map_or(rest.len(), |n| n & !3)
            .min(rest.len());
        rest = &rest[next..];
    }
    Ok(false)
}

/// A kernel NACK is final; never replay a potentially applied mutation.
fn nack(code: i32) -> io::Error {
    io::Error::from_raw_os_error(code.saturating_neg())
}

/// IFLA_ADDRESS is not necessarily a MAC. Preserve the link properties for
/// known native address formats without exposing them as Ethernet addresses.
fn decode_mac(layer: LinkLayerType, address: &[u8]) -> Result<Option<MacAddress>> {
    let native_len = match layer {
        LinkLayerType::Tunnel | LinkLayerType::Sit | LinkLayerType::Ipgre => 4,
        LinkLayerType::Tunnel6 | LinkLayerType::Ip6gre => 16,
        LinkLayerType::Infiniband => 20,
        _ => {
            return MacAddress::from_slice(address)
                .map(Some)
                .ok_or_else(malformed);
        }
    };
    if address.len() != native_len {
        return Err(malformed());
    }
    Ok(None)
}

fn decode_link(message: LinkMessage) -> Result<Link> {
    if message.header.index == 0 {
        return Err(malformed());
    }
    let mut name = None;
    let mut mtu = None;
    let mut carrier_up = None;
    let mut mac = None;
    for attribute in message.attributes {
        match attribute {
            LinkAttribute::IfName(value) => name = Some(value),
            LinkAttribute::Mtu(value) => mtu = Some(value),
            LinkAttribute::Carrier(value) => carrier_up = Some(value != 0),
            LinkAttribute::Address(bytes) => {
                mac = decode_mac(message.header.link_layer_type, &bytes)?;
            }
            _ => {}
        }
    }
    match (name, mtu) {
        (Some(name), Some(mtu)) => Ok(Link {
            index: message.header.index,
            name,
            mtu,
            flags: message.header.flags.bits(),
            carrier_up,
            mac,
        }),
        _ => Err(malformed()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RTM_NEWLINK: u16 = 16;
    const RTM_GETLINK: u16 = 18;
    const NLMSG_ERROR: u16 = 2;
    const NLMSG_DONE: u16 = 3;
    const NLMSG_NOOP: u16 = 1;
    const NLM_F_MULTIPART: u16 = 0x02;
    const NLM_F_CAPPED: u16 = 0x100;
    const NLM_F_ACK_TLVS: u16 = 0x200;
    const IFLA_ADDRESS: u16 = 1;
    const IFLA_IFNAME: u16 = 3;
    const IFLA_MTU: u16 = 4;
    const IFLA_CARRIER: u16 = 33;
    const REQUEST_ACK: u16 = 0x01 | 0x04;
    const IFF_UP: u32 = 0x1;
    const IFF_RUNNING: u32 = 0x40;
    const ARPHRD_NONE: u16 = 0xfffe;
    const ARPHRD_ETHER: u16 = 1;
    const ARPHRD_IP6GRE: u16 = 823;

    /// One netlink message: header plus `payload`, padded to 4 bytes.
    fn nlmsg(kind: u16, flags: u16, sequence: u32, payload: &[u8]) -> Vec<u8> {
        let length = u32::try_from(16 + payload.len()).unwrap();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&length.to_ne_bytes());
        bytes.extend_from_slice(&kind.to_ne_bytes());
        bytes.extend_from_slice(&flags.to_ne_bytes());
        bytes.extend_from_slice(&sequence.to_ne_bytes());
        bytes.extend_from_slice(&0u32.to_ne_bytes());
        bytes.extend_from_slice(payload);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    /// A `struct ifinfomsg`.
    fn ifinfomsg(link_type: u16, index: u32, flags: u32, change: u32) -> Vec<u8> {
        let mut bytes = vec![0, 0];
        bytes.extend_from_slice(&link_type.to_ne_bytes());
        bytes.extend_from_slice(&index.to_ne_bytes());
        bytes.extend_from_slice(&flags.to_ne_bytes());
        bytes.extend_from_slice(&change.to_ne_bytes());
        bytes
    }

    /// One attribute, padded to 4 bytes.
    fn nla(kind: u16, data: &[u8]) -> Vec<u8> {
        let length = u16::try_from(4 + data.len()).unwrap();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&length.to_ne_bytes());
        bytes.extend_from_slice(&kind.to_ne_bytes());
        bytes.extend_from_slice(data);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    /// An `NLMSG_ERROR` answer: `code` (0 = ACK) plus the echoed request
    /// header and any extended-ACK attributes.
    fn ack(sequence: u32, code: i32, trailer: &[u8]) -> Vec<u8> {
        let mut payload = code.to_ne_bytes().to_vec();
        payload.extend_from_slice(&nlmsg(RTM_NEWLINK, REQUEST_ACK, sequence, &[]));
        payload.extend_from_slice(trailer);
        let flags = if trailer.is_empty() {
            0
        } else {
            NLM_F_ACK_TLVS
        };
        nlmsg(NLMSG_ERROR, flags, sequence, &payload)
    }

    fn link_reply(
        sequence: u32,
        link_type: u16,
        index: u32,
        flags: u32,
        attrs: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut payload = ifinfomsg(link_type, index, flags, 0);
        for attr in attrs {
            payload.extend_from_slice(attr);
        }
        nlmsg(RTM_NEWLINK, 0, sequence, &payload)
    }

    fn is_unknown(error: &io::Error) -> bool {
        error.kind() == io::ErrorKind::InvalidData
    }

    #[cfg(target_endian = "little")]
    #[test]
    fn get_by_name_matches_the_literal_wire_bytes() {
        #[rustfmt::skip]
        let expected: [u8; 44] = [
            44, 0, 0, 0,   18, 0,   5, 0,   7, 0, 0, 0,   0, 0, 0, 0, // nlmsghdr
            0, 0,   0, 0,   0, 0, 0, 0,   0, 0, 0, 0,   0, 0, 0, 0,   // ifinfomsg
            9, 0,   3, 0,   b't', b'u', b'n', b'0', 0,   0, 0, 0,    // IFLA_IFNAME
        ];
        assert_eq!(encode_query(LinkQuery::Name("tun0"), 7), expected);
    }

    #[test]
    fn get_requests_encode_as_rtm_getlink_with_ack() {
        let mut by_name = ifinfomsg(0, 0, 0, 0);
        by_name.extend_from_slice(&nla(IFLA_IFNAME, b"tl-test\0"));
        assert_eq!(
            encode_query(LinkQuery::Name("tl-test"), 1),
            nlmsg(RTM_GETLINK, REQUEST_ACK, 1, &by_name)
        );
        assert_eq!(
            encode_query(LinkQuery::Index(42), u32::MAX),
            nlmsg(RTM_GETLINK, REQUEST_ACK, u32::MAX, &ifinfomsg(0, 42, 0, 0))
        );
    }

    #[test]
    fn each_change_is_one_rtm_newlink_with_one_attribute() {
        let mut mtu = ifinfomsg(0, 9, 0, 0);
        mtu.extend_from_slice(&nla(IFLA_MTU, &1400u32.to_ne_bytes()));
        assert_eq!(
            encode_change(9, LinkChange::Mtu(1400), 3),
            nlmsg(RTM_NEWLINK, REQUEST_ACK, 3, &mtu)
        );

        let address = [0x02, 0x00, 0x5e, 0x10, 0x20, 0x30];
        let mut mac = ifinfomsg(0, 9, 0, 0);
        mac.extend_from_slice(&nla(IFLA_ADDRESS, &address));
        assert_eq!(
            encode_change(9, LinkChange::Mac(MacAddress::new(address)), 4),
            nlmsg(RTM_NEWLINK, REQUEST_ACK, 4, &mac)
        );
    }

    #[test]
    fn admin_state_sets_only_iff_up_through_the_change_mask() {
        assert_eq!(
            encode_change(5, LinkChange::AdminUp(true), 1),
            nlmsg(
                RTM_NEWLINK,
                REQUEST_ACK,
                1,
                &ifinfomsg(0, 5, IFF_UP, IFF_UP)
            )
        );
        assert_eq!(
            encode_change(5, LinkChange::AdminUp(false), 2),
            nlmsg(RTM_NEWLINK, REQUEST_ACK, 2, &ifinfomsg(0, 5, 0, IFF_UP))
        );
    }

    #[test]
    fn config_encodes_mtu_and_admin_state_in_one_request() {
        for (admin_up, flags, mask) in [
            (Some(true), IFF_UP, IFF_UP),
            (Some(false), 0, IFF_UP),
            (None, 0, 0),
        ] {
            let mut expected = ifinfomsg(0, 5, flags, mask);
            expected.extend_from_slice(&nla(IFLA_MTU, &9000u32.to_ne_bytes()));
            let message = link_config_message(5, Some(9000), admin_up);
            assert_eq!(
                encode(RouteNetlinkMessage::NewLink(message), 23),
                nlmsg(RTM_NEWLINK, REQUEST_ACK, 23, &expected),
            );
        }
    }

    #[test]
    fn a_link_reply_then_its_ack_decode_in_one_datagram() {
        let mut datagram = link_reply(
            11,
            ARPHRD_NONE,
            7,
            IFF_UP | IFF_RUNNING,
            &[
                nla(IFLA_IFNAME, b"tun0\0"),
                nla(IFLA_MTU, &1500u32.to_ne_bytes()),
            ],
        );
        datagram.extend_from_slice(&ack(11, 0, &[]));
        let mut reply = Reply::default();
        assert!(decode_datagram(&datagram, 11, &mut reply).unwrap());
        assert_eq!(
            reply.link,
            Some(Link {
                index: 7,
                name: "tun0".to_owned(),
                mtu: 1500,
                flags: IFF_UP | IFF_RUNNING,
                carrier_up: None,
                mac: None,
            })
        );
    }

    #[test]
    fn indexed_lookup_requires_the_same_interface_in_the_reply() {
        let sequence = 11;
        let mut datagram = link_reply(
            sequence,
            ARPHRD_ETHER,
            7,
            IFF_UP,
            &[
                nla(IFLA_IFNAME, b"eth0\0"),
                nla(IFLA_MTU, &1500u32.to_ne_bytes()),
            ],
        );
        datagram.extend_from_slice(&ack(sequence, 0, &[]));
        let mut reply = Reply::default();
        assert!(decode_datagram(&datagram, sequence, &mut reply).unwrap());
        assert_eq!(
            finish_lookup(LinkQuery::Index(7), reply.link.clone())
                .unwrap()
                .index,
            7
        );
        // A name can be an alias; accept the kernel's canonical name in the reply.
        assert_eq!(
            finish_lookup(LinkQuery::Name("eth-alias"), reply.link.clone())
                .unwrap()
                .name,
            "eth0"
        );
        assert!(is_unknown(
            &finish_lookup(LinkQuery::Index(8), reply.link).unwrap_err()
        ));
        assert!(is_unknown(
            &finish_lookup(LinkQuery::Index(7), None).unwrap_err()
        ));
    }

    #[test]
    fn one_link_reply_cannot_be_replaced_by_a_second_record() {
        let response = |index| {
            link_reply(
                11,
                ARPHRD_ETHER,
                index,
                IFF_UP,
                &[
                    nla(IFLA_IFNAME, b"eth0\0"),
                    nla(IFLA_MTU, &1500u32.to_ne_bytes()),
                ],
            )
        };
        let mut reply = Reply::default();
        assert!(!decode_datagram(&response(7), 11, &mut reply).unwrap());
        for index in [7, 8] {
            let error = decode_datagram(&response(index), 11, &mut reply).unwrap_err();
            assert!(is_unknown(&error));
            assert_eq!(reply.link.as_ref().unwrap().index, 7);
        }

        let mut datagram = response(7);
        datagram.extend_from_slice(&response(8));
        datagram.extend_from_slice(&ack(11, 0, &[]));
        let error = decode_datagram(&datagram, 11, &mut Reply::default()).unwrap_err();
        assert!(is_unknown(&error));
    }

    #[test]
    fn zero_index_is_not_a_valid_reply_interface() {
        let response = link_reply(
            11,
            ARPHRD_ETHER,
            0,
            IFF_UP,
            &[
                nla(IFLA_IFNAME, b"eth0\0"),
                nla(IFLA_MTU, &1500u32.to_ne_bytes()),
            ],
        );
        let error = decode_datagram(&response, 11, &mut Reply::default()).unwrap_err();
        assert!(is_unknown(&error));
    }

    #[test]
    fn carrier_state_is_decoded_separately_from_administrative_state() {
        for (sequence, carrier, expected) in [(21, 0u8, false), (22, 1u8, true)] {
            let mut datagram = link_reply(
                sequence,
                ARPHRD_ETHER,
                9,
                IFF_UP,
                &[
                    nla(IFLA_IFNAME, b"eth-test\0"),
                    nla(IFLA_MTU, &1500u32.to_ne_bytes()),
                    nla(IFLA_CARRIER, &[carrier]),
                ],
            );
            datagram.extend_from_slice(&ack(sequence, 0, &[]));
            let mut reply = Reply::default();
            assert!(decode_datagram(&datagram, sequence, &mut reply).unwrap());
            let link = reply.link.unwrap();
            assert_eq!(link.name, "eth-test");
            assert_ne!(link.flags & IFF_UP, 0);
            assert_eq!(link.carrier_up, Some(expected));
        }
    }

    #[test]
    fn a_tap_reply_carries_its_mac_and_may_span_two_datagrams() {
        let address = [0x02, 0, 0, 0, 0, 1];
        let first = link_reply(
            2,
            ARPHRD_ETHER,
            8,
            0,
            &[
                nla(IFLA_IFNAME, b"tap0\0"),
                nla(IFLA_MTU, &9000u32.to_ne_bytes()),
                nla(IFLA_ADDRESS, &address),
            ],
        );
        let mut reply = Reply::default();
        assert!(!decode_datagram(&first, 2, &mut reply).unwrap());
        assert!(decode_datagram(&ack(2, 0, &[]), 2, &mut reply).unwrap());
        let link = reply.link.unwrap();
        assert_eq!(
            (link.index, link.mtu, link.mac),
            (8, 9000, Some(MacAddress::new(address)))
        );
        assert_eq!(link.flags & IFF_UP, 0);
    }

    #[test]
    fn a_plain_ack_completes_a_change() {
        let mut reply = Reply::default();
        assert!(decode_datagram(&ack(3, 0, &[]), 3, &mut reply).unwrap());
        assert!(reply.link.is_none());
    }

    #[test]
    fn nacks_preserve_native_error_codes() {
        for code in [
            libc::ENODEV,
            libc::EPERM,
            libc::EEXIST,
            libc::EOPNOTSUPP,
            libc::EINTR,
            libc::ERANGE,
        ] {
            let error = decode_datagram(&ack(4, -code, &[]), 4, &mut Reply::default()).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(code));
        }
    }

    #[test]
    fn extended_ack_attributes_do_not_change_the_errno() {
        // NLMSGERR_ATTR_MSG (1) with a text, as the kernel appends under
        // NETLINK_EXT_ACK; the header carries NLM_F_ACK_TLVS (0x200).
        let trailer = nla(1, b"Invalid MTU\0");
        let mut payload = (-libc::EINVAL).to_ne_bytes().to_vec();
        payload.extend_from_slice(&nlmsg(RTM_NEWLINK, REQUEST_ACK, 5, &[]));
        payload.extend_from_slice(&trailer);
        let datagram = nlmsg(NLMSG_ERROR, 0x200, 5, &payload);
        let error = decode_datagram(&datagram, 5, &mut Reply::default()).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EINVAL));
        // An ACK with attributes attached is still an ACK.
        let mut reply = Reply::default();
        assert!(decode_datagram(&ack(6, 0, &trailer), 6, &mut reply).unwrap());
    }

    #[test]
    fn capped_extended_ack_does_not_require_the_original_payload() {
        let request = encode_query(LinkQuery::Name("tun0"), 5);
        let trailer = nla(1, b"No such device\0");
        for code in [0, -libc::ENODEV] {
            let mut payload = code.to_ne_bytes().to_vec();
            payload.extend_from_slice(&request[..16]);
            payload.extend_from_slice(&trailer);
            let ack = nlmsg(NLMSG_ERROR, NLM_F_CAPPED | NLM_F_ACK_TLVS, 5, &payload);
            let result = decode_datagram(&ack, 5, &mut Reply::default());
            if code == 0 {
                assert!(result.unwrap());
            } else {
                assert_eq!(result.unwrap_err().raw_os_error(), Some(libc::ENODEV));
            }
        }
    }

    #[test]
    fn messages_for_other_sequence_numbers_are_skipped() {
        let mut datagram = ack(1, -libc::EPERM, &[]);
        datagram.extend_from_slice(&nlmsg(NLMSG_NOOP, 0, 9, &[]));
        datagram.extend_from_slice(&link_reply(
            1,
            ARPHRD_NONE,
            3,
            0,
            &[
                nla(IFLA_IFNAME, b"old\0"),
                nla(IFLA_MTU, &1u32.to_ne_bytes()),
            ],
        ));
        let mut reply = Reply::default();
        assert!(!decode_datagram(&datagram, 9, &mut reply).unwrap());
        assert!(reply.link.is_none());
        assert!(decode_datagram(&ack(9, 0, &[]), 9, &mut reply).unwrap());
    }

    #[test]
    fn socket_timeout_never_disables_deadline_by_rounding() {
        assert!(socket_timeout(Duration::ZERO).is_err());
        let tiny = socket_timeout(Duration::from_nanos(1)).unwrap();
        assert_eq!((tiny.tv_sec, tiny.tv_usec), (0, 1));
        let normal = socket_timeout(Duration::from_millis(1500)).unwrap();
        assert_eq!((normal.tv_sec, normal.tv_usec), (1, 500_000));
    }

    #[test]
    fn datagram_allocation_is_bounded_and_reusable() {
        let mut buffer = Vec::new();
        assert!(reserve_datagram(&mut buffer, 0).is_err());
        assert!(reserve_datagram(&mut buffer, MAX_DATAGRAM + 1).is_err());
        assert_eq!(buffer.capacity(), 0);
        reserve_datagram(&mut buffer, 4096).unwrap();
        let pointer = buffer.as_ptr();
        reserve_datagram(&mut buffer, 1024).unwrap();
        assert_eq!(buffer.as_ptr(), pointer);
        assert!(buffer.capacity() >= 4096);
    }

    #[test]
    fn protocol_violations_are_platform_unknown() {
        let mut reply = Reply::default();
        // Shorter than a netlink header.
        assert!(is_unknown(
            &decode_datagram(&[1, 2, 3], 1, &mut reply).unwrap_err()
        ));
        // A length field past the end of the datagram.
        let mut cut = ack(1, 0, &[]);
        cut.truncate(cut.len() - 4);
        assert!(is_unknown(
            &decode_datagram(&cut, 1, &mut reply).unwrap_err()
        ));
        // An NLMSG_ERROR too short for its code.
        assert!(is_unknown(
            &decode_datagram(&nlmsg(NLMSG_ERROR, 0, 1, &[0, 0]), 1, &mut reply).unwrap_err()
        ));
        // NLMSG_DONE never ends a non-dump request.
        for flags in [0, NLM_F_MULTIPART] {
            assert!(is_unknown(
                &decode_datagram(
                    &nlmsg(NLMSG_DONE, flags, 1, &0i32.to_ne_bytes()),
                    1,
                    &mut reply
                )
                .unwrap_err()
            ));
        }
        // A length field shorter than the header itself (0 would otherwise
        // never advance through the datagram).
        for length in [0u32, 4, 15] {
            let mut short = ack(1, 0, &[]);
            short[..4].copy_from_slice(&length.to_ne_bytes());
            assert!(is_unknown(
                &decode_datagram(&short, 1, &mut reply).unwrap_err()
            ));
        }
    }

    #[test]
    fn a_tun_reply_with_link_info_decodes() {
        // What the kernel reports for a TUN device: IFLA_LINKINFO (18)
        // carrying IFLA_INFO_KIND (1) "tun" and IFLA_INFO_DATA (2) with the
        // tun attributes (IFLA_TUN_TYPE = 1, IFLA_TUN_PI = 0, ...).
        let mut tun_data = nla(1, &[1]);
        tun_data.extend_from_slice(&nla(2, &[0]));
        tun_data.extend_from_slice(&nla(8, &[0]));
        let mut info = nla(1, b"tun\0");
        info.extend_from_slice(&nla(2, &tun_data));
        let mut datagram = link_reply(
            12,
            ARPHRD_NONE,
            21,
            0,
            &[
                nla(IFLA_IFNAME, b"tln0\0"),
                nla(IFLA_MTU, &1500u32.to_ne_bytes()),
                nla(18, &info),
            ],
        );
        datagram.extend_from_slice(&ack(12, 0, &[]));
        let mut reply = Reply::default();
        assert!(decode_datagram(&datagram, 12, &mut reply).unwrap());
        let link = reply.link.unwrap();
        assert_eq!(
            (link.index, link.name.as_str(), link.mac),
            (21, "tln0", None)
        );
    }

    #[test]
    fn native_non_ethernet_addresses_keep_link_properties_available() {
        for (link_type, address_len) in [
            (libc::ARPHRD_TUNNEL, 4),
            (libc::ARPHRD_TUNNEL6, 16),
            (libc::ARPHRD_SIT, 4),
            (libc::ARPHRD_IPGRE, 4),
            (ARPHRD_IP6GRE, 16),
            (libc::ARPHRD_INFINIBAND, 20),
        ] {
            let frame = |address: &[u8]| {
                link_reply(
                    1,
                    link_type,
                    3,
                    IFF_UP,
                    &[
                        nla(IFLA_IFNAME, b"native0\0"),
                        nla(IFLA_MTU, &1480u32.to_ne_bytes()),
                        nla(IFLA_CARRIER, &[1]),
                        nla(IFLA_ADDRESS, address),
                    ],
                )
            };
            let mut reply = Reply::default();
            let mut datagram = frame(&[1; 20][..address_len]);
            datagram.extend_from_slice(&ack(1, 0, &[]));
            assert!(decode_datagram(&datagram, 1, &mut reply).unwrap());
            let link = reply.link.unwrap();
            assert_eq!(link.index, 3);
            assert_eq!(link.name, "native0");
            assert_eq!(link.mtu, 1480);
            assert_eq!(link.flags, IFF_UP);
            assert_eq!(link.carrier_up, Some(true));
            assert_eq!(link.mac, None);
            // A malformed native address must not be accepted as a six-byte MAC.
            for len in [6, address_len - 1, address_len + 1] {
                assert!(is_unknown(
                    &decode_datagram(&frame(&[1; 21][..len]), 1, &mut Reply::default())
                        .unwrap_err()
                ));
            }
        }
    }

    #[test]
    fn link_replies_missing_fields_or_with_odd_addresses_are_rejected() {
        let no_mtu = link_reply(1, ARPHRD_NONE, 3, 0, &[nla(IFLA_IFNAME, b"tun0\0")]);
        assert!(is_unknown(
            &decode_datagram(&no_mtu, 1, &mut Reply::default()).unwrap_err()
        ));
        let no_name = link_reply(
            1,
            ARPHRD_NONE,
            3,
            0,
            &[nla(IFLA_MTU, &1500u32.to_ne_bytes())],
        );
        assert!(is_unknown(
            &decode_datagram(&no_name, 1, &mut Reply::default()).unwrap_err()
        ));
        let short_mac = link_reply(
            1,
            ARPHRD_ETHER,
            3,
            0,
            &[
                nla(IFLA_IFNAME, b"tap0\0"),
                nla(IFLA_MTU, &1500u32.to_ne_bytes()),
                nla(IFLA_ADDRESS, &[1, 2, 3, 4]),
            ],
        );
        assert!(is_unknown(
            &decode_datagram(&short_mac, 1, &mut Reply::default()).unwrap_err()
        ));
    }

    #[test]
    fn sequence_numbers_never_use_zero() {
        let mut socket = RouteSocket::open().unwrap();
        socket.sequence = u32::MAX;
        assert_eq!(socket.next_sequence(), 1);
        assert_eq!(socket.next_sequence(), 2);
    }

    #[test]
    #[ignore = "requires an explicitly provisioned disposable Ethernet link and CAP_NET_ADMIN"]
    fn real_mac_round_trip() {
        let name = std::env::var("LATTICE_TEST_MAC_INTERFACE")
            .expect("disposable interface name required");
        let mut socket = RouteSocket::open().unwrap();
        let link = socket.get_link(LinkQuery::Name(&name)).unwrap();
        let before = socket.mac_address(link.index).unwrap();
        let mut octets = [2, 0x4c, 0x41, 0x54, 0, 1];
        if before.octets() == octets {
            octets[5] = 2;
        }
        let target = MacAddress::new(octets);
        socket.set_mac_address(link.index, target).unwrap();
        assert_eq!(socket.mac_address(link.index).unwrap(), target);
        socket.set_mac_address(link.index, before).unwrap();
        assert_eq!(socket.mac_address(link.index).unwrap(), before);
        assert_eq!(
            socket.get_link(LinkQuery::Index(link.index)).unwrap().name,
            name
        );
    }

    // The tests below talk to the running kernel. They only read (no
    // privilege, no change to the host) and rely on the loopback interface
    // every network namespace has.

    #[test]
    fn admin_state_helper_matches_the_observed_loopback_flags() {
        let mut socket = RouteSocket::open().unwrap();
        let link = socket.get_link(LinkQuery::Name("lo")).unwrap();
        assert_eq!(
            socket.admin_up(link.index).unwrap(),
            link.flags & libc::IFF_UP as u32 != 0
        );
        assert!(socket.admin_up(link.index).unwrap());
    }

    #[test]
    fn admin_state_rejects_zero_index_before_kernel_io() {
        let mut socket = RouteSocket::open().unwrap();
        assert_eq!(
            socket.admin_up(0).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            socket.set_admin_up(0, false).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            socket.carrier_up(0).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(socket.get_link(LinkQuery::Name("lo")).unwrap().name, "lo");
    }

    #[test]
    #[ignore = "requires an explicitly provisioned disposable Ethernet link and CAP_NET_ADMIN"]
    fn real_admin_state_round_trip() {
        let name = std::env::var("LATTICE_TEST_MAC_INTERFACE")
            .expect("disposable interface name required");
        let mut socket = RouteSocket::open().unwrap();
        let link = socket.get_link(LinkQuery::Name(&name)).unwrap();
        let before = socket.admin_up(link.index).unwrap();

        socket.set_admin_up(link.index, !before).unwrap();
        assert_eq!(socket.admin_up(link.index).unwrap(), !before);

        socket.set_admin_up(link.index, before).unwrap();
        assert_eq!(socket.admin_up(link.index).unwrap(), before);
        assert_eq!(
            socket.get_link(LinkQuery::Index(link.index)).unwrap().name,
            name
        );
    }

    #[test]
    #[ignore = "requires a disposable veth pair and CAP_NET_ADMIN"]
    fn real_carrier_state_tracks_peer_admin_state() {
        let name = std::env::var("LATTICE_TEST_CARRIER_INTERFACE")
            .expect("disposable veth interface name required");
        let peer_name =
            std::env::var("LATTICE_TEST_CARRIER_PEER").expect("disposable veth peer name required");
        let mut socket = RouteSocket::open().unwrap();
        let link = socket.get_link(LinkQuery::Name(&name)).unwrap();
        let peer = socket.get_link(LinkQuery::Name(&peer_name)).unwrap();

        assert!(socket.admin_up(link.index).unwrap());
        assert!(socket.admin_up(peer.index).unwrap());
        assert_eq!(socket.carrier_up(link.index).unwrap(), Some(true));

        socket.set_admin_up(peer.index, false).unwrap();
        assert!(socket.admin_up(link.index).unwrap());
        assert_eq!(socket.carrier_up(link.index).unwrap(), Some(false));

        socket.set_admin_up(peer.index, true).unwrap();
        assert_eq!(socket.carrier_up(link.index).unwrap(), Some(true));
    }

    #[test]
    #[ignore = "requires an explicitly provisioned disposable Ethernet link and CAP_NET_ADMIN"]
    fn real_mtu_round_trip_preserves_administrative_state() {
        let name = std::env::var("LATTICE_TEST_MAC_INTERFACE")
            .expect("disposable interface name required");
        let mut socket = RouteSocket::open().unwrap();
        let link = socket.get_link(LinkQuery::Name(&name)).unwrap();
        let before = socket.mtu(link.index).unwrap();
        let admin_before = socket.admin_up(link.index).unwrap();
        let target = if before == 1400 { 1401 } else { 1400 };

        socket.set_mtu(link.index, target).unwrap();
        assert_eq!(socket.mtu(link.index).unwrap(), target);
        assert_eq!(socket.admin_up(link.index).unwrap(), admin_before);

        socket.set_mtu(link.index, before).unwrap();
        assert_eq!(socket.mtu(link.index).unwrap(), before);
        assert_eq!(socket.admin_up(link.index).unwrap(), admin_before);
        assert_eq!(
            socket.get_link(LinkQuery::Index(link.index)).unwrap().name,
            name
        );
    }

    #[test]
    #[ignore = "requires disposable SIT and GRE interfaces in an isolated Linux network namespace"]
    fn real_tunnel_properties_do_not_require_a_mac() {
        let mut socket = RouteSocket::open().unwrap();
        for name in ["ll-sit", "ll-gre", "ll-gre6"] {
            let by_name = socket.get_link(LinkQuery::Name(name)).unwrap();
            let by_index = socket.get_link(LinkQuery::Index(by_name.index)).unwrap();
            assert_eq!(by_name.name, name);
            assert_eq!(by_index.name, name);
            assert_eq!(by_name.mtu, 1400);
            assert_eq!(by_index.mtu, 1400);
            assert_eq!(by_name.mac, None);
            assert_eq!(by_index.mac, None);
            assert_eq!(socket.mtu(by_name.index).unwrap(), 1400);
            assert!(socket.admin_up(by_name.index).unwrap());
            assert_eq!(
                socket.carrier_up(by_name.index).unwrap(),
                by_index.carrier_up
            );
            assert_eq!(
                socket.mac_address(by_name.index).unwrap_err().kind(),
                io::ErrorKind::Unsupported,
            );
        }
    }

    #[test]
    fn mtu_helper_matches_the_observed_loopback_link() {
        let mut socket = RouteSocket::open().unwrap();
        let link = socket.get_link(LinkQuery::Name("lo")).unwrap();
        use link_lattice_platform::LinkControl;

        assert_eq!(
            LinkControl::mtu(&mut socket, &link.index).unwrap(),
            link.mtu
        );
        assert_eq!(
            LinkControl::admin_up(&mut socket, &link.index).unwrap(),
            link.flags & libc::IFF_UP as u32 != 0,
        );
        assert!(link.mtu > 0);
        let error = socket.set_mtu(0, link.mtu).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn change_validation_is_independent_of_kernel_io() {
        let local = MacAddress::new([2, 0, 0, 0, 0, 1]);
        for (index, change) in [
            (0, LinkChange::AdminUp(true)),
            (7, LinkChange::Mtu(0)),
            (7, LinkChange::Mac(MacAddress::new([0; 6]))),
            (7, LinkChange::Mac(MacAddress::new([1, 0, 0, 0, 0, 1]))),
        ] {
            assert_eq!(
                validate_change(index, change).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        for change in [
            LinkChange::Mtu(1500),
            LinkChange::Mac(local),
            LinkChange::AdminUp(false),
        ] {
            validate_change(7, change).unwrap();
        }
    }

    #[test]
    fn readback_checks_only_the_requested_property() {
        let mac = MacAddress::new([2, 0, 0, 0, 0, 1]);
        let mut link = Link {
            index: 7,
            name: "eth0".to_owned(),
            mtu: 1500,
            flags: IFF_RUNNING,
            carrier_up: Some(true),
            mac: Some(mac),
        };
        for change in [
            LinkChange::Mtu(1500),
            LinkChange::Mac(mac),
            LinkChange::AdminUp(false),
        ] {
            verify_effective_change(change, &link).unwrap();
        }
        for change in [
            LinkChange::Mtu(9000),
            LinkChange::Mac(MacAddress::new([2, 0, 0, 0, 0, 2])),
            LinkChange::AdminUp(true),
        ] {
            assert_eq!(
                verify_effective_change(change, &link).unwrap_err().kind(),
                io::ErrorKind::Unsupported
            );
        }
        link.mac = None;
        assert_eq!(
            verify_effective_change(LinkChange::Mac(mac), &link)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Unsupported
        );
        verify_effective_change(LinkChange::Mtu(1500), &link).unwrap();
    }

    #[test]
    fn invalid_mac_is_rejected_before_looking_up_the_interface() {
        let mut socket = RouteSocket::open().unwrap();
        let error = socket
            .set_mac_address(i32::MAX as u32, MacAddress::new([0; 6]))
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(socket.sequence, 0);
    }

    #[test]
    fn zero_mtu_is_rejected_by_low_level_change_before_kernel_io() {
        let mut socket = RouteSocket::open().unwrap();
        let error = socket.set_link(u32::MAX, LinkChange::Mtu(0)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(error.to_string(), "MTU must be nonzero");
        assert_eq!(socket.get_link(LinkQuery::Name("lo")).unwrap().name, "lo");
    }

    #[test]
    fn zero_mtu_is_rejected_before_any_interface_lookup() {
        let mut socket = RouteSocket::open().unwrap();
        let error = socket.set_mtu(0, 0).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(error.to_string(), "MTU must be nonzero");
        // Validation failure must not poison the control socket.
        assert_eq!(socket.get_link(LinkQuery::Name("lo")).unwrap().name, "lo");
    }

    #[test]
    fn looks_up_loopback_by_name_and_by_index() {
        let mut socket = RouteSocket::open().unwrap();
        let by_name = socket.get_link(LinkQuery::Name("lo")).unwrap();
        assert_eq!(by_name.name, "lo");
        assert!(by_name.mtu > 0);
        assert!(by_name.index > 0);
        let by_index = socket.get_link(LinkQuery::Index(by_name.index)).unwrap();
        assert_eq!(by_index.name, "lo");
        assert_eq!(by_index.index, by_name.index);
    }

    #[test]
    fn missing_links_are_not_found() {
        let mut socket = RouteSocket::open().unwrap();
        let error = socket
            .get_link(LinkQuery::Name("tl-absent-9z"))
            .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ENODEV));
        let error = socket
            .get_link(LinkQuery::Index(i32::MAX as u32))
            .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ENODEV));
        // The socket stays usable after a NACK.
        assert_eq!(socket.get_link(LinkQuery::Name("lo")).unwrap().name, "lo");
    }

    #[test]
    fn a_change_to_a_missing_link_changes_nothing_and_is_refused() {
        // `RTM_NEWLINK` is checked for CAP_NET_ADMIN before the link is
        // looked up: without it the answer is `PermissionDenied`, with it
        // `NotFound`. Either way no interface exists to be changed.
        let mut socket = RouteSocket::open().unwrap();
        let error = socket
            .set_link(i32::MAX as u32, LinkChange::AdminUp(false))
            .unwrap_err();
        assert!(
            matches!(
                error.raw_os_error(),
                Some(libc::ENODEV | libc::EPERM | libc::EACCES)
            ),
            "{error:?}"
        );
        assert_eq!(socket.get_link(LinkQuery::Name("lo")).unwrap().name, "lo");
    }
}
