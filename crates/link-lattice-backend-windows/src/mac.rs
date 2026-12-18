use link_lattice_model::MacAddress;
use link_lattice_platform::validate_interface_mac;
use std::{io, mem, ptr};
use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_NOT_FOUND, INVALID_HANDLE_VALUE,
        },
        NetworkManagement::{
            IpHelper::{
                ConvertInterfaceGuidToLuid, GetIfEntry, GetIfEntry2, GetIpInterfaceEntry,
                MIB_IF_ADMIN_STATUS_DOWN, MIB_IF_ADMIN_STATUS_UP, MIB_IF_ROW2, MIB_IFROW,
                MIB_IPINTERFACE_ROW, SetIfEntry, SetIpInterfaceEntry,
            },
            Ndis::{
                MediaConnectStateConnected as MEDIA_CONNECT_STATE_CONNECTED,
                MediaConnectStateDisconnected as MEDIA_CONNECT_STATE_DISCONNECTED,
                MediaConnectStateUnknown as MEDIA_CONNECT_STATE_UNKNOWN, NET_LUID_LH,
            },
        },
        Networking::WinSock::{AF_INET, AF_INET6},
        System::Registry::*,
    },
    core::GUID,
};

const NETWORK_CLASS: GUID = GUID {
    data1: 0x4d36e972,
    data2: 0xe325,
    data3: 0x11ce,
    data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
};

fn status(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn guid_string(guid: &GUID) -> String {
    let [a, b, c, d, e, f, g, h] = guid.data4;
    format!(
        "{{{:08x}-{:04x}-{:04x}-{a:02x}{b:02x}-{c:02x}{d:02x}{e:02x}{f:02x}{g:02x}{h:02x}}}",
        guid.data1, guid.data2, guid.data3,
    )
}

fn row(luid: u64) -> io::Result<MIB_IF_ROW2> {
    if luid == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "zero interface LUID",
        ));
    }
    // SAFETY: MIB_IF_ROW2 consists of zero-initializable fields.
    let mut row: MIB_IF_ROW2 = unsafe { mem::zeroed() };
    row.InterfaceLuid = NET_LUID_LH { Value: luid };
    // SAFETY: row is writable and its LUID identifies the adapter.
    status(unsafe { GetIfEntry2(&mut row) })?;
    // SAFETY: successful GetIfEntry2 initialized InterfaceLuid.
    if unsafe { row.InterfaceLuid.Value } != luid {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(row)
}

/// Decodes the address and reported length from an IP Helper interface or
/// neighbor row. The fixed-capacity native array may contain padding.
pub fn mac_from_physical_address(bytes: &[u8], len: u32) -> Option<MacAddress> {
    MacAddress::from_slice(bytes.get(..usize::try_from(len).ok()?)?)
}

fn decode(bytes: &[u8], len: u32) -> io::Result<MacAddress> {
    mac_from_physical_address(bytes, len).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "interface has no six-byte physical address",
        )
    })
}

fn configured_address(mac: MacAddress) -> io::Result<Vec<u16>> {
    validate_interface_mac(mac)?;
    Ok(wide(&mac.to_string().replace(':', "")))
}

/// Reads the effective six-byte physical address using IP Helper and LUID.
pub fn mac_address(luid: u64) -> io::Result<MacAddress> {
    let row = row(luid)?;
    decode(&row.PhysicalAddress, row.PhysicalAddressLength)
}

/// Reads the administrative state, independently of carrier state.
pub fn admin_up(luid: u64) -> io::Result<bool> {
    Ok(row(luid)?.AdminStatus as u32 == MIB_IF_ADMIN_STATUS_UP)
}

/// Decodes the IP Helper media connection state. Unknown and future values
/// are not interpreted as a disconnected link.
fn decode_carrier_state(state: i32) -> Option<bool> {
    match state {
        MEDIA_CONNECT_STATE_CONNECTED => Some(true),
        MEDIA_CONNECT_STATE_DISCONNECTED => Some(false),
        MEDIA_CONNECT_STATE_UNKNOWN => None,
        _ => None,
    }
}

/// Reads physical carrier state independently of the administrative state.
/// Returns `None` when Windows or the network driver reports an unknown state.
pub fn carrier_up(luid: u64) -> io::Result<Option<bool>> {
    Ok(decode_carrier_state(row(luid)?.MediaConnectState))
}

