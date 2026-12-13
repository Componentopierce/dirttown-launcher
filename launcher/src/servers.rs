//! Servers: join a dtserver (server/ in this project) the way FiveM joins a server. 2026-11-29, game build 26690600.
//!
//! 1. info: GET http://<host>:47102/info (JSON), or a LAN broadcast "DTSERVER?" to UDP 47102 that servers answer.
//! 2. prepare: the server's packs (/pack/<sha256>.dtpack) that this PC does not have yet are downloaded, checked against
//!    the hash the server named, and imported (every file checked again, as any pack import) into a profile of their
//!    own: <game>\profiles\<server>\mods. The player's own <game>\mods is never written.
//! 3. join: dt_profile.toml beside the exe points the sideloader at that profile for this one start (it reads and
//!    deletes the file), dt_server.toml tells dt_breaker's channel where the server is, and the game starts with
//!    +connect <host>:<game port> (the `coop` exe patch group, which the server's pack carries as the mod `coop`).
//! The only network code in the launcher; it speaks plain HTTP to the address the player typed or the LAN answered.
//!
//! 2026-12-04, two games: all of the above is the demo's (build 26690600). A join needs the server's build to be the
//! game folder's, and a game that dials `+connect host:port`. The full game (build 27140130) does not: its exe imports
//! no winsock, its release build takes `+connect <join link or Steam id>` and `+connect_lobby <id>` (read in its main,
//! 0x141ad0d00, and its strings, not run), and it has its own HOST and "Join a game" on the start screen. So on the
//! full game looking servers up still works, and `prepare` and `join` refuse with one sentence and write nothing
//! (`joinable`). What a dtserver for the full game would need is in the port report.

use crate::core::*;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub const HTTP_PORT: u16 = 47102;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FileSum {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PackRef {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub url: String,
}
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ServerInfo {
    pub server: String,
    pub protocol: u32,
    pub name: String,
    pub build: u64,
    pub site: String,
    pub game_port: u16,
    pub http_port: u16,
    pub udp_port: u16,
    pub players: u32,
    pub max_players: u32,
    pub has_host: bool,
    /// the server's game answers on its port
    pub game_up: bool,
    pub required_patches: Vec<String>,
    pub files: Vec<FileSum>,
    pub packs: Vec<PackRef>,
}

fn e<T: std::fmt::Display>(what: &str) -> impl Fn(T) -> String + '_ {
    move |err| format!("{what}: {err}")
}

/// "host", "host:port" -> (host, port of the server's HTTP).
pub fn split_addr(a: &str) -> (String, u16) {
    let a = a.trim().trim_start_matches("http://").trim_end_matches('/');
    match a.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap()),
        _ => (a.to_string(), HTTP_PORT),
    }
}

/// GET `path` from host:port; the body goes to `sink`. Returns the status code.
fn http_get(host: &str, port: u16, path: &str, sink: &mut dyn Write, pr: Option<&Progress>) -> Res<u16> {
    let sa = (host, port).to_socket_addrs().map_err(e(&format!("{host}:{port}")))?.next().ok_or(format!("{host}: no address"))?;
    let s = TcpStream::connect_timeout(&sa, Duration::from_secs(4)).map_err(e(&format!("no answer from {host}:{port}")))?;
    s.set_read_timeout(Some(Duration::from_secs(20))).ok();
    let mut w = s.try_clone().map_err(e("socket"))?;
    write!(w, "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUser-Agent: DirtTownLauncher\r\nConnection: close\r\n\r\n").map_err(e("sending"))?;
    let mut r = BufReader::with_capacity(1 << 16, s);
    let mut line = String::new();
    r.read_line(&mut line).map_err(e("reading the answer"))?;
    let code: u16 = line.split_whitespace().nth(1).and_then(|c| c.parse().ok()).ok_or(format!("not an HTTP answer: {line}"))?;
    let mut len: Option<u64> = None;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).map_err(e("reading the answer"))? == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().ok();
            }
        }
    }
    if let (Some(p), Some(n)) = (pr, len) {
        p.total.store(n, Ordering::Relaxed);
        p.done.store(0, Ordering::Relaxed);
    }
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0u64;
    loop {
        let k = r.read(&mut buf).map_err(e("downloading"))?;
        if k == 0 {
            break;
        }
        sink.write_all(&buf[..k]).map_err(e("writing"))?;
        got += k as u64;
        if let Some(p) = pr {
            p.done.fetch_add(k as u64, Ordering::Relaxed);
        }
    }
    if let Some(n) = len {
        if got != n {
            return Err(format!("the download stopped at {got} of {n} bytes"));
        }
    }
    Ok(code)
}

