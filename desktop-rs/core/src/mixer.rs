use crate::wire::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default, Debug, Clone)]
pub struct Row {
    pub key: String,
    pub name: String,
    pub kind: u8,
    pub pid: u32,
    pub id: u8,
    pub volume: u8,
    pub muted: bool,
    pub default: bool,
    pub peak: [f32; 2],
    pub image: Option<Arc<Vec<u8>>>,
}
impl Row {
    pub fn level(&self) -> [u8; 2] {
        [
            self.id | (self.default as u8) << 7,
            self.volume.min(100) | (self.muted as u8) << 7,
        ]
    }
    pub fn session(&self) -> Vec<u8> {
        let mut b = vec![0; 30];
        put_text(&mut b, &self.name);
        b.extend(self.level());
        b
    }
    pub fn strength(&self) -> f32 {
        self.peak[0].max(self.peak[1])
    }
}
#[derive(Default)]
pub struct Ids {
    values: HashMap<String, u8>,
    next: u8,
}
impl Ids {
    // Never recycle a live ID. Preserve old identities until the 7-bit namespace fills.
    pub fn assign(&mut self, rows: &mut [Row]) {
        if self.values.len()
            + rows
                .iter()
                .filter(|r| !self.values.contains_key(&r.key))
                .count()
            > 127
        {
            self.values
                .retain(|key, _| rows.iter().any(|r| &r.key == key))
        }
        for r in rows {
            if let Some(id) = self.values.get(&r.key) {
                r.id = *id;
                continue;
            }
            r.id = 0;
            for _ in 0..127 {
                self.next = self.next % 127 + 1;
                if !self.values.values().any(|x| *x == self.next) {
                    r.id = self.next;
                    self.values.insert(r.key.clone(), self.next);
                    break;
                }
            }
        }
    }
}
pub fn smooth(shown: u8, p: f32) -> u8 {
    let n = if p <= 0.001 {
        0
    } else {
        (((20. * p.min(1.).log10() + 60.) / 60.).powi(2) * 100.).round() as u8
    };
    n.clamp(shown.saturating_sub(5), shown.saturating_add(18))
}
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Level(String, Option<u8>, Option<bool>),
    Default(String),
    LevelAndDefault(String, u8, bool),
    Route(String, String),
}
#[derive(Debug, Default, Clone)]
pub struct Selection {
    pub mode: u8,
    pub index: usize,
    pub states: [u8; 6],
    pub current: Option<String>,
    pub alt: Option<String>,
    slots: [(u8, String); 2],
    levels: [[u8; 2]; 2],
    shown: [u8; 2],
}
impl Selection {
    pub fn begin() -> Self {
        Self {
            mode: 1,
            states: [0, 1, 1, 0, 0, 0],
            ..Self::default()
        }
    }
    pub fn source<'a>(&self, rows: &'a [Row], i: usize) -> Option<&'a Row> {
        let key = if i == 0 {
            self.current.as_ref()?
        } else if i == 1 && self.mode == 4 {
            self.alt.as_ref()?
        } else {
            return None;
        };
        let mut found = rows
            .iter()
            .filter(|r| r.kind == self.mode.min(3) && r.key == *key && r.id > 0);
        let r = found.next()?;
        if found.next().is_none() && (r.id, &r.name) == (self.slots[i].0, &self.slots[i].1) {
            Some(r)
        } else {
            None
        }
    }
    pub fn sync(&mut self, rows: &[Row], nav: Option<(u8, usize)>, initial: bool) -> Vec<Packet> {
        let mut prefer = initial;
        if let Some((mode, n)) = nav {
            if !(1..=5).contains(&mode) {
                return vec![];
            }
            if self.mode != mode {
                prefer = true;
                self.alt = None
            }
            self.mode = mode;
            self.index = n;
            self.current = None
        }
        let mut info = vec![self.mode, 0];
        for k in 1..=3 {
            info.push(
                rows.iter()
                    .filter(|r| r.kind == k && r.id > 0)
                    .count()
                    .clamp(1, 127) as u8,
            )
        }
        let items: Vec<_> = rows
            .iter()
            .filter(|r| self.mode != 5 && r.kind == self.mode.min(3) && r.id > 0)
            .collect();
        let mut packets = vec![];
        let mut idx = items
            .iter()
            .position(|r| Some(&r.key) == self.current.as_ref())
            .unwrap_or(self.index);
        if prefer && self.mode <= 2 {
            idx = items.iter().position(|r| r.default).unwrap_or(0)
        }
        self.index = idx.min(items.len().saturating_sub(1));
        info[1] = self.index as u8;
        if nav.is_none() || prefer || idx != self.index {
            packets.push(Packet(INFO, info))
        }
        if initial {
            packets.push(Packet(STATES, self.states.to_vec()))
        }
        let old = self.current.clone();
        self.current = items.get(self.index).map(|r| r.key.clone());
        if self.current != old {
            self.shown = [0; 2]
        }
        self.slots[0] = (0, String::new());
        if let Some(r) = items.get(self.index) {
            self.slots[0] = (r.id, r.name.clone());
            self.levels[0] = r.level();
            packets.push(Packet(CURRENT, r.session()));
            if items.len() > 1 {
                packets.push(Packet(
                    PREV,
                    items[(self.index + items.len() - 1) % items.len()].session(),
                ));
                packets.push(Packet(
                    NEXT,
                    items[(self.index + 1) % items.len()].session(),
                ))
            }
        } else if self.mode != 5 {
            packets.push(Packet(
                CURRENT,
                Row {
                    name: "No sessions".into(),
                    ..Row::default()
                }
                .session(),
            ))
        }
        if self.alt.is_some() && self.source(rows, 1).is_none() {
            self.alt = None;
            packets.push(Packet(ALTERNATE, vec![0; 32]))
        }
        packets
    }
    pub fn alternate(&mut self, rows: &[Row], b: &[u8]) {
        if self.mode != 4 || b.len() != 32 {
            return;
        }
        self.alt = None;
        self.slots[1] = (0, String::new());
        if let Some(r) = rows.iter().find(|r| {
            r.kind == 3 && r.id != 0 && r.id == b[30] & 127 && r.session()[..30] == b[..30]
        }) {
            self.alt = Some(r.key.clone());
            self.slots[1] = (r.id, r.name.clone());
            self.levels[1] = r.level();
            self.shown[1] = 0
        }
    }
    pub fn intent(&mut self, rows: &[Row], cmd: u8, b: &[u8]) -> Option<Action> {
        if b.len() != 2 || !matches!(cmd, VOLUME | VOLUME_ALT) || (b[1] & 127) > 100 {
            return None;
        }
        let i = (cmd - VOLUME) as usize;
        let r = self.source(rows, i)?;
        if b[0] & 127 != r.id {
            return None;
        }
        if self.mode < 3 && b[0] & 128 != 0 && !r.default {
            return Some(Action::LevelAndDefault(
                r.key.clone(),
                b[1] & 127,
                b[1] & 128 != 0,
            ));
        }
        self.levels[i] = [b[0], b[1]];
        Some(Action::Level(
            r.key.clone(),
            Some(b[1] & 127),
            Some(b[1] & 128 != 0),
        ))
    }
    pub fn changes(&mut self, rows: &[Row]) -> Vec<Packet> {
        let mut pkt = vec![];
        for i in 0..2 {
            if let Some(r) = self.source(rows, i) {
                if self.levels[i] != r.level() {
                    self.levels[i] = r.level();
                    pkt.push(Packet(VOLUME + i as u8, r.level().to_vec()))
                }
            }
        }
        pkt
    }
    pub fn meter(&mut self, rows: &[Row]) -> Packet {
        let mut v = self.source(rows, 0).map(|r| r.peak).unwrap_or_default();
        if self.mode == 4 {
            v = [
                v[0].max(v[1]),
                self.source(rows, 1).map(Row::strength).unwrap_or_default(),
            ]
        }
        for (shown, p) in self.shown.iter_mut().zip(v) {
            *shown = smooth(*shown, p)
        }
        Packet(METER, self.shown.to_vec())
    }
}