/// Requests administrative state and returns a fresh observed state.
///
/// The native write may have succeeded even if the subsequent read fails.
pub fn set_admin_up(luid: u64, up: bool) -> io::Result<bool> {
    let observed = row(luid)?;
    // SAFETY: MIB_IFROW is zero-initializable.
    let mut legacy: MIB_IFROW = unsafe { mem::zeroed() };
    legacy.dwIndex = observed.InterfaceIndex;
    // SAFETY: the writable row identifies an existing interface.
    status(unsafe { GetIfEntry(&mut legacy) })?;
    legacy.dwAdminStatus = if up {
        MIB_IF_ADMIN_STATUS_UP
    } else {
        MIB_IF_ADMIN_STATUS_DOWN
    };
    // SAFETY: the initialized row remains live for the native call.
    status(unsafe { SetIfEntry(&legacy) })?;
    admin_up(luid)
}

/// Reads the interface MTU reported by IP Helper.
pub fn mtu(luid: u64) -> io::Result<u32> {
    Ok(row(luid)?.Mtu)
}

/// Requests MTU for every existing IP family and returns the observed link MTU.
///
/// Windows stores IP MTU per address family. An error can leave a partial
/// update; callers must observe both families before retrying.
pub fn set_mtu(luid: u64, mtu: u32) -> io::Result<u32> {
    if mtu == 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    row(luid)?;
    submit_mtu(|family| {
        // SAFETY: the native row is zero-initializable.
        let mut ip: MIB_IPINTERFACE_ROW = unsafe { mem::zeroed() };
        ip.Family = family;
        ip.InterfaceLuid = NET_LUID_LH { Value: luid };
        // SAFETY: the writable row identifies an IP interface.
        let code = unsafe { GetIpInterfaceEntry(&mut ip) };
        if code == ERROR_NOT_FOUND {
            return Ok(false);
        }
        status(code)?;
        ip.NlMtu = mtu;
        if family == AF_INET {
            ip.SitePrefixLength = 0;
        }
        // SAFETY: the initialized row is writable and was obtained from IP Helper.
        status(unsafe { SetIpInterfaceEntry(&mut ip) })?;
        Ok(true)
    })?;
    Ok(row(luid)?.Mtu)
}

fn submit_mtu(mut submit: impl FnMut(u16) -> io::Result<bool>) -> io::Result<()> {
    let mut applied = false;
    for family in [AF_INET, AF_INET6] {
        applied |= submit(family)?;
    }
    if applied {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(ERROR_NOT_FOUND as i32))
    }
}