pub fn fetch_info(addr: &str) -> Res<ServerInfo> {
    let (h, p) = split_addr(addr);
    let mut body = Vec::new();
    let code = http_get(&h, p, "/info", &mut body, None)?;
    if code != 200 {
        return Err(format!("{h}:{p} answered {code} to /info"));
    }
    let i: ServerInfo = serde_json::from_slice(&body).map_err(e("the server's /info"))?;
    if i.server != "dtserver" {
        return Err(format!("{h}:{p} is not a Dirt Town server"));
    }
    Ok(i)
}

/// Servers on this network: a "DTSERVER?" datagram to the broadcast address and to this PC, answers for `wait`.
pub fn discover(wait: Duration) -> Vec<(String, ServerInfo)> {
    let mut out = Vec::new();
    let Ok(s) = UdpSocket::bind("0.0.0.0:0") else { return out };
    s.set_broadcast(true).ok();
    s.set_read_timeout(Some(Duration::from_millis(100))).ok();
    for to in ["255.255.255.255", "127.0.0.1"] {
        let _ = s.send_to(b"DTSERVER?", (to, HTTP_PORT));
    }
    let t0 = Instant::now();
    let mut buf = vec![0u8; 65536];
    while t0.elapsed() < wait {
        if let Ok((n, from)) = s.recv_from(&mut buf) {
            if let Ok(i) = serde_json::from_slice::<ServerInfo>(&buf[..n]) {
                let a = format!("{}:{}", from.ip(), i.http_port);
                if !out.iter().any(|(x, _): &(String, ServerInfo)| *x == a) {
                    out.push((a, i));
                }
            }
        }
    }
    out
}

fn safe(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    t.trim_matches('_').chars().take(48).collect()
}
/// <game>\profiles\<server name>-<host>-<port>
pub fn profile_dir(game: &Path, addr: &str, info: &ServerInfo) -> PathBuf {
    let (h, p) = split_addr(addr);
    game.join("profiles").join(format!("{}-{}-{}", safe(&info.name), safe(&h), p))
}

#[derive(Default, Debug)]
pub struct Prepared {
    pub profile: PathBuf,
    pub downloaded: Vec<String>,
    pub kept: Vec<String>,
    pub mods: Vec<String>,
    pub warnings: Vec<String>,
}

/// Why the game in this folder cannot join that server, if it cannot: a game without `+connect host:port`, or
/// another build than the server's. `game`: what the folder holds (GameState.game), None when nothing tells.
pub fn joinable(game: Option<&KnownGame>, info: &ServerInfo) -> Res<()> {
    let Some(g) = game else {
        return Err(format!("the server runs game build {}, and which game this folder holds is not known (this launcher knows build {})", info.build, known_builds()));
    };
    if !g.dtserver_join {
        return Err(format!("{} build {} cannot join a dtserver: the full game has no +connect host:port (it hosts and joins through Steam, with HOST and \"Join a game\" on its start screen), and dtserver is not ported to it. Nothing was changed.", g.name, g.build));
    }
    if info.build != g.build {
        return Err(format!("the server runs game build {}, and this game folder holds {} build {}: a join needs the same build on both sides. Nothing was changed.", info.build, g.name, g.build));
    }
    Ok(())
}

