use crate::{
    config::{atomic, Store},
    mixer::{Action, Row},
};
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::HashMap;
pub const PROFILES: &str = include_str!("../profiles.json");
pub const RULES: &str = r#"{"version":1,"routing_enabled":true,"ducking_enabled":true,"routing_rules":[],"ducking_rules":[],"recovery":{}}"#;
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn norm(s: &str) -> String {
    s.trim().to_lowercase().trim_end_matches(".exe").to_owned()
}
pub fn matches(name: &str, pattern: &str) -> bool {
    let n = norm(name);
    let p = norm(pattern);
    if n.is_empty() || p.is_empty() {
        return false;
    }
    if p.contains(['*', '?', '[']) {
        return glob::Pattern::new(&p).is_ok_and(|g| g.matches(&n));
    }
    p.contains(&n) || n.contains(&p)
}
fn any(v: &Value, n: &str) -> bool {
    v.as_str().is_some_and(|s| matches(n, s))
        || list(v).iter().any(|x| matches(n, x.as_str().unwrap_or("")))
}
pub fn context(
    p: &Value,
    focus: &str,
    running: &[String],
    live: bool,
    mode: Option<u8>,
) -> Option<String> {
    let mut best = None;
    let mut score = 0;
    for (name, profile) in p["profiles"].as_object()? {
        let t = &profile["triggers"];
        if let Some(id) = mode {
            if p["hardware_mode_switch_enabled"] == true
                && list(&t["hardware_modes"]).iter().any(|n| n == id)
            {
                return Some(name.clone());
            }
            continue;
        }
        if p["auto_switch_enabled"] != true {
            return None;
        }
        let n = if live && t["obs_streaming"] == true {
            3
        } else if any(&t["focused_apps"], focus) {
            2
        } else if running.iter().any(|a| {
            list(&t["running_apps"])
                .iter()
                .any(|pat| norm(pat.as_str().unwrap_or("")) == norm(a))
        }) {
            1
        } else {
            0
        };
        if n > score {
            score = n;
            best = Some(name.clone())
        }
    }
    best
}
pub fn profile(p: &Value, rows: &[Row]) -> Vec<Action> {
    let mut actions = vec![];
    for r in rows {
        let v = match r.kind {
            1 if r.default => p.get("output").or_else(|| p.get("master_volume")),
            2 if r.default => p.get("mic").or_else(|| p.get("mic_volume")),
            3 => p["apps"]
                .as_object()
                .and_then(|o| o.iter().find(|(k, _)| matches(&r.name, k)).map(|(_, v)| v)),
            _ => None,
        };
        if let Some(v) = v {
            let level = v
                .as_u64()
                .or_else(|| v["volume"].as_u64())
                .map(|n| n.min(100) as u8);
            let muted = v["muted"].as_bool();
            if level.is_some() || muted.is_some() {
                actions.push(Action::Level(r.key.clone(), level, muted))
            }
        }
    }
    actions
}
pub fn capture(rows: &[Row]) -> Value {
    let mut p = json!({"apps":{},"triggers":{}});
    for r in rows {
        let level = json!({"volume":r.volume,"muted":r.muted});
        match r.kind {
            1 if r.default => p["output"] = level,
            2 if r.default => p["mic"] = level,
            3 => p["apps"][norm(&r.name)] = level,
            _ => (),
        }
    }
    p
}
pub fn routes(cfg: &Value, rows: &[Row]) -> Vec<Action> {
    let mut v = vec![];
    if cfg["routing_enabled"] != true {
        return v;
    }
    for r in rows.iter().filter(|r| r.kind == 3 && r.pid != 0) {
        for rule in list(&cfg["routing_rules"]) {
            if rule["enabled"] == false || !any(&rule["app_pattern"], &r.name) {
                continue;
            }
            let mut outputs = rows
                .iter()
                .filter(|e| e.kind == 1 && any(&rule["device_pattern"], &e.name));
            if let (Some(out), None) = (outputs.next(), outputs.next()) {
                v.push(Action::Route(r.key.clone(), out.key.clone()));
                break;
            }
        }
    }
    v
}
struct Fade {
    base: u8,
    from: u8,
    target: u8,
    started: u64,
    last: u8,
    release: u64,
}
#[derive(Default)]
pub struct Duck {
    state: HashMap<String, Fade>,
    missing: HashMap<String, u64>,
}
impl Duck {
    pub fn confirm(
        &mut self,
        rules: &mut Value,
        store: &Store,
        results: &[(String, Option<u8>)],
    ) -> Result<()> {
        let mut next = rules.clone();
        for (key, value) in results {
            let Some(record) = next["recovery"].get_mut(key).and_then(Value::as_object_mut) else {
                continue;
            };
            if record.remove("pending_volume").is_none() {
                continue;
            }
            if let Some(vol) = value {
                record.insert("last_applied_volume".into(), json!(vol));
                if let Some(st) = self.state.get_mut(key) {
                    st.last = *vol
                }
            }
        }
        if next != *rules {
            atomic(&store.path("audio_automation.json"), &next)?;
            *rules = next;
        }
        Ok(())
    }
    pub fn update(
        &mut self,
        rows: &[Row],
        rules: &mut Value,
        now: u64,
        store: &Store,
        stop: bool,
    ) -> Result<Vec<Action>> {
        let mut commands = vec![];
        let mut journal = rules["recovery"].as_object().cloned().unwrap_or_default();
        self.missing
            .retain(|k, _| journal.contains_key(k) && !rows.iter().any(|r| &r.key == k));
        for key in journal
            .keys()
            .filter(|k| !rows.iter().any(|r| &r.key == *k))
        {
            self.missing.entry(key.clone()).or_insert(now);
        }
        let mut missing: Vec<_> = self.missing.iter().map(|(k, t)| (*t, k.clone())).collect();
        missing.sort_unstable();
        let excess = missing.len().saturating_sub(256);
        for (index, (since, key)) in missing.into_iter().enumerate() {
            if index < excess || now.saturating_sub(since) >= 30000 {
                journal.remove(&key);
                self.missing.remove(&key);
            }
        }
        self.state.retain(|k, _| rows.iter().any(|r| r.key == *k));
        for r in rows.iter().filter(|r| r.kind == 3) {
            if !self.state.contains_key(&r.key) {
                if let Some(old) = journal.get(&r.key) {
                    if old["last_applied_volume"] == r.volume || old["pending_volume"] == r.volume {
                        if let Some(v) = old["baseline_volume"]
                            .as_u64()
                            .filter(|&n| n != u64::from(r.volume))
                        {
                            commands.push(Action::Level(
                                r.key.clone(),
                                Some(v.min(100) as u8),
                                None,
                            ));
                            continue;
                        }
                    }
                    journal.remove(&r.key);
                }
            }
            let active = list(&rules["ducking_rules"])
                .iter()
                .filter(|d| {
                    !stop
                        && rules["ducking_enabled"] == true
                        && d["enabled"] != false
                        && any(&d["target_patterns"], &r.name)
                        && rows.iter().any(|trigger| {
                            trigger.kind == 3
                                && any(&d["trigger_pattern"], &trigger.name)
                                && !trigger.muted
                                && trigger.strength()
                                    >= d["threshold"].as_f64().unwrap_or(0.02) as f32
                        })
                })
                .max_by_key(|d| {
                    (
                        d["reduction_percent"].as_u64().unwrap_or(50),
                        std::cmp::Reverse(d["attack_ms"].as_u64().unwrap_or(150)),
                    )
                });
            if !self.state.contains_key(&r.key) && active.is_none() {
                continue;
            }
            let st = self.state.entry(r.key.clone()).or_insert(Fade {
                base: r.volume,
                from: r.volume,
                target: r.volume,
                started: now,
                last: r.volume,
                release: 600,
            });
            if st.last != r.volume {
                self.state.remove(&r.key);
                journal.remove(&r.key);
                continue;
            }
            let (dest, delay) = if let Some(d) = active {
                st.release = d["release_ms"].as_u64().unwrap_or(600).min(30000);
                (
                    ((st.base as u64
                        * (100 - d["reduction_percent"].as_u64().unwrap_or(50).min(100))
                        + 50)
                        / 100) as u8,
                    d["attack_ms"].as_u64().unwrap_or(150).min(10000),
                )
            } else {
                (st.base, if stop { 0 } else { st.release })
            };
            if dest != st.target {
                st.from = r.volume;
                st.target = dest;
                st.started = now
            }
            let fraction = if delay == 0 {
                1.
            } else {
                (now - st.started).min(delay) as f32 / delay as f32
            };
            let vol = (st.from as f32 + (dest as f32 - st.from as f32) * fraction).round() as u8;
            if active.is_none() && r.volume == dest {
                self.state.remove(&r.key);
                journal.remove(&r.key);
                continue;
            }
            if r.volume == vol {
                continue;
            }
            // Write ahead for crash recovery. Only mark a level applied after Windows confirms it.
            journal.insert(r.key.clone(),json!({"name":r.name,"baseline_volume":st.base,"baseline_muted":r.muted,"last_applied_volume":st.last,"pending_volume":vol}));
            commands.push(Action::Level(r.key.clone(), Some(vol), None));
        }
        let updated = Value::Object(journal);
        if updated != rules["recovery"] {
            let mut next = rules.clone();
            next["recovery"] = updated;
            atomic(&store.path("audio_automation.json"), &next)?;
            *rules = next;
        }
        Ok(commands)
    }
}