#[cfg(test)]
#[test]
fn mtu_submission_handles_missing_families_and_partial_failure() {
    assert!(submit_mtu(|_| Ok(false)).is_err());
    assert!(submit_mtu(|family| Ok(family == AF_INET6)).is_ok());
    let mut calls = 0;
    let result = submit_mtu(|family| {
        calls += 1;
        if family == AF_INET {
            Ok(true)
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    });
    assert_eq!(calls, 2);
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
}

struct Devices(HDEVINFO);

impl Drop for Devices {
    fn drop(&mut self) {
        // SAFETY: this object owns the valid device information set.
        unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: this object owns the valid registry key.
        unsafe { RegCloseKey(self.0) };
    }
}

fn registry_string(key: &Key, name: &str) -> io::Result<String> {
    let name = wide(name);
    let mut buffer = [0u16; 128];
    let mut size = mem::size_of_val(&buffer) as u32;
    // SAFETY: the key, UTF-16 name, output buffer and size pointer are valid.
    status(unsafe {
        RegGetValueW(
            key.0,
            ptr::null(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    })?;
    decode_registry_string(&buffer, size)
}

fn decode_registry_string(buffer: &[u16], size: u32) -> io::Result<String> {
    if size < 2 || !size.is_multiple_of(2) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let units = buffer
        .get(..(size / 2) as usize)
        .ok_or(io::ErrorKind::InvalidData)?;
    let (last, text) = units.split_last().ok_or(io::ErrorKind::InvalidData)?;
    if *last != 0 || text.contains(&0) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    String::from_utf16(text).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn find_device(guid: &GUID, access: u32) -> io::Result<(Devices, SP_DEVINFO_DATA, Key)> {
    let wanted = guid_string(guid);
    // SAFETY: the class GUID is valid, optional arguments are null.
    let raw = unsafe {
        SetupDiGetClassDevsW(&NETWORK_CLASS, ptr::null(), ptr::null_mut(), DIGCF_PRESENT)
    };
    if raw == INVALID_HANDLE_VALUE as HDEVINFO {
        return Err(io::Error::last_os_error());
    }
    let devices = Devices(raw);
    for index in 0..u32::MAX {
        // SAFETY: structure is zero-initializable; cbSize is set below.
        let mut data: SP_DEVINFO_DATA = unsafe { mem::zeroed() };
        data.cbSize = mem::size_of::<SP_DEVINFO_DATA>() as u32;
        // SAFETY: devices owns a live set and data is writable.
        if unsafe { SetupDiEnumDeviceInfo(devices.0, index, &mut data) } == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NO_MORE_ITEMS as i32) {
                break;
            }
            return Err(error);
        }
        // Open read-only first; do not require write access on unrelated adapters.
        // SAFETY: data was returned from this live set.
        let raw = unsafe {
            SetupDiOpenDevRegKey(devices.0, &data, DICS_FLAG_GLOBAL, 0, DIREG_DRV, KEY_READ)
        };
        if raw == INVALID_HANDLE_VALUE {
            continue;
        }
        let key = Key(raw);
        let id = match registry_string(&key, "NetCfgInstanceId") {
            Ok(id) => id,
            Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => continue,
            Err(error) => return Err(error),
        };
        if !id.eq_ignore_ascii_case(&wanted) {
            continue;
        }
        if access == KEY_READ {
            return Ok((devices, data, key));
        }
        // SAFETY: same selected device and valid set, with requested access.
        let writable = unsafe {
            SetupDiOpenDevRegKey(devices.0, &data, DICS_FLAG_GLOBAL, 0, DIREG_DRV, access)
        };
        if writable == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let writable = Key(writable);
        if !registry_string(&writable, "NetCfgInstanceId")?.eq_ignore_ascii_case(&wanted) {
            return Err(io::ErrorKind::NotFound.into());
        }
        return Ok((devices, data, writable));
    }
    Err(io::ErrorKind::NotFound.into())
}

fn require_address_property(key: &Key) -> io::Result<()> {
    let path = wide("Ndi\\params\\NetworkAddress");
    let mut raw = ptr::null_mut();
    // SAFETY: live key, NUL-terminated subkey and writable output handle.
    let code = unsafe { RegOpenKeyExW(key.0, path.as_ptr(), 0, KEY_READ, &mut raw) };
    if code == ERROR_FILE_NOT_FOUND {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "driver does not advertise the NetworkAddress property",
        ));
    }
    status(code)?;
    drop(Key(raw));
    Ok(())
}

