use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sleep_after_seconds: u16,
    pub acceleration_percentage: u8,
    pub continuous_scroll: bool,
    pub sleep_enabled: bool,
    pub standby_led_mode: u8,
    pub clock_style: u8,
    pub volume_min_color: [u8; 3],
    pub volume_max_color: [u8; 3],
    pub mix_channel_a_color: [u8; 3],
    pub mix_channel_b_color: [u8; 3],
    pub led_brightness: u8,
    pub clock_standby_minutes: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            sleep_after_seconds: 300,
            acceleration_percentage: 60,
            continuous_scroll: true,
            sleep_enabled: true,
            standby_led_mode: 0,
            clock_style: 0,
            volume_min_color: [0, 0, 255],
            volume_max_color: [255, 0, 0],
            mix_channel_a_color: [0, 0, 255],
            mix_channel_b_color: [255, 0, 255],
            led_brightness: 96,
            clock_standby_minutes: 10,
        }
    }
}
impl Settings {
    pub fn led(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(13);
        for c in [
            self.volume_min_color,
            self.volume_max_color,
            self.mix_channel_a_color,
            self.mix_channel_b_color,
        ] {
            b.extend(c)
        }
        b.push(self.led_brightness);
        b
    }
    pub fn pack(&self, fw: [u32; 3]) -> Vec<u8> {
        let c = if fw < [0, 4, 21] && self.clock_style >= 8 {
            0
        } else {
            self.clock_style.min(15)
        };
        let mut b = self.sleep_after_seconds.to_le_bytes().to_vec();
        b.extend([
            self.acceleration_percentage.min(100) | ((self.continuous_scroll as u8) << 7),
            self.sleep_enabled as u8 | ((c >> 3) << 1),
            self.standby_led_mode.min(16) | ((c & 7) << 5),
        ]);
        b.extend(self.led());
        b.push(self.clock_standby_minutes);
        b
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub com_port: String,
    pub update_interval_ms: u64,
    pub run_on_startup: bool,
    pub auto_update_enabled: bool,
    pub auto_firmware_update_enabled: bool,
    pub favorite_apps: Vec<String>,
    pub device_theme_id: Option<u8>,
    pub desktop_palette: String,
    pub settings: Settings,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            com_port: String::new(),
            update_interval_ms: 500,
            run_on_startup: false,
            auto_update_enabled: true,
            auto_firmware_update_enabled: false,
            favorite_apps: vec![],
            device_theme_id: None,
            desktop_palette: "Graphite".into(),
            settings: Settings::default(),
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.com_port.is_empty()
                || self
                    .com_port
                    .to_ascii_uppercase()
                    .strip_prefix("COM")
                    .and_then(|v| v.parse::<u16>().ok())
                    .is_some_and(|n| n != 0),
            "Expected e.g. COM3 or leave empty for Auto"
        );
        ensure!(
            self.device_theme_id.unwrap_or(0) < 16
                && self.settings.clock_style < 16
                && self.settings.standby_led_mode <= 16,
            "Invalid device style"
        );
        ensure!(
            (50..=10000).contains(&self.update_interval_ms)
                && self.settings.acceleration_percentage <= 100,
            "Invalid update interval or acceleration"
        );
        ensure!(
            matches!(
                self.desktop_palette.as_str(),
                "Graphite" | "Light" | "High contrast"
            ),
            "Invalid desktop palette"
        );
        Ok(())
    }
}
pub fn atomic<T: Serialize>(path: &Path, data: &T) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    let mut file = fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(data)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)?;
    Ok(())
}
#[derive(Clone)]
pub struct Store(pub PathBuf);
impl Store {
    pub fn open() -> Result<Self> {
        let dir = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA unavailable")?;
        let path = PathBuf::from(dir).join("VuNMix").join("rust-preview");
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn source(&self, name: &str) -> Result<PathBuf> {
        let dest = self.path(name);
        if dest.exists() {
            return Ok(dest);
        }
        let old = self
            .0
            .parent()
            .context("Missing data directory")?
            .join(name);
        if name == "config.json" && !old.exists() {
            return Ok(std::env::current_exe()?.with_file_name(name));
        }
        Ok(old)
    }
    // Leave legacy files untouched. Never replace a malformed file during startup.
    fn read(&self, name: &str, default: Value) -> Result<Value> {
        let src = self.source(name)?;
        if !src.exists() {
            return Ok(default);
        }
        let bytes = fs::read(&src).with_context(|| src.display().to_string())?;
        if src != self.path(name) {
            let backup = self.path(&format!("{name}.pre-rust"));
            if !backup.exists() {
                fs::write(backup, &bytes)?
            }
        }
        let obj: Value =
            serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
                .with_context(|| format!("Invalid {}. Original unchanged", src.display()))?;
        ensure!(obj.is_object(), "Invalid {name} root");
        Ok(obj)
    }
    pub fn config(&self) -> Result<Config> {
        let dest = self.path("config.json");
        let mut v = self.read("config.json", json!({}))?;
        if let Some(n) = number(&v["update_interval_ms"]) {
            v["update_interval_ms"] = json!(n.clamp(50, 10000))
        }
        if let Some(n) = number(&v["settings"]["acceleration_percentage"]) {
            v["settings"]["acceleration_percentage"] = json!(n.clamp(0, 100));
        }
        if let Some(port) = v["com_port"].as_str() {
            v["com_port"] = json!(port.trim().to_ascii_uppercase())
        }
        if !matches!(
            v["desktop_palette"].as_str(),
            Some("Graphite" | "Light" | "High contrast")
        ) {
            v["desktop_palette"] = json!("Graphite");
        }
        if !v["device_theme_id"].as_u64().is_some_and(|n| n < 16) {
            v["device_theme_id"] = Value::Null;
        }
        let mut cfg: Config = serde_json::from_value(v)?;
        if !dest.exists() {
            // Keep the old PC preferences, but never opt a board into flashing on import.
            cfg.auto_firmware_update_enabled = false;
        }
        cfg.validate()?;
        if !dest.exists() {
            atomic(&dest, &cfg)?
        }
        Ok(cfg)
    }
    pub fn doc(&self, name: &str, default: &str, key: &str) -> Result<Value> {
        let dest = self.path(name);
        let mut v = self.read(name, serde_json::from_str(default)?)?;
        if key == "profiles" {
            if number(&v["version"]).unwrap_or(1) < 2 {
                v["auto_switch_enabled"] = false.into();
                v["hardware_mode_switch_enabled"] = false.into();
                v["version"] = 2.into();
            }
            for profile in v[key]
                .as_object_mut()
                .context("Expected profiles object")?
                .values_mut()
            {
                ensure!(profile.is_object(), "Invalid profile");
                if let Some(modes) = profile
                    .get_mut("triggers")
                    .and_then(|t| t.get_mut("hardware_modes"))
                    .and_then(Value::as_array_mut)
                {
                    for mode in modes.iter_mut() {
                        if let Some(n) = number(mode) {
                            *mode = json!(n);
                        }
                    }
                }
            }
        } else {
            for field in ["routing_rules", "ducking_rules"] {
                if v.get(field).is_none() {
                    v[field] = json!([])
                }
                ensure!(v[field].is_array(), "Expected list in {field}");
            }
            for flag in ["routing_enabled", "ducking_enabled"] {
                if v.get(flag).is_none() {
                    v[flag] = true.into()
                }
            }
            if !v["recovery"].is_object() {
                v["recovery"] = json!({})
            }
        }
        if !dest.exists() {
            atomic(&dest, &v)?
        }
        Ok(v)
    }
    pub fn backup(&self, name: &str) -> Result<PathBuf> {
        use std::time::{SystemTime, UNIX_EPOCH};
        let path = self.source(name)?;
        let folder = self.path("backups");
        fs::create_dir_all(&folder)?;
        let file = folder.join(format!(
            "{}-{name}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::copy(path, &file)?;
        Ok(file)
    }
}
fn number(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.trim().parse().ok())
}
