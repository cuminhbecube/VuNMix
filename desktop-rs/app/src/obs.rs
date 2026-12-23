use crate::runtime::Bus;
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    sync::mpsc::Receiver,
    thread,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket};
#[derive(Clone, Default)]
pub struct Status {
    pub connected: bool,
    pub streaming: bool,
    pub recording: bool,
    pub scene: String,
    pub scenes: Vec<String>,
    pub mic: bool,
    pub desktop: bool,
    pub time: String,
    pub dropped: u64,
    pub total: u64,
}
impl Status {
    pub fn label(&self) -> String {
        if !self.connected {
            return "OBS offline".into();
        }
        format!(
            "OBS · {}  {} {}  {}  {}/{} dropped",
            self.scene,
            if self.streaming { "LIVE" } else { "" },
            if self.recording { "REC" } else { "" },
            self.time,
            self.dropped,
            self.total
        )
    }
}
fn env(name: &str, default: &str) -> String {
    std::env::var(format!("VUNMIX_OBS_{name}")).unwrap_or_else(|_| default.to_owned())
}
type Socket = WebSocket<TcpStream>;
fn receive(ws: &mut Socket) -> Result<Option<Value>> {
    match ws.read() {
        Ok(Message::Text(s)) => Ok(Some(serde_json::from_str(&s)?)),
        Ok(Message::Close(_)) => anyhow::bail!("OBS closed"),
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(e))
            if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}