/// Stages a persistent address in a driver's advertised NetworkAddress
/// property. Does not restart the adapter or claim the new address is active.
/// Requires write access to the selected device's driver key.
pub fn configure_mac_address(luid: u64, mac: MacAddress) -> io::Result<()> {
    let value = configured_address(mac)?;
    let row = row(luid)?;
    decode(&row.PhysicalAddress, row.PhysicalAddressLength)?;
    let (_devices, _data, key) = find_device(&row.InterfaceGuid, KEY_READ | KEY_SET_VALUE)?;
    require_address_property(&key)?;
    let name = wide("NetworkAddress");
    // SAFETY: key and UTF-16 buffers are valid; byte count includes the NUL.
    status(unsafe {
        RegSetValueExW(
            key.0,
            name.as_ptr(),
            0,
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    })
}

/// Explicitly restarts the identified adapter through SetupAPI and verifies
/// its effective MAC. May temporarily disconnect traffic. The staged driver
/// configuration is retained on error; callers can restage the original value.
/// Drivers requiring a reboot, delayed re-enumeration or refusing the address
/// return an error rather than a false success.
pub fn restart_and_verify_mac_address(luid: u64, expected: MacAddress) -> io::Result<()> {
    configured_address(expected)?;
    let row = row(luid)?;
    let guid = row.InterfaceGuid;
    let (devices, data, key) = find_device(&guid, KEY_READ)?;
    require_address_property(&key)?;
    let expected_value = expected.to_string().replace(':', "");
    if !registry_string(&key, "NetworkAddress")?.eq_ignore_ascii_case(&expected_value) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "requested MAC is not staged for this adapter",
        ));
    }
    let params = SP_PROPCHANGE_PARAMS {
        ClassInstallHeader: SP_CLASSINSTALL_HEADER {
            cbSize: mem::size_of::<SP_CLASSINSTALL_HEADER>() as u32,
            InstallFunction: DIF_PROPERTYCHANGE,
        },
        StateChange: DICS_PROPCHANGE,
        Scope: DICS_FLAG_GLOBAL,
        HwProfile: 0,
    };
    // SAFETY: data belongs to devices; the params header and size match.
    if unsafe {
        SetupDiSetClassInstallParamsW(
            devices.0,
            &data,
            ptr::from_ref(&params).cast::<SP_CLASSINSTALL_HEADER>(),
            mem::size_of::<SP_PROPCHANGE_PARAMS>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: class-install parameters were set on this device.
    if unsafe { SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, devices.0, &data) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: structure is zero-initializable and cbSize is set below.
    let mut install: SP_DEVINSTALL_PARAMS_W = unsafe { mem::zeroed() };
    install.cbSize = mem::size_of::<SP_DEVINSTALL_PARAMS_W>() as u32;
    // SAFETY: device and output structure are valid.
    if unsafe { SetupDiGetDeviceInstallParamsW(devices.0, &data, &mut install) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if install.Flags & (DI_NEEDRESTART | DI_NEEDREBOOT) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "driver requires a system restart",
        ));
    }
    let mut current = NET_LUID_LH { Value: 0 };
    // SAFETY: GUID is stable across re-enumeration and current is writable.
    status(unsafe { ConvertInterfaceGuidToLuid(&guid, &mut current) })?;
    // SAFETY: successful conversion initialized Value.
    if mac_address(unsafe { current.Value })? != expected {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "driver did not apply the requested address",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carrier_state_decoding_keeps_unknown_distinct_from_disconnected() {
        assert_eq!(
            decode_carrier_state(MEDIA_CONNECT_STATE_CONNECTED),
            Some(true)
        );
        assert_eq!(
            decode_carrier_state(MEDIA_CONNECT_STATE_DISCONNECTED),
            Some(false)
        );
        assert_eq!(decode_carrier_state(MEDIA_CONNECT_STATE_UNKNOWN), None);
        assert_eq!(decode_carrier_state(i32::MAX), None);
    }

    #[test]
    fn registry_strings_respect_reported_byte_count() {
        let buffer = [65, 66, 0, 0];
        assert_eq!(decode_registry_string(&buffer, 6).unwrap(), "AB");
        for size in [0, 1, 2, 3, 4, 5, 7, 8, 10, u32::MAX] {
            assert!(decode_registry_string(&buffer, size).is_err());
        }
        assert!(decode_registry_string(&[0xd800, 0], 4).is_err());
        assert_eq!(decode_registry_string(&[0], 2).unwrap(), "");
    }

    #[test]
    fn guid_format_matches_adapter_registry_identity() {
        assert_eq!(
            guid_string(&NETWORK_CLASS),
            "{4d36e972-e325-11ce-bfc1-08002be10318}"
        );
    }

    #[test]
    fn address_encoding_is_exact_and_validates_unicast() {
        let mac = MacAddress::new([2, 0x80, 0xff, 0, 0x42, 0x99]);
        assert_eq!(configured_address(mac).unwrap(), wide("0280ff004299"));
        assert!(configured_address(MacAddress::new([0; 6])).is_err());
        assert!(configured_address(MacAddress::new([0xff; 6])).is_err());
        assert_eq!(decode(&mac.octets(), 6).unwrap(), mac);
        assert!(decode(&[0; 32], 0).is_err());
        assert_eq!(mac_from_physical_address(&[0; 5], 6), None);
        assert_eq!(mac_from_physical_address(&[0; 32], 8), None);
        assert_eq!(
            mac_from_physical_address(&[0; 32], 6),
            Some(MacAddress::new([0; 6]))
        );
    }

    #[test]
    #[ignore = "requires an explicitly provisioned disposable Ethernet adapter and admin rights"]
    fn real_mac_round_trip() {
        let luid: u64 = std::env::var("LATTICE_TEST_MAC_LUID")
            .expect("disposable adapter LUID required")
            .parse()
            .expect("decimal LUID required");
        let before = mac_address(luid).unwrap();
        let mut octets = [2, 0x4c, 0x41, 0x54, 0, 1];
        if before.octets() == octets {
            octets[5] = 2;
        }
        let target = MacAddress::new(octets);
        let guid = row(luid).unwrap().InterfaceGuid;
        configure_mac_address(luid, target).unwrap();
        restart_and_verify_mac_address(luid, target).unwrap();
        let mut current = NET_LUID_LH { Value: 0 };
        // SAFETY: the stable adapter GUID and writable result remain live.
        status(unsafe { ConvertInterfaceGuidToLuid(&guid, &mut current) }).unwrap();
        // SAFETY: successful conversion initialized Value.
        let current = unsafe { current.Value };
        assert_eq!(mac_address(current).unwrap(), target);
        configure_mac_address(current, before).unwrap();
        restart_and_verify_mac_address(current, before).unwrap();
    }

    #[test]
    fn link_control_reads_native_loopback_by_luid() {
        use crate::NativeCapabilities;
        use link_lattice_platform::LinkControl;
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_TABLE2,
        };

        struct InterfaceTable(*mut MIB_IF_TABLE2);
        impl Drop for InterfaceTable {
            fn drop(&mut self) {
                // SAFETY: the successful GetIfTable2 call owns this table.
                unsafe { FreeMibTable(self.0.cast()) };
            }
        }

        let mut table = ptr::null_mut();
        // SAFETY: the output pointer is writable for the native call.
        status(unsafe { GetIfTable2(&mut table) }).unwrap();
        assert!(!table.is_null(), "GetIfTable2 returned no interface table");
        let table = InterfaceTable(table);
        // SAFETY: GetIfTable2 allocates NumEntries initialized rows after the
        // aligned Table field. The pointer and resulting borrow stay live
        // until InterfaceTable is dropped.
        let rows = unsafe {
            std::slice::from_raw_parts(
                ptr::addr_of!((*table.0).Table).cast::<MIB_IF_ROW2>(),
                (*table.0).NumEntries as usize,
            )
        };
        let row = rows
            .iter()
            .find(|row| row.Type == IF_TYPE_SOFTWARE_LOOPBACK)
            .expect("software loopback from IP Helper");
        // SAFETY: this is an initialized NET_LUID supplied by the OS.
        let luid = unsafe { row.InterfaceLuid.Value };
        assert_ne!(luid, 0);
        assert!(row.Mtu > 0);

        let mut backend = NativeCapabilities;
        assert_eq!(LinkControl::mtu(&mut backend, &luid).unwrap(), row.Mtu);
        assert_eq!(
            LinkControl::admin_up(&mut backend, &luid).unwrap(),
            row.AdminStatus as u32 == MIB_IF_ADMIN_STATUS_UP,
        );
        assert_eq!(
            LinkControl::carrier_up(&mut backend, &luid).unwrap(),
            decode_carrier_state(row.MediaConnectState),
        );
        match mac_from_physical_address(&row.PhysicalAddress, row.PhysicalAddressLength) {
            Some(expected) => {
                assert_eq!(
                    LinkControl::mac_address(&mut backend, &luid).unwrap(),
                    expected
                )
            }
            None => assert_eq!(
                LinkControl::mac_address(&mut backend, &luid)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::Unsupported,
            ),
        }
    }

    #[test]
    fn link_control_rejects_zero_luid_without_an_os_call() {
        use crate::NativeCapabilities;
        use link_lattice_platform::LinkControl;

        let mut backend = NativeCapabilities;
        let errors = [
            LinkControl::mac_address(&mut backend, &0).unwrap_err(),
            LinkControl::mtu(&mut backend, &0).unwrap_err(),
            LinkControl::admin_up(&mut backend, &0).unwrap_err(),
            LinkControl::carrier_up(&mut backend, &0).unwrap_err(),
        ];
        for error in errors {
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
    }
}
