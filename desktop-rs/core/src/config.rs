use anyhow::{ensure, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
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
            auto_update_enabled: false,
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
    pub fn config(&self) -> Result<Config> {
        let importing = !self.path("config.json").exists();
        self.load("config.json", Config::default(), |cfg| {
            if importing {
                // Keep the previous installation in control until an explicit choice.
                cfg.run_on_startup = false;
                cfg.auto_update_enabled = false;
                cfg.auto_firmware_update_enabled = false;
            }
            cfg.validate()
        })
    }
    fn load<T: DeserializeOwned + Serialize>(
        &self,
        name: &str,
        default: T,
        check: impl Fn(&mut T) -> Result<()>,
    ) -> Result<T> {
        let dest = self.path(name);
        let mut src = dest.clone();
        if !dest.exists() {
            src = self
                .0
                .parent()
                .context("Missing data directory")?
                .join(name);
            if !src.exists() && name == "config.json" {
                src = std::env::current_exe()?.with_file_name(name)
            }
        }
        let mut obj = if src.exists() {
            let bytes = fs::read(&src).with_context(|| src.display().to_string())?;
            let obj = serde_json::from_slice::<T>(&bytes)
                .with_context(|| format!("Invalid {}. Original unchanged", src.display()))?;
            if src != dest {
                let copy = self.path(&format!("{name}.pre-rust"));
                if !copy.exists() {
                    fs::write(copy, bytes)?
                }
            }
            obj
        } else {
            default
        };
        check(&mut obj).with_context(|| name.to_owned())?;
        if !dest.exists() {
            atomic(&dest, &obj)?
        }
        Ok(obj)
    }
    pub fn doc(&self, name: &str, default: &str, key: &str) -> Result<Value> {
        self.load(name, serde_json::from_str(default)?, |v: &mut Value| {
            ensure!(
                v.is_object()
                    && (if key == "profiles" {
                        v[key].is_object()
                    } else {
                        v[key].is_array() && v["ducking_rules"].is_array()
                    }),
                "Unexpected schema"
            );
            Ok(())
        })
    }
}
