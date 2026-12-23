#![windows_subsystem = "windows"]
mod assets;
mod clock;
mod obs;
mod runtime;
mod transport;
mod tray;
mod ui;
mod updates;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::Mutex,
};
use vunmix_core::config::Store;
use vunmix_windows::host;

struct Logger(Mutex<PathBuf>);
impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) || !r.target().starts_with("vunmix") {
            return;
        }
        if let Ok(p) = self.0.lock() {
            if fs::metadata(&*p).is_ok_and(|f| f.len() > 4_000_000) {
                let _ = fs::rename(&*p, p.with_extension("prev.log"));
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&*p) {
                let _ = writeln!(
                    f,
                    "{} {} {}",
                    chrono::Local::now().format("%F %T"),
                    r.level(),
                    r.args()
                );
            }
        }
    }
    fn flush(&self) {}
}
fn run() -> anyhow::Result<()> {
    let _instance = host::Lock::take(vunmix_windows::MUTEX)?;
    let store = Store::open()?;
    let _ = log::set_logger(Box::leak(Box::new(Logger(Mutex::new(
        store.path("vunmix.log"),
    )))));
    log::set_max_level(log::LevelFilter::Info);
    std::panic::set_hook(Box::new(|info| log::error!("Panic {info}")));
    log::info!("VuNMix Desktop {}", env!("CARGO_PKG_VERSION"));
    let _power = host::Power::listen();
    let smoke = std::env::args().any(|s| s == "--smoke-test");
    let offline = smoke && std::env::var_os("VUNMIX_CI_SERVICES").is_none();
    let rt = runtime::Runtime::start(store, offline)?;
    log::info!("{}", rt.bus.report());
    ui::launch(rt, smoke)
}
fn main() {
    if let Err(e) = run() {
        log::error!("{e:#}");
        if !std::env::args().any(|s| s == "--smoke-test") {
            host::alert(&format!("{e:#}"))
        }
        std::process::exit(1)
    }
}
