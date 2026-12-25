use crate::runtime::{Bus, Device};
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};
use vunmix_core::{version, FIRMWARE};
use vunmix_windows::{
    device::{ports, Port},
    host,
};
const API: &str = "https://api.github.com/repos/cuminhbecube/VuNMix/releases";
const BASE: &str = "https://github.com/cuminhbecube/VuNMix/releases/download/";
const PIN: &str = "29fd52457b6a15e3f35b7ea9aec3e137abe867bc651de28da89044ba6e3fe13b";
pub const FLASH_LOCK: &str = r"Local\VuNMixFlash";
pub fn display(v: [u32; 3]) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}
#[derive(Default, Clone)]
pub struct State {
    pub busy: bool,
    pub status: String,
    pub desktop: Option<Asset>,
    pub firmware: Vec<Asset>,
    pub expected: Option<[u32; 3]>,
    pub installer: Option<(PathBuf, String)>,
    pub automatic: bool,
    pub cancel: bool,
    pub progress: f32,
}
impl State {
    pub fn finish(&mut self, message: &str) {
        log::info!("Update: {message}");
        self.busy = false;
        self.automatic = false;
        self.cancel = false;
        self.status = message.into();
        self.progress = 0.;
    }
}
pub struct Image {
    pub port: Port,
    pub file: PathBuf,
    pub expected: Option<[u32; 3]>,
    pub digest: String,
    pub recovery: bool,
}
#[derive(Clone, Debug)]
pub struct Asset {
    pub v: [u32; 3],
    name: String,
    url: String,
    checks: String,
    pc: bool,
}
impl Asset {
    fn parse(r: &Value, pc: bool) -> Option<Self> {
        if r["draft"] != false || r["prerelease"] != false {
            return None;
        }
        let tag = r["tag_name"].as_str()?;
        let v = version(tag)?;
        let s = display(v);
        if tag != format!("v{s}") && tag != s {
            return None;
        }
        let name = if pc {
            format!("VuNMix-Windows-Setup-{s}.exe")
        } else {
            format!("VuNMix-Firmware-{s}.bin")
        };
        let asset = |file: &str| -> Option<String> {
            let a = r["assets"].as_array()?.iter().find(|a| a["name"] == file)?;
            let url = format!("{BASE}{tag}/{file}");
            (a["browser_download_url"] == url).then_some(url)
        };
        Some(Self {
            v,
            url: asset(&name)?,
            checks: asset("SHA256SUMS.txt")?,
            name,
            pc,
        })
    }
    fn download(&self, b: &Bus) -> Result<(PathBuf, String)> {
        let text = String::from_utf8(fetch(&self.checks, 128 * 1024)?)?;
        let expected = text
            .lines()
            .find_map(|s| {
                let mut words = s.split_whitespace();
                let hash = words.next()?;
                (words.next()?.trim_start_matches('*') == self.name)
                    .then(|| hash.to_ascii_lowercase())
            })
            .context("Checksum missing")?;
        if !self.pc && display(self.v) == FIRMWARE {
            ensure!(expected == PIN, "0.5.3 checksum changed")
        }
        {
            let mut d = b.get();
            d.update.status = format!("Downloading {}", self.name);
            d.update.progress = 0.2
        }
        let data = fetch(
            &self.url,
            if self.pc { 160 * 1024 * 1024 } else { 0x640000 },
        )?;
        ensure!(
            format!("{:x}", Sha256::digest(&data)) == expected,
            "SHA-256 verification failed"
        );
        if self.pc {
            ensure!(data.starts_with(b"MZ"), "Invalid installer")
        } else {
            validate(&data)?
        }
        let path = b.store.path(&self.name);
        let tmp = path.with_extension("partial");
        fs::write(&tmp, data)?;
        fs::rename(tmp, &path)?;
        Ok((path, expected))
    }
}
fn fetch(url: &str, max: u64) -> Result<Vec<u8>> {
    let r = ureq::get(url)
        .set("User-Agent", "VuNMix-Desktop/0.6.1")
        .timeout(Duration::from_secs(50))
        .call()?;
    let mut buf = vec![];
    r.into_reader().take(max + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() as u64 <= max, "Download too large");
    Ok(buf)
}
fn catalog() -> Result<Vec<Value>> {
    Ok(serde_json::from_slice(&fetch(
        &format!("{API}?per_page=30"),
        4_000_000,
    )?)?)
}
fn validate(data: &[u8]) -> Result<()> {
    ensure!(
        (4096..=0x640000).contains(&data.len())
            && data[0] == 0xe9
            && data[12..14] == [9, 0]
            && (1..=16).contains(&data[1]),
        "Not an ESP32-S3 app image"
    );
    ensure!(
        data[32..36] == [0x32, 0x54, 0xcd, 0xab],
        "Missing application descriptor"
    );
    let mut n = 24usize;
    let mut check = 0xef;
    for _ in 0..data[1] {
        let size =
            u32::from_le_bytes(data.get(n + 4..n + 8).context("Short image")?.try_into()?) as usize;
        n += 8;
        for byte in data.get(n..n + size).context("Truncated segment")? {
            check ^= byte
        }
        n += size
    }
    let end = (n + 16) & !15;
    ensure!(
        data.get(end - 1) == Some(&check),
        "Invalid segment checksum"
    );
    if data[23] == 1 {
        ensure!(
            data.get(end..end + 32) == Some(&Sha256::digest(&data[..end])[..]),
            "Image digest mismatch"
        )
    }
    Ok(())
}
pub enum Task {
    Check,
    Get(Asset),
    Local(PathBuf, bool),
}
pub struct Target {
    pub port: Port,
    epoch: u64,
    recovery: bool,
}
fn target(b: &Bus, recovery: bool) -> Result<Target> {
    let epoch = b.epoch();
    let port = if recovery {
        let saved: Value =
            serde_json::from_slice(&fs::read(b.store.path("device_identity.json"))?)?;
        let serial = saved["serial_number"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("Recovery requires a known board serial number")?;
        device_for_recovery(serial)?
    } else {
        b.get()
            .port
            .clone()
            .context("Connect VuNMix before updating")?
    };
    ensure!(
        port.known && !port.serial.is_empty(),
        "A verified USB serial number is required to flash"
    );
    Ok(Target {
        port,
        epoch,
        recovery,
    })
}
pub fn prepare(b: &Bus, task: Task) -> Option<(Task, Target)> {
    match target(b, matches!(&task, Task::Local(_, true))) {
        Ok(t) => Some((task, t)),
        Err(e) => {
            b.note(e.to_string());
            None
        }
    }
}
impl Target {
    fn validate(&self, b: &Bus) -> Result<()> {
        let current = target(b, self.recovery)?;
        ensure!(
            (self.recovery || self.epoch == current.epoch) && self.port == current.port,
            "USB device changed. Confirm the target again."
        );
        Ok(())
    }
}
pub fn start(b: &Bus, task: Task) {
    start_bound(b, task, None, false)
}
pub fn start_bound(b: &Bus, task: Task, bound: Option<Target>, automatic: bool) {
    {
        let mut d = b.get();
        if d.update.busy {
            return;
        }
        d.update.busy = true;
        d.update.cancel = false;
        d.update.automatic = automatic;
        d.update.status = "Checking…".into();
        d.update.progress = 0.05
    }
    let b = b.clone();
    thread::spawn(move || {
        let op = || -> Result<()> {
            if let Some(t) = &bound {
                t.validate(&b)?
            }
            let (path, digest, expected, recovery) = match task {
                Task::Check => {
                    let records = catalog()?;
                    let latest = records
                        .iter()
                        .filter_map(|r| Asset::parse(r, true))
                        .filter(|a| Some(a.v) > version(env!("CARGO_PKG_VERSION")))
                        .max_by_key(|a| a.v);
                    let fw = records
                        .iter()
                        .filter_map(|r| Asset::parse(r, false))
                        .filter(|a| Some(a.v) <= version(FIRMWARE))
                        .collect();
                    let mut d = b.get();
                    d.update.finish(if latest.is_some() {
                        "Desktop update available"
                    } else {
                        "Desktop is up to date"
                    });
                    if d.update.desktop.as_ref().map(|a| a.v) != latest.as_ref().map(|a| a.v) {
                        d.update.installer = None;
                    }
                    d.update.desktop = latest;
                    d.update.firmware = fw;
                    return Ok(());
                }
                Task::Get(asset) => {
                    let (p, hash) = asset.download(&b)?;
                    if asset.pc {
                        let mut d = b.get();
                        d.update.installer = Some((p, hash));
                        d.update.finish("Installer verified · select Install");
                        return Ok(());
                    }
                    (p, hash, Some(asset.v), false)
                }
                Task::Local(p, recovery) => {
                    ensure!(
                        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bin"))
                            && fs::metadata(&p)?.len() <= 0x640000,
                        "Choose a firmware .bin"
                    );
                    let data = fs::read(p)?;
                    validate(&data)?;
                    let hash = format!("{:x}", Sha256::digest(&data));
                    let expected = if hash == PIN { version(FIRMWARE) } else { None };
                    let path = b.store.path("manual.bin");
                    fs::write(&path, data)?;
                    (path, hash, expected, recovery)
                }
            };
            let confirmed = bound.context("Confirm the firmware destination first")?;
            confirmed.validate(&b)?;
            ensure!(recovery == confirmed.recovery, "Recovery selection changed");
            check_automatic(&b)?;
            let port = confirmed.port;
            b.device.send(Device::Flash(Image {
                port,
                file: path,
                digest,
                expected,
                recovery,
            }))?;
            Ok(())
        };
        if let Err(e) = op() {
            b.get().update.finish(&format!("Update error · {e:#}"))
        }
    });
}
fn device_for_recovery(serial: &str) -> Result<Port> {
    let a = ports();
    let mut matching = a.into_iter().filter(|p| p.known && p.serial == serial);
    let p = matching.next().context("Board not found in ROM mode")?;
    ensure!(matching.next().is_none(), "Ambiguous USB identity");
    Ok(p)
}
pub fn background(b: Bus) {
    let mut weather = 0;
    let mut attempts = std::collections::HashMap::<String, (u64, u8)>::new();
    let mut next = 5;
    for sec in 0u64.. {
        if b.quit() {
            break;
        }
        let (cfg, fw) = {
            let d = b.get();
            (d.cfg.clone(), d.fw)
        };
        if sec >= next && cfg.auto_update_enabled {
            if b.get().update.busy {
                next = sec + 10;
            } else {
                start(&b, Task::Check);
                next = sec + 6 * 3600
            }
        }
        if cfg.auto_firmware_update_enabled
            && fw.is_some_and(|v| Some(v) < version(FIRMWARE))
            && !b.get().update.busy
        {
            if let Ok(device) = target(&b, false) {
                let (retry, count) = attempts.entry(device.port.serial.clone()).or_default();
                if sec >= *retry && *count < 3 {
                    *retry = sec + 300;
                    *count += 1;
                    if let Ok(records) = catalog() {
                        if let Some(asset) = records
                            .iter()
                            .filter_map(|v| Asset::parse(v, false))
                            .find(|a| Some(a.v) == version(FIRMWARE))
                        {
                            let enabled = {
                                let d = b.get();
                                d.cfg.auto_firmware_update_enabled && d.fw == fw && !d.update.busy
                            };
                            if enabled && device.validate(&b).is_ok() {
                                start_bound(&b, Task::Get(asset), Some(device), true);
                            }
                        }
                    }
                }
            }
        }
        if sec >= weather {
            weather = sec + 1800;
            let url="https://api.open-meteo.com/v1/forecast?latitude=21.0285&longitude=105.8542&current=temperature_2m,weather_code";
            if let Ok(r) = ureq::get(url).timeout(Duration::from_secs(5)).call() {
                if let Ok(v) = r.into_json::<Value>() {
                    if let Some(t) = v["current"]["temperature_2m"].as_f64() {
                        b.get().weather = format!("Hanoi  {t:.0} °C")
                    }
                }
            }
        }
        thread::sleep(Duration::from_secs(1))
    }
}
fn check_automatic(b: &Bus) -> Result<()> {
    let d = b.get();
    ensure!(
        !d.update.automatic || (!d.update.cancel && d.cfg.auto_firmware_update_enabled),
        "Automatic firmware update cancelled"
    );
    Ok(())
}
pub fn flash(b: &Bus, img: Image) -> Result<()> {
    check_automatic(b)?;
    let _lock = host::Lock::take(FLASH_LOCK)?;
    let exe = std::env::current_exe()?.with_file_name("espflash.exe");
    ensure!(
        exe.is_file(),
        "Missing espflash.exe. Extract the entire package."
    );
    ensure!(
        img.port.known && ports().contains(&img.port),
        "USB identity changed or unsupported board"
    );
    ensure!(
        format!("{:x}", Sha256::digest(fs::read(&img.file)?)) == img.digest,
        "Image changed"
    );
    {
        let mut d = b.get();
        d.update.status = "Writing application partition · keep USB connected".into();
        d.update.progress = 0.55
    }
    let journal = b.store.path(&format!(
        "flash-{}.log",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
    ));
    fs::write(
        &journal,
        format!(
            "{} SHA-256 {} expected {:?}\n",
            img.port.name, img.digest, img.expected
        ),
    )?;
    let write = |recovery: bool| -> Result<std::process::Output> {
        ensure!(ports().contains(&img.port), "USB device changed");
        ensure!(
            format!("{:x}", Sha256::digest(fs::read(&img.file)?)) == img.digest,
            "Image changed"
        );
        let mut cmd = Command::new(&exe);
        cmd.creation_flags(0x08000000).args([
            "write-bin",
            "--non-interactive",
            "--chip",
            "esp32s3",
            "--port",
            &img.port.name,
            "--baud",
            "115200",
        ]);
        if recovery {
            cmd.arg("--no-stub");
        }
        let result = cmd.arg("0x10000").arg(&img.file).output()?;
        use std::io::Write;
        let mut log = fs::OpenOptions::new().append(true).open(&journal)?;
        writeln!(
            log,
            "ROM={recovery} {}\n{}\n{}",
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )?;
        Ok(result)
    };
    let mut result = write(img.recovery)?;
    if !result.status.success() && !img.recovery && !img.port.serial.is_empty() {
        let detail = format!(
            "{} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )
        .to_ascii_lowercase();
        if stub_failed(&detail) && device_for_recovery(&img.port.serial)? == img.port {
            result = write(true)?;
        }
    }
    log::info!(
        "ESP32-S3 app update {} · {} · {} · {}",
        img.port.name,
        img.digest,
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    ensure!(
        result.status.success(),
        "See log. For a failed write, enter ROM mode and retry with recovery"
    );
    let mut d = b.get();
    d.update.expected = img.expected.or(Some([0, 0, 0]));
    d.update.status = "Waiting for board restart…".into();
    d.update.progress = 0.9;
    Ok(())
}
fn stub_failed(detail: &str) -> bool {
    [
        "failed to upload stub",
        "failed to load stub",
        "stub flasher failed",
        "error while uploading stub",
    ]
    .iter()
    .any(|s| detail.contains(s))
        && !detail.contains("writing at")
        && !detail.contains("erasing")
}
pub fn install(path: &Path, hash: &str) -> Result<()> {
    ensure!(
        format!("{:x}", Sha256::digest(fs::read(path)?)) == hash,
        "Installer changed · download again"
    );
    host::install(path)
}
#[test]
fn reject_bad_images() {
    for n in [0, 4095, 4096, 0x640001] {
        assert!(validate(&vec![0u8; n]).is_err())
    }
}
#[test]
fn pinned_image() {
    if let Ok(path) = std::env::var("VUNMIX_REFERENCE") {
        let bytes = fs::read(path).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), PIN);
        validate(&bytes).unwrap();
        let mut damaged = bytes;
        damaged[300] ^= 2;
        assert!(validate(&damaged).is_err());
    }
}
#[test]
fn separate_desktop_and_firmware_versions() {
    let make = |name: &str| {
        let url = format!("{BASE}v0.6.1/");
        serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v0.6.1","assets":[
 {"name":name,"browser_download_url":format!("{url}{name}")},
 {"name":"SHA256SUMS.txt","browser_download_url":format!("{url}SHA256SUMS.txt")}]})
    };
    let mut release = make("VuNMix-Windows-Setup-0.6.1.exe");
    assert!(Asset::parse(&release, true).is_some());
    assert!(Asset::parse(&release, false).is_none());
    release["prerelease"] = true.into();
    assert!(Asset::parse(&release, true).is_none());
    release["prerelease"] = false.into();
    release["assets"][0]["browser_download_url"] = "https://other.invalid/artifact".into();
    assert!(Asset::parse(&release, true).is_none());
    assert!(Asset::parse(&make("VuNMix-Firmware-0.5.3.bin"), false).is_none());
    assert_eq!(version(FIRMWARE), Some([0, 5, 3]));
}

#[test]
fn changed_usb_epoch_cancels_confirmation() {
    use crate::runtime::Runtime;
    use vunmix_core::config::Store;
    let root = std::env::temp_dir()
        .join(format!("target-061-{}", std::process::id()))
        .join("app");
    fs::create_dir_all(&root).unwrap();
    let rt = Runtime::start(Store(root), true).unwrap();
    let b = &rt.bus;
    b.get().port = Some(Port {
        name: "COM7".into(),
        serial: "board-A".into(),
        known: true,
    });
    let selected = target(b, false).unwrap();
    selected.validate(b).unwrap();
    b.generation
        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    assert!(selected.validate(b).is_err());
    let selected = target(b, false).unwrap();
    b.get().port.as_mut().unwrap().serial = "board-B".into();
    assert!(selected.validate(b).is_err());
    b.get().update.automatic = true;
    b.get().cfg.auto_firmware_update_enabled = true;
    check_automatic(b).unwrap();
    b.get().update.cancel = true;
    assert!(check_automatic(b).is_err());
    assert!(stub_failed("failed to upload stub"));
    assert!(!stub_failed("writing at 0x10000 failed to upload stub"));
}
