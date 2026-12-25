use anyhow::{ensure, Context, Result};
use serialport::{SerialPort, SerialPortType};
use std::time::Duration;
use vunmix_core::wire::{Packet, Parser};
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    pub name: String,
    pub serial: String,
    pub known: bool,
}
pub fn ports() -> Vec<Port> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let (known, serial) = match p.port_type {
                SerialPortType::UsbPort(u) => (
                    u.vid == 0x303a && matches!(u.pid, 0x1001 | 0x4001),
                    u.serial_number.unwrap_or_default(),
                ),
                _ => (false, String::new()),
            };
            Port {
                name: p.port_name,
                serial,
                known,
            }
        })
        .collect()
}
pub fn resolve(all: &[Port], prefer: &str, serial: &str) -> Option<Port> {
    if all.is_empty() && serial.is_empty() && !prefer.is_empty() {
        return Some(Port {
            name: prefer.into(),
            serial: String::new(),
            known: false,
        });
    }
    if !serial.is_empty() {
        let mut matched = all.iter().filter(|p| p.serial == serial && p.known);
        if let (Some(p), None) = (matched.next(), matched.next()) {
            return Some(p.clone());
        }
        return all
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(prefer) && p.serial == serial)
            .cloned();
    }
    // A stale COM number may now belong to a completely different peripheral.
    let preferred = all.iter().find(|p| p.name.eq_ignore_ascii_case(prefer));
    if let Some(p) = preferred.filter(|p| p.known) {
        return Some(p.clone());
    }
    let mut matching = all.iter().filter(|p| p.known);
    match (matching.next(), matching.next()) {
        (Some(p), None) => Some(p.clone()),
        (None, None) => preferred.cloned(),
        _ => None,
    }
}
// Windows device locations are only a reconnect hint, never a flash identity.
pub fn location(port: &Port) -> Option<String> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    if !port.known {
        return None;
    }
    let usb = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Enum\USB")
        .ok()?;
    for name in usb
        .enum_keys()
        .flatten()
        .filter(|n| n.to_uppercase().starts_with("VID_303A&PID_"))
    {
        let Ok(group) = usb.open_subkey(name) else {
            continue;
        };
        for id in group.enum_keys().flatten() {
            let Ok(instance) = group.open_subkey(id) else {
                continue;
            };
            let Ok(params) = instance.open_subkey("Device Parameters") else {
                continue;
            };
            if params
                .get_value::<String, _>("PortName")
                .is_ok_and(|n| n.eq_ignore_ascii_case(&port.name))
            {
                return instance
                    .get_value::<String, _>("LocationInformation")
                    .ok()
                    .filter(|n| !n.is_empty());
            }
        }
    }
    None
}
pub struct Usb {
    pub port: Port,
    handle: Box<dyn SerialPort>,
    parser: Parser,
}
impl Usb {
    pub fn connect(prefer: &str, serial: &str, location_hint: &str) -> Result<Self> {
        let list = ports();
        let hinted = if serial.is_empty()
            && !location_hint.is_empty()
            && !list
                .iter()
                .any(|p| p.known && p.name.eq_ignore_ascii_case(prefer))
        {
            let mut candidates = list.iter().filter(|p| {
                p.known && p.serial.is_empty() && location(p).as_deref() == Some(location_hint)
            });
            match (candidates.next(), candidates.next()) {
                (Some(p), None) => Some(p.clone()),
                _ => None,
            }
        } else {
            None
        };
        let port = hinted
            .or_else(|| resolve(&list, prefer, serial))
            .context("Waiting for VuNMix · check USB or choose COM")?;
        let mut handle = serialport::new(&port.name, 115200)
            .timeout(Duration::from_millis(120))
            .open()?;
        let _ = handle.write_data_terminal_ready(false);
        let _ = handle.write_request_to_send(false);
        std::thread::sleep(Duration::from_millis(300));
        handle.clear(serialport::ClearBuffer::All)?;
        Ok(Self {
            port,
            handle,
            parser: Parser::default(),
        })
    }
    pub fn stats(&self) -> String {
        format!(
            "RX {} bytes · CRC errors {} · invalid frames {}",
            self.parser.3, self.parser.1, self.parser.2
        )
    }
    pub fn send(&mut self, p: Packet) -> Result<()> {
        self.handle.write_all(&p.encode()?)?;
        Ok(())
    }
    pub fn poll(&mut self) -> Result<Vec<Packet>> {
        let n = self.handle.bytes_to_read()?.min(2048) as usize;
        if n == 0 {
            return Ok(vec![]);
        }
        let mut buf = [0; 2048];
        let n = self.handle.read(&mut buf[..n])?;
        ensure!(n > 0, "Serial link closed");
        Ok(self.parser.feed(&buf[..n]))
    }
}
#[test]
fn identity_first() {
    let a = Port {
        name: "COM3".into(),
        serial: "a".into(),
        known: true,
    };
    let b = Port {
        name: "COM6".into(),
        serial: "b".into(),
        known: true,
    };
    let ports = [a.clone(), b.clone()];
    assert_eq!(resolve(&ports, "", ""), None);
    assert_eq!(resolve(&ports, "COM3", "b"), Some(b));
    assert_eq!(resolve(&ports, "COM3", "gone"), None);
    assert_eq!(resolve(&ports, "COM3", ""), Some(a))
}

#[test]
fn stale_port_does_not_override_usb_identity() {
    let old = Port {
        name: "COM3".into(),
        serial: String::new(),
        known: false,
    };
    let new = Port {
        name: "COM5".into(),
        serial: "a".into(),
        known: true,
    };
    let other = Port {
        name: "COM7".into(),
        serial: "b".into(),
        known: true,
    };
    let list = [old.clone(), new.clone(), other];
    assert_eq!(resolve(&list, "COM3", ""), None);
    assert_eq!(resolve(&list[..2], "COM3", ""), Some(new));
    assert_eq!(resolve(&list[..1], "com3", ""), Some(old));
    assert_eq!(resolve(&list[..1], "COM3", "gone"), None);
}

#[test]
fn manual_port_is_handshake_only_when_enumeration_fails() {
    let p = resolve(&[], "COM17", "").unwrap();
    assert!(!p.known && p.name == "COM17");
    assert!(resolve(&[], "COM17", "remembered").is_none());
}