fn send(ws: &mut Socket, v: Value) -> Result<()> {
    ws.send(Message::Text(v.to_string().into()))?;
    Ok(())
}
fn auth(pass: &str, salt: &str, challenge: &str) -> String {
    let secret = STANDARD.encode(Sha256::digest(format!("{pass}{salt}")));
    STANDARD.encode(Sha256::digest(format!("{secret}{challenge}")))
}
fn session(b: &Bus, rx: &Receiver<String>) -> Result<()> {
    let host = env("HOST", "localhost");
    let port: u16 = env("PORT", "4455").parse()?;
    let tcp = (host.as_str(), port)
        .to_socket_addrs()?
        .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_millis(500)).ok())
        .context("OBS offline")?;
    tcp.set_read_timeout(Some(Duration::from_secs(3)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(3)))?;
    let (ws, _) = tungstenite::client(format!("ws://{host}:{port}"), tcp)?;
    exchange(b, rx, ws)
}
fn exchange(b: &Bus, rx: &Receiver<String>, mut ws: Socket) -> Result<()> {
    let hello = receive(&mut ws)?.context("OBS Hello missing")?;
    ensure!(hello["op"] == 0, "Expected WebSocket v5");
    let mut ident = json!({"rpcVersion":1,"eventSubscriptions":1037});
    let a = &hello["d"]["authentication"];
    if let (Some(s), Some(c)) = (a["salt"].as_str(), a["challenge"].as_str()) {
        ident["authentication"] = json!(auth(&env("PASSWORD", ""), s, c))
    }
    send(&mut ws, json!({"op":1,"d":ident}))?;
    ensure!(
        receive(&mut ws)?.context("OBS handshake")?["op"] == 2,
        "OBS authentication failed"
    );
    ws.get_mut()
        .set_read_timeout(Some(Duration::from_millis(120)))?;
    let mic = env("MIC_INPUT", "Mic/Aux");
    let desk = env("DESKTOP_INPUT", "Desktop Audio");
    let mut state = Status {
        connected: true,
        ..Default::default()
    };
    let mut refresh = None;
    let mut seq = 0u64;
    while !b.quit() {
        let mut ask = |op: &str, data: Value, tag: &str| -> Result<()> {
            seq += 1;
            send(
                &mut ws,
                json!({"op":6,"d":{"requestType":op,"requestId":format!("{tag}-{seq}"),"requestData":data}}),
            )
        };
        for op in rx.try_iter() {
            match op.as_str() {
                "stream" => ask("ToggleStream", json!({}), "action")?,
                "record" => ask("ToggleRecord", json!({}), "action")?,
                "mic" | "desktop" => ask(
                    "ToggleInputMute",
                    json!({"inputName":if op=="mic"{&mic}else{&desk}}),
                    "action",
                )?,
                "scene" if state.scenes.len() > 1 => {
                    let i = state
                        .scenes
                        .iter()
                        .position(|s| s == &state.scene)
                        .unwrap_or_default();
                    ask(
                        "SetCurrentProgramScene",
                        json!({"sceneName":state.scenes[(i+1)%state.scenes.len()]}),
                        "action",
                    )?
                }
                _ => (),
            }
            refresh = None
        }
        if refresh.is_none_or(|t: Instant| t.elapsed().as_secs() >= 2) {
            for q in ["GetStreamStatus", "GetRecordStatus", "GetSceneList"] {
                ask(q, json!({}), "poll")?
            }
            ask("GetInputMute", json!({"inputName":mic}), "mic")?;
            ask("GetInputMute", json!({"inputName":desk}), "desk")?;
            refresh = Some(Instant::now())
        }
        let Some(v) = receive(&mut ws)? else { continue };
        let d = &v["d"];
        if v["op"] == 5 {
            refresh = None;
            continue;
        }
        if v["op"] != 7 {
            continue;
        }
        let id = d["requestId"].as_str().unwrap_or("");
        if d["requestStatus"]["result"] != true {
            if id.starts_with("action") {
                b.note("OBS rejected the request")
            }
            continue;
        }
        let r = &d["responseData"];
        match d["requestType"].as_str().unwrap_or("") {
            "GetStreamStatus" => {
                state.streaming = r["outputActive"] == true;
                state.time = r["outputTimecode"].as_str().unwrap_or_default().to_owned();
                state.dropped = r["outputSkippedFrames"].as_u64().unwrap_or_default();
                state.total = r["outputTotalFrames"].as_u64().unwrap_or_default()
            }
            "GetRecordStatus" => state.recording = r["outputActive"] == true,
            "GetSceneList" => {
                state.scene = r["currentProgramSceneName"]
                    .as_str()
                    .unwrap_or_default()
                    .into();
                state.scenes = r["scenes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v["sceneName"].as_str().map(str::to_owned))
                    .collect()
            }
            "GetInputMute" => {
                if id.starts_with("mic") {
                    state.mic = r["inputMuted"] == true
                } else {
                    state.desktop = r["inputMuted"] == true
                }
            }
            _ => (),
        }
        b.get().obs = state.clone()
    }
    Ok(())
}
pub fn run(b: Bus, rx: Receiver<String>) {
    let mut backoff = 1;
    while !b.quit() {
        let start = Instant::now();
        let _ = session(&b, &rx);
        b.get().obs = Status::default();
        if start.elapsed().as_secs() > 20 {
            backoff = 1
        }
        thread::sleep(Duration::from_secs(backoff));
        backoff = (2 * backoff).min(20);
        for _ in rx.try_iter() {
            b.note("OBS unavailable")
        }
    }
}
#[test]
fn obs_loopback_v5() {
    use crate::runtime::Runtime;
    use std::{net::TcpListener, sync::mpsc};
    use vunmix_core::config::Store;
    let root = std::env::temp_dir().join(format!("vunmix-obs-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let rt = Runtime::start(Store(root.clone()), true).unwrap();
    let (tx, rx) = mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let bus = rt.bus.clone();
    let worker = thread::spawn(move || {
        let tcp = TcpStream::connect(addr).unwrap();
        let (ws, _) = tungstenite::client(format!("ws://{addr}"), tcp).unwrap();
        let _ = exchange(&bus, &rx, ws);
    });
    let (socket, _) = listener.accept().unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut ws = tungstenite::accept(socket).unwrap();
    send(&mut ws, json!({"op":0,"d":{"rpcVersion":1}})).unwrap();
    assert_eq!(receive(&mut ws).unwrap().unwrap()["op"], 1);
    send(&mut ws, json!({"op":2,"d":{}})).unwrap();
    for _ in 0..5 {
        let v = receive(&mut ws).unwrap().unwrap();
        assert_eq!(v["op"], 6);
        let d = &v["d"];
        let kind = d["requestType"].as_str().unwrap();
        let details = match kind {
            "GetStreamStatus" => {
                json!({"outputActive":true,"outputSkippedFrames":3,"outputTotalFrames":54})
            }
            "GetSceneList" => {
                json!({"currentProgramSceneName":"First","scenes":[{"sceneName":"First"},{"sceneName":"Second"}]})
            }
            _ => json!({}),
        };
        send(&mut ws,json!({"op":7,"d":{"requestId":d["requestId"],"requestType":kind,"requestStatus":{"result":true},"responseData":details}})).unwrap();
    }
    for _ in 0..100 {
        if rt.bus.get().obs.scene == "First" {
            break;
        }
        thread::sleep(Duration::from_millis(10))
    }
    assert!(rt.bus.get().obs.streaming);
    assert_eq!(rt.bus.get().obs.dropped, 3);
    tx.send("scene".into()).unwrap();
    let next = receive(&mut ws).unwrap().unwrap();
    assert_eq!(next["d"]["requestData"]["sceneName"], "Second");
    rt.bus.stop();
    let _ = ws.close(None);
    drop(ws);
    worker.join().unwrap();
    std::fs::remove_dir_all(root).unwrap();
}
