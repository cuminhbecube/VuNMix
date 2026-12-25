use anyhow::{ensure, Result};
pub const TEST: u8 = 1;
pub const OK: u8 = 2;
pub const SETTINGS: u8 = 3;
pub const INFO: u8 = 4;
pub const CURRENT: u8 = 5;
pub const ALTERNATE: u8 = 6;
pub const PREV: u8 = 7;
pub const NEXT: u8 = 8;
pub const VOLUME: u8 = 9;
pub const VOLUME_ALT: u8 = 10;
pub const STATES: u8 = 13;
pub const DEBUG: u8 = 14;
pub const SLEEP: u8 = 15;
pub const TIME: u8 = 16;
pub const METER: u8 = 17;
pub const ICON: u8 = 18;
pub const CHUNK: u8 = 19;
pub const STATS: u8 = 20;
pub const MEDIA: u8 = 21;
pub const CONTROL: u8 = 22;
pub const THEME: u8 = 23;
pub const EXT: u8 = 24;
pub const LED: u8 = 25;
#[derive(Debug, PartialEq, Clone)]
pub struct Packet(pub u8, pub Vec<u8>);
pub fn crc(data: &[u8]) -> u16 {
    data.iter().fold(0xffff, |mut crc, b| {
        crc ^= (*b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            }
        }
        crc
    })
}
impl Packet {
    pub fn encode(&self) -> Result<Vec<u8>> {
        ensure!(
            (1..=25).contains(&self.0) && self.1.len() <= 64,
            "Invalid USB frame"
        );
        let mut bytes = vec![165, 90, self.0, self.1.len() as u8];
        bytes.extend(&self.1);
        bytes.extend(crc(&bytes[2..]).to_le_bytes());
        Ok(bytes)
    }
}
#[derive(Default)]
pub struct Parser(Vec<u8>, pub u64, pub u64, pub u64);
impl Parser {
    pub fn feed(&mut self, data: &[u8]) -> Vec<Packet> {
        self.3 += data.len() as u64;
        let b = &mut self.0;
        b.extend(data);
        let mut out = vec![];
        while b.len() >= 2 {
            let Some(i) = b.windows(2).position(|w| w == [165, 90]) else {
                let tail = b.last() == Some(&165);
                b.clear();
                if tail {
                    b.push(165)
                }
                break;
            };
            b.drain(..i);
            if b.len() < 4 {
                break;
            }
            let n = b[3] as usize;
            if n > 64 || !(1..=25).contains(&b[2]) {
                self.2 += 1;
                b.remove(0);
                continue;
            }
            if b.len() < 6 + n {
                break;
            }
            if b[4 + n..6 + n] != crc(&b[2..4 + n]).to_le_bytes() {
                self.1 += 1;
                b.remove(0);
                continue;
            }
            out.push(Packet(b[2], b[4..4 + n].to_vec()));
            b.drain(..6 + n);
        }
        out
    }
}
pub fn put_text(b: &mut [u8], text: &str) {
    b.fill(0);
    let mut end = text.len().min(b.len().saturating_sub(1));
    while !text.is_char_boundary(end) {
        end -= 1
    }
    b[..end].copy_from_slice(&text.as_bytes()[..end]);
}
pub fn media(playing: bool, pos: u16, duration: u16, title: &str, artist: &str) -> Packet {
    let mut b = vec![playing as u8];
    b.extend(pos.to_le_bytes());
    b.extend(duration.to_le_bytes());
    b.resize(61, 0);
    put_text(&mut b[5..37], title);
    put_text(&mut b[37..], artist);
    Packet(MEDIA, b)
}
pub fn icon(id: u8, data: &[u8]) -> Vec<Packet> {
    if id == 0 || data.len() != 512 {
        return vec![];
    }
    let mut out = vec![Packet(ICON, vec![id, 16, 16, 0, 2])];
    for (n, c) in data.chunks(60).enumerate() {
        let mut b = vec![id, n as u8, c.len() as u8];
        b.extend(c);
        b.resize(63, 0);
        out.push(Packet(CHUNK, b))
    }
    out
}
pub fn greeting(b: &[u8]) -> Option<[u32; 3]> {
    let (v, p) = std::str::from_utf8(b)
        .ok()?
        .trim_end_matches('\0')
        .trim()
        .rsplit_once(";P=")?;
    if p.parse::<u8>().ok()? != crate::PROTOCOL {
        return None;
    }
    crate::version(v)
}
#[derive(Default)]
pub struct Theme {
    pub status: String,
    pub confirmed: Option<u8>,
    cmd: u8,
    seq: u16,
    desired: Option<u8>,
    op: u8,
    remaining: u8,
    deadline: u64,
}
impl Theme {
    pub fn sync(&mut self, fw: [u32; 3], desired: Option<u8>) {
        self.cmd = if fw >= [0, 5, 1] { EXT } else { THEME };
        self.desired = desired;
        self.confirmed = None;
        self.start(0);
        if fw < [0, 5, 0] {
            self.finish("Device themes require 0.5.0+")
        }
    }
    fn start(&mut self, op: u8) {
        self.op = op;
        self.seq = self.seq.wrapping_add(1).max(1);
        self.remaining = 3;
        self.deadline = 0;
        self.status = if op == 0 {
            "Checking device…"
        } else {
            "Saved on PC · applying…"
        }
        .into()
    }
    fn finish(&mut self, s: &str) {
        self.status = s.into();
        self.remaining = 0
    }
    pub fn poll(&mut self, ms: u64) -> Option<Packet> {
        if self.remaining == 0 || ms < self.deadline {
            return None;
        }
        if self.remaining == 1 {
            self.finish("Device timed out · retry");
            return None;
        }
        self.remaining -= 1;
        self.deadline = ms + 900;
        let mut b = vec![self.op, if self.op == 1 { self.desired? } else { 0 }];
        b.extend(self.seq.to_le_bytes());
        Some(Packet(self.cmd, b))
    }
    pub fn ack(&mut self, cmd: u8, b: &[u8]) {
        if self.remaining == 0 || cmd != self.cmd {
            return;
        }
        let mask = match (cmd, b) {
            (EXT, [_, _, _, _, lo, hi, 2]) => u16::from_le_bytes([*lo, *hi]),
            (THEME, [_, _, _, _, m, 1]) => *m as u16,
            _ => return,
        };
        if u16::from_le_bytes([b[0], b[1]]) != self.seq || b[2] == 4 {
            return;
        }
        if b[2] > 1 || b[3] >= 16 || mask & (1 << b[3]) == 0 {
            return self.finish("Unsupported or rejected");
        }
        self.confirmed = Some(b[3]);
        if let Some(d) = self.desired {
            if d >= 16 || mask & (1 << d) == 0 {
                return self.finish("Theme unavailable on this firmware");
            }
            if b[3] != d {
                if self.op == 0 {
                    self.start(1)
                } else {
                    self.finish("Inconsistent device reply")
                }
                return;
            }
        }
        self.finish(if b[2] == 1 {
            "Saved · applies after wake"
        } else {
            "Confirmed on device"
        })
    }
}