/// Checks that this PC can join, then fetches and installs what the server asks for into its profile.
pub fn prepare(game: &Path, addr: &str, info: &ServerInfo, allow_plugins: bool, pr: &Progress) -> Res<Prepared> {
    // the quick look first (no hashing): a full game folder, or another build, is turned away before anything else
    if let Some((g, _)) = guess_game(game) {
        joinable(Some(g), info)?;
    }
    if !info.has_host && !info.game_up {
        return Err("the server's game is not up yet; try again in a minute".into());
    }
    pr.say("checking the game folder");
    let st = game_state(game);
    joinable(st.game, info)?;
    if !st.stock() {
        return Err(format!("joining through the launcher needs the stock game files (the sideloader adds the mods): {}", st.summary()));
    }
    if !matches!(st.sideloader, Sideloader::Current) {
        pr.say("installing the sideloader");
        install_sideloader(game)?;
    }
    let mut rep = Prepared { profile: profile_dir(game, addr, info), ..Default::default() };
    for f in &info.files {
        let p = game.join(&f.name);
        match sha_file(&p) {
            Ok(h) if h == f.sha256 => {}
            Ok(_) => rep.warnings.push(format!("{} here differs from the server's (the game may turn the join away)", f.name)),
            Err(_) => rep.warnings.push(format!("{} is not in this game folder (the server has it)", f.name)),
        }
    }
    let mods = rep.profile.join("mods");
    let cache = rep.profile.join(".packs");
    fs::create_dir_all(&cache).map_err(e("making the profile folder"))?;
    let (h, port) = split_addr(addr);
    for p in &info.packs {
        let done = cache.join(format!("{}.ok", p.sha256));
        if done.is_file() && mods.is_dir() {
            rep.kept.push(p.name.clone());
            continue;
        }
        let file = cache.join(format!("{}.dtpack", p.sha256));
        if !(file.is_file() && sha_file(&file).ok().as_deref() == Some(p.sha256.as_str())) {
            pr.say(&format!("downloading {} ({})", p.name, mb(p.size)));
            let tmp = cache.join(format!("{}.part", p.sha256));
            {
                let mut out = io::BufWriter::new(File::create(&tmp).map_err(e("making the download file"))?);
                let code = http_get(&h, port, &p.url, &mut out, Some(pr))?;
                out.flush().map_err(e("writing the download"))?;
                if code != 200 {
                    fs::remove_file(&tmp).ok();
                    return Err(format!("the server answered {code} for {}", p.name));
                }
            }
            pr.say(&format!("checking {}", p.name));
            let got = sha_file(&tmp)?;
            if got != p.sha256 {
                fs::remove_file(&tmp).ok();
                return Err(format!("{} came down with SHA-256 {got}, the server named {}: not installed", p.name, p.sha256));
            }
            fs::rename(&tmp, &file).map_err(e("keeping the download"))?;
            rep.downloaded.push(p.name.clone());
        } else {
            rep.kept.push(p.name.clone());
        }
        pr.say(&format!("installing {} into the server's profile", p.name));
        fs::create_dir_all(&mods).map_err(e("making the profile's mods folder"))?;
        let r = import_release_into(game, &mods, &file, allow_plugins, &st, pr)?;
        rep.mods.extend(r.added.into_iter().chain(r.replaced));
        fs::write(&done, &p.name).map_err(e("noting the pack"))?;
    }
    fs::create_dir_all(&mods).map_err(e("making the profile's mods folder"))?;
    let have: Vec<String> = list_mods_in(&mods).into_iter().filter(|m| m.on).map(|m| m.id).collect();
    if info.required_patches.iter().any(|g| g == "coop") && !have.iter().any(|m| m == "coop") {
        rep.warnings.push("none of the server's packs carries the mod `coop`, so +connect would not be understood".into());
    }
    rep.mods = have;
    fs::write(rep.profile.join("server.toml"), format!("# The server this profile is for (written by the launcher)\naddress = {}\nname = {}\nsite = {}\n",
        toml::Value::String(addr.to_string()), toml::Value::String(info.name.clone()), toml::Value::String(info.site.clone()))).map_err(e("writing server.toml"))?;
    Ok(rep)
}

/// Starts the game into the server: the profile for this one start, dt_breaker's channel settings, +connect.
pub fn join(game: &Path, addr: &str, info: &ServerInfo, profile: &Path) -> Res<String> {
    if game_running(game) {
        return Err("Dirt Town is already running.".into());
    }
    let g = which_game(game);
    joinable(g, info)?;
    let g = g.unwrap();
    let (h, http) = split_addr(addr);
    crate::guard::check(game, &crate::core::Progress::default(),false)?;
    // absolute: the sideloader only takes a folder under its own <game>\profiles, which it knows as an absolute path
    let mods = std::path::absolute(profile.join("mods")).map_err(e("the profile's path"))?;
    fs::write(game.join("dt_profile.toml"), format!("# One start only: the sideloader loads this profile, then deletes this file.\nmods = {}\n", toml::Value::String(mods.display().to_string())))
        .map_err(e("writing dt_profile.toml"))?;
    fs::write(game.join("dt_server.toml"), format!("# dt_breaker's channel to the server (used only in a +connect or +host start)\nserver = \"{h}\"\nhttp_port = {http}\nudp_port = {}\n", info.udp_port))
        .map_err(e("writing dt_server.toml"))?;
    let target = format!("{h}:{}", info.game_port);
    if started_directly(game) {
        let c = std::process::Command::new(game.join(EXE)).args(["+connect", &target]).current_dir(game).spawn().map_err(e("starting dirttown.exe"))?;
        Ok(format!("started dirttown.exe +connect {target} (pid {}) with the profile {}", c.id(), profile.display()))
    } else {
        // Steam passes what follows the // on to the game
        let url = format!("steam://run/{}//+connect {target}/", g.app_id);
        std::process::Command::new("cmd").args(["/C", "start", "", &url]).spawn().map_err(e("asking Steam to start the game"))?;
        Ok(format!("asked Steam to start the game with +connect {target}, profile {}", profile.display()))
    }
}
