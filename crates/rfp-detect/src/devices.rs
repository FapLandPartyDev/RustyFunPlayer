//! Finds USB serial devices, such as an OSR2, SR6 or SSR1 on its board's USB
//! port, so RustyFunPlayer can offer to play on them as TCode devices. The
//! detector never opens a port: opening one resets many boards, such as a 3D
//! printer's while it prints. The serial output asks the device about itself
//! once the user connects it.

use std::{os::unix::fs::MetadataExt, path::Path};

#[cfg(target_os = "linux")]
use rfp_adapters::inputs::usb_gadget;
use rfp_adapters::{
    outputs::serial::{self, SerialDevice, SerialPortType},
    sources::funlink::{self, Announcement, Service, TCODE_SERIAL_PROTOCOL},
};
use serde_json::json;

use crate::offers;

/// The announcement extension that names the device as a serial output
/// saves it.
pub const EXTENSION: &str = "org.rustyfunplayer.serial";

/// The announcements of the USB serial devices plugged in now.
pub fn scan() -> Vec<Announcement> {
    serial::discover()
        .unwrap_or_default()
        .iter()
        .filter_map(announcement)
        .collect()
}

fn announcement(device: &SerialDevice) -> Option<Announcement> {
    let SerialPortType::UsbPort(usb) = &device.kind else {
        return None;
    };
    // RustyFunPlayer's own virtual device for other programs.
    #[cfg(target_os = "linux")]
    if usb.manufacturer.as_deref().map(str::trim) == Some(usb_gadget::MANUFACTURER) {
        return None;
    }
    let device_id = device.device_id();
    let node = device.path.file_name()?.to_string_lossy();
    let product = usb
        .product
        .as_deref()
        .or(usb.manufacturer.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("USB serial device");
    let endpoint = funlink::path_endpoint(
        "serial",
        device.stable_path.as_deref().unwrap_or(&device.path),
    )?;
    let mut ext = serde_json::Map::new();
    ext.insert(EXTENSION.into(), json!({ "device_id": device_id }));
    Some(Announcement {
        id: funlink::hashed_id("serial", device_id.as_bytes()),
        session: session(&device.path),
        name: offers::display_name(&format!("{product} ({node})"), "USB serial device"),
        version: None,
        icon: None,
        services: vec![Service {
            protocol: TCODE_SERIAL_PROTOCOL.into(),
            endpoint,
            features: Vec::new(),
        }],
        ext,
    })
}

/// One session per plug: the device node is made anew each time.
fn session(path: &Path) -> String {
    let made = std::fs::metadata(path).map_or(0, |meta| {
        u64::try_from(meta.ctime()).unwrap_or(0) << 20
            | u64::try_from(meta.ctime_nsec() >> 10).unwrap_or(0)
    });
    format!("usb{made:016x}")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rfp_adapters::outputs::serial::UsbPortInfo;

    use super::*;

    fn device(manufacturer: &str, serial_number: Option<&str>) -> SerialDevice {
        SerialDevice {
            path: PathBuf::from("/dev/ttyUSB0"),
            stable_path: serial_number
                .is_none()
                .then(|| PathBuf::from("/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0")),
            kind: SerialPortType::UsbPort(UsbPortInfo {
                vid: 0x1a86,
                pid: 0x7523,
                serial_number: serial_number.map(str::to_owned),
                manufacturer: Some(manufacturer.into()),
                product: Some("USB Serial".into()),
            }),
        }
    }

    #[test]
    fn usb_devices_are_offered_by_the_id_their_output_saves() -> Result<(), &'static str> {
        let offered = announcement(&device("QinHeng", None)).ok_or("announcement")?;
        assert_eq!(offered.validate(), Ok(()));
        assert_eq!(offered.name, "USB Serial (ttyUSB0)");
        assert_eq!(
            funlink::endpoint_path(&offered.services[0].endpoint),
            Some(PathBuf::from(
                "/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0"
            ))
        );
        assert_eq!(
            offered.ext[EXTENSION]["device_id"],
            "/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0"
        );
        let numbered = announcement(&device("QinHeng", Some("A1"))).ok_or("numbered")?;
        assert_eq!(numbered.ext[EXTENSION]["device_id"], "USB 1a86:7523 / A1");
        assert_ne!(numbered.id, offered.id);
        Ok(())
    }

    #[test]
    fn our_own_device_and_other_ports_are_not_offered() {
        #[cfg(target_os = "linux")]
        assert_eq!(announcement(&device(usb_gadget::MANUFACTURER, None)), None);
        let builtin = SerialDevice {
            path: PathBuf::from("/dev/ttyS0"),
            stable_path: None,
            kind: SerialPortType::Unknown,
        };
        assert_eq!(announcement(&builtin), None);
    }
}
