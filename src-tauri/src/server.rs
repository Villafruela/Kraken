// Serveur web local pour les joueurs (réseau local) — même protocole que la version macOS :
// GET / (player.html), /events (flux SSE), /a/<asset> (plages), /vendor, /fonts, /i18n ; POST /join, /chat, /move, /avatar, /notes.
// Joueurs : liste (code de reprise, nom, personnage, token) tenue par la page du MJ ; les messages entre joueurs
// ne remontent jamais jusqu'au MJ ; l'historique vit en mémoire jusqu'à la fermeture de l'app.
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use include_dir::{include_dir, Dir};
use serde_json::{json, Value};

use crate::core::{json as js_json, js_str, CoreRef};

pub static WEB: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../web");

#[derive(Clone)]
struct Player { code: String, pid: String, name: String, ch: String, token: Value }
struct Stream { id: u64, token: String, conn: TcpStream }

#[derive(Default)]
struct State {
    board: String,
    allowed: HashSet<String>,
    roster: HashMap<String, Player>,
    order: Vec<String>,
    ready: bool,
    sessions: HashMap<String, String>,
    bad: Vec<Instant>,
    streams: Vec<Stream>,
    chat: Vec<Value>,
    port: u16,
    running: bool,
    error: Option<String>,
}

pub struct PlayerServer {
    core: Mutex<Option<CoreRef>>,
    st: Mutex<State>,
    stop: Mutex<Option<Arc<AtomicBool>>>,
    next_id: AtomicU64,
}

fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

impl PlayerServer {
    pub fn new() -> Arc<PlayerServer> {
        Arc::new(PlayerServer { core: Mutex::new(None), st: Mutex::new(State { board: "{\"items\":[]}".into(), ..Default::default() }), stop: Mutex::new(None), next_id: AtomicU64::new(1) })
    }
    pub fn attach(&self, c: CoreRef) { *self.core.lock().unwrap() = Some(c); }
    fn core(&self) -> Option<CoreRef> { self.core.lock().unwrap().clone() }
    fn js(&self, code: &str) { if let Some(c) = self.core() { c.js(code); } }

    // ---------- démarrage / arrêt ----------

    pub fn configure(self: &Arc<Self>, enabled: bool, port: i64) {
        let p = port.clamp(1024, 65535) as u16;
        if !enabled { self.stop(); self.report(); return; }
        { let s = self.st.lock().unwrap(); if s.running && s.port == p { drop(s); self.report(); return; } }
        self.stop();
        self.st.lock().unwrap().port = p;
        match TcpListener::bind(("0.0.0.0", p)) {
            Ok(l) => {
                let _ = l.set_nonblocking(true);
                let flag = Arc::new(AtomicBool::new(false));
                *self.stop.lock().unwrap() = Some(flag.clone());
                { let mut s = self.st.lock().unwrap(); s.running = true; s.error = None; }
                let me = self.clone();
                let f2 = flag.clone();
                thread::spawn(move || {
                    while !f2.load(Ordering::Relaxed) {
                        match l.accept() {
                            Ok((c, _)) => { let me = me.clone(); let _ = c.set_nonblocking(false); thread::spawn(move || me.serve(c)); }
                            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(25)),
                            Err(_) => thread::sleep(Duration::from_millis(100)),
                        }
                    }
                });
                // battement de cœur : garde les flux ouverts derrière les proxys / la mise en veille du Wi-Fi
                let me = self.clone();
                thread::spawn(move || {
                    while !flag.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_secs(15));
                        if flag.load(Ordering::Relaxed) { break; }
                        me.broadcast_raw(": ping\n\n");
                    }
                });
            }
            Err(e) => {
                let mut s = self.st.lock().unwrap();
                s.running = false;
                s.error = Some(if e.kind() == std::io::ErrorKind::AddrInUse {
                    format!("Le port {p} est déjà utilisé par un autre programme : choisissez-en un autre dans les Réglages.")
                } else { format!("Impossible d’ouvrir le port {p} : {e}") });
            }
        }
        self.report();
    }

    pub fn stop(&self) {
        if let Some(f) = self.stop.lock().unwrap().take() { f.store(true, Ordering::Relaxed); }
        let mut s = self.st.lock().unwrap();
        for st in s.streams.drain(..) { let _ = st.conn.shutdown(Shutdown::Both); }
        s.running = false;
    }

    pub fn local_addresses() -> Vec<String> {
        let mut out = vec![];
        for i in if_addrs::get_if_addrs().unwrap_or_default() {
            if i.is_loopback() { continue; }
            if let std::net::IpAddr::V4(v4) = i.ip() {
                let ip = v4.to_string();
                if !ip.starts_with("169.254.") && !ip.starts_with("172.17.") && !out.contains(&ip) { out.push(ip); }
            }
        }
        out
    }

    pub fn report(&self) {
        let (running, port, error) = { let s = self.st.lock().unwrap(); (s.running, s.port, s.error.clone()) };
        let urls: Vec<String> = Self::local_addresses().iter().map(|a| format!("http://{a}:{port}")).collect();
        let state = json!({ "running": running, "port": port, "urls": urls, "error": error });
        self.js(&format!("window.onNet && onNet({})", js_json(&state)));
    }

    // ---------- côté MJ ----------

    pub fn publish(&self, board: String, assets: Vec<String>) {
        { let mut s = self.st.lock().unwrap(); s.board = board.clone(); s.allowed = assets.into_iter().collect(); }
        self.broadcast("board", &board, |_| true);
    }

    /// Pointeur du MJ sur une image ou une carte dévoilée : { id, fx, fy } ou null
    pub fn pointer(&self, data: &str) {
        if data.len() >= 200 { return; }
        self.broadcast("pointer", data, |_| true);
    }

    pub fn gm_hello(&self) {
        self.report();
        self.push_players_to_gm();
        let hist: Vec<Value> = self.st.lock().unwrap().chat.iter().filter(|m| gm_sees(m)).cloned().collect();
        self.js(&format!("window.onChatHistory && onChatHistory({})", js_json(&Value::Array(hist))));
    }

    pub fn set_roster(&self, list: Vec<Value>) {
        let kicked: Vec<TcpStream>;
        {
            let mut s = self.st.lock().unwrap();
            let mut next = HashMap::new(); let mut ord = vec![];
            for o in list {
                let (Some(code), Some(pid)) = (o["code"].as_str(), o["pid"].as_str()) else { continue };
                if code.is_empty() || next.contains_key(code) { continue; }
                next.insert(code.to_string(), Player { code: code.into(), pid: pid.into(), name: o["name"].as_str().unwrap_or("").into(), ch: o["char"].as_str().unwrap_or("").into(), token: o.get("token").cloned().unwrap_or(Value::Null) });
                ord.push(code.to_string());
            }
            s.roster = next; s.order = ord; s.ready = true;
            // image de pion nouvelle : servie tout de suite (sinon les joueurs la demandent avant la publication et gardent un 404)
            let imgs: Vec<String> = s.roster.values().filter_map(|p| p.token["img"].as_str().filter(|i| i.contains('.')).map(String::from)).collect();
            s.allowed.extend(imgs);
            let roster = s.roster.clone();
            s.sessions.retain(|_, code| roster.contains_key(code));
            let sessions = s.sessions.clone();
            let (keep, gone): (Vec<Stream>, Vec<Stream>) = s.streams.drain(..).partition(|st| sessions.contains_key(&st.token));
            s.streams = keep;
            kicked = gone.into_iter().map(|g| g.conn).collect();
        }
        for mut c in kicked { let _ = c.write_all(b"event: kicked\ndata: {}\n\n"); let _ = c.shutdown(Shutdown::Both); }
        self.players_changed();
    }

    pub fn gm_send(&self, to: &str, text: &str) {
        let t: String = text.chars().take(4000).collect::<String>().trim().to_string();
        if t.is_empty() { return; }
        if to != "*" && !self.st.lock().unwrap().roster.values().any(|p| p.pid == to) { return; }
        self.post(json!({ "from": "gm", "fromName": "Maître de jeu", "fromChar": "", "to": to, "text": t }));
    }

    pub fn clear_chat(&self) {
        self.st.lock().unwrap().chat.clear();
        self.broadcast("history", "[]", |_| true);
        self.js("window.onChatHistory && onChatHistory([])");
    }

    // ---------- messages ----------

    fn post(&self, mut m: Value) {
        m["id"] = Value::String(crate::core::new_id() + &crate::core::new_id()[..4]);
        m["ts"] = json!(now_ms());
        {
            let mut s = self.st.lock().unwrap();
            s.chat.push(m.clone());
            let n = s.chat.len(); if n > 5000 { s.chat.drain(0..n - 5000); }
        }
        let text = js_json(&m);
        let mm = m.clone();
        self.broadcast("chat", &text, move |p| player_sees(&mm, p));
        if gm_sees(&m) { self.js(&format!("window.onChat && onChat({text})")); }
    }

    fn player(s: &State, token: &str) -> Option<Player> { s.sessions.get(token).and_then(|c| s.roster.get(c)).cloned() }

    fn public_players(s: &State) -> Value {
        Value::Array(s.order.iter().filter_map(|c| s.roster.get(c)).map(|p| {
            let online = s.streams.iter().any(|st| s.sessions.get(&st.token) == Some(&p.code));
            json!({ "pid": p.pid, "name": p.name, "char": p.ch, "token": p.token, "online": online })
        }).collect())
    }
    fn players_changed(&self) {
        let list = js_json(&Self::public_players(&self.st.lock().unwrap()));
        self.broadcast("players", &list, |_| true);
        self.js(&format!("window.onPlayers && onPlayers({list})"));
    }
    fn push_players_to_gm(&self) {
        let list = js_json(&Self::public_players(&self.st.lock().unwrap()));
        self.js(&format!("window.onPlayers && onPlayers({list})"));
    }

    fn new_code(s: &State) -> String {
        use rand::seq::SliceRandom; use rand::Rng;
        let letters: Vec<char> = "ABCDEFGHJKLMNPQRSTUVWXYZ".chars().collect();
        let digits: Vec<char> = "23456789".chars().collect();
        let all: Vec<char> = letters.iter().chain(digits.iter()).copied().collect();
        let mut r = rand::thread_rng();
        loop {
            let mut c: Vec<char> = (0..4).map(|_| *all.choose(&mut r).unwrap()).collect();
            if !c.iter().any(|x| x.is_ascii_digit()) { let i = r.gen_range(0..4); c[i] = *digits.choose(&mut r).unwrap(); }
            if !c.iter().any(|x| x.is_ascii_alphabetic()) { let i = r.gen_range(0..4); c[i] = *letters.choose(&mut r).unwrap(); }
            let code: String = c.into_iter().collect();
            if !s.roster.contains_key(&code) { return code; }
        }
    }
    fn new_pid(s: &State) -> String {
        loop { let p = crate::core::new_id(); if !s.roster.values().any(|x| x.pid == p) { return p; } }
    }

    // ---------- flux SSE ----------

    fn broadcast(&self, event: &str, data: &str, who: impl Fn(&Player) -> bool) {
        let msg = format!("event: {event}\ndata: {data}\n\n");
        let mut dead = vec![];
        {
            let mut s = self.st.lock().unwrap();
            let targets: Vec<u64> = s.streams.iter().filter(|st| Self::player(&s, &st.token).map(|p| who(&p)).unwrap_or(false)).map(|st| st.id).collect();
            for st in s.streams.iter_mut() {
                if targets.contains(&st.id) && st.conn.write_all(msg.as_bytes()).is_err() { dead.push(st.id); }
            }
        }
        for id in dead { self.drop_stream(id); }
    }
    fn broadcast_raw(&self, raw: &str) {
        let mut dead = vec![];
        { let mut s = self.st.lock().unwrap(); for st in s.streams.iter_mut() { if st.conn.write_all(raw.as_bytes()).is_err() { dead.push(st.id); } } }
        for id in dead { self.drop_stream(id); }
    }
    fn drop_stream(&self, id: u64) {
        let removed = {
            let mut s = self.st.lock().unwrap();
            let before = s.streams.len();
            s.streams.retain(|st| { if st.id == id { let _ = st.conn.shutdown(Shutdown::Both); false } else { true } });
            before != s.streams.len()
        };
        if removed { self.players_changed(); }
    }

    fn open_stream(self: &Arc<Self>, mut c: TcpStream, token: String) {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-store\r\nConnection: keep-alive\r\nX-Accel-Buffering: no\r\n\r\n";
        if c.write_all(head.as_bytes()).is_err() { return; }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        {
            let mut s = self.st.lock().unwrap();
            if let Some(p) = Self::player(&s, &token) {
                let hello = json!({ "pid": p.pid, "name": p.name, "char": p.ch, "code": p.code, "now": now_ms() });
                let hist: Vec<Value> = s.chat.iter().filter(|m| player_sees(m, &p)).cloned().collect();
                let out = format!("event: hello\ndata: {}\n\nevent: board\ndata: {}\n\nevent: history\ndata: {}\n\n", js_json(&hello), s.board, js_json(&Value::Array(hist)));
                let _ = c.write_all(out.as_bytes());
            }
            if let Ok(w) = c.try_clone() { s.streams.push(Stream { id, token, conn: w }); }
        }
        self.players_changed();
        // fin du flux : le navigateur ferme la connexion
        let mut buf = [0u8; 1024];
        loop { match c.read(&mut buf) { Ok(0) | Err(_) => break, Ok(_) => {} } }
        self.drop_stream(id);
    }

    // ---------- HTTP ----------

    fn serve(self: &Arc<Self>, mut c: TcpStream) {
        let _ = c.set_read_timeout(Some(Duration::from_secs(20)));
        let mut buf: Vec<u8> = Vec::with_capacity(4096);
        let mut tmp = [0u8; 16384];
        let (head_end, method, target, headers) = loop {
            match c.read(&mut tmp) {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
            }
            if buf.len() > 256 * 1024 { respond(&mut c, "413 Payload Too Large", "text/plain", b"trop gros", "no-store", ""); return; }
            if let Some(i) = find(&buf, b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..i]).to_string();
                let mut lines = head.split("\r\n");
                let req: Vec<String> = lines.next().unwrap_or("").split(' ').map(String::from).collect();
                let mut h = HashMap::new();
                for l in lines { if let Some((k, v)) = l.split_once(':') { h.insert(k.trim().to_lowercase(), v.trim().to_string()); } }
                if req.len() < 2 { return; }
                break (i + 4, req[0].clone(), req[1].clone(), h);
            }
        };
        let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0).min(256 * 1024);
        while buf.len() < head_end + len {
            match c.read(&mut tmp) { Ok(0) | Err(_) => return, Ok(n) => buf.extend_from_slice(&tmp[..n]) }
        }
        let body = buf[head_end..head_end + len].to_vec();
        let _ = c.set_read_timeout(None);
        self.handle(c, &method, &target, &body, &headers);
    }

    fn handle(self: &Arc<Self>, mut c: TcpStream, method: &str, target: &str, body: &[u8], headers: &HashMap<String, String>) {
        let (raw_path, qs) = target.split_once('?').unwrap_or((target, ""));
        let path = percent_encoding::percent_decode_str(raw_path).decode_utf8_lossy().to_string();
        let query: HashMap<String, String> = qs.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), percent_encoding::percent_decode_str(&v.replace('+', " ")).decode_utf8_lossy().to_string())).collect();
        let j: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let rj = |c: &mut TcpStream, v: Value, status: &str| respond(c, status, "application/json; charset=utf-8", js_json(&v).as_bytes(), "no-store", "");

        match (method, path.as_str()) {
            ("GET", "/") | ("GET", "/index.html") => serve_static(&mut c, "player.html", "no-store",
                "Content-Security-Policy: default-src 'self'; img-src 'self' data: https:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'self'; media-src 'self' https: http: blob:; frame-src https:\r\n"),
            ("GET", "/events") => {
                let t = query.get("t").cloned().unwrap_or_default();
                let known = Self::player(&self.st.lock().unwrap(), &t).is_some();
                if !known { respond(&mut c, "404 Not Found", "text/plain", b"inconnu", "no-store", ""); return; }
                self.open_stream(c, t);
            }
            ("POST", "/join") => {
                let t = j["t"].as_str().unwrap_or("").to_string();
                if t.len() < 16 || t.len() > 64 { rj(&mut c, json!({"error": "jeton"}), "400 Bad Request"); return; }
                let mut joined: Option<Value> = None;
                let reply = {
                    let mut s = self.st.lock().unwrap();
                    if !s.ready { (json!({"error": "attente"}), "503 Service Unavailable") }
                    else if let Some(raw) = j["code"].as_str() {
                        s.bad.retain(|i| i.elapsed() < Duration::from_secs(60));
                        if s.bad.len() >= 30 { (json!({"error": "essais"}), "429 Too Many Requests") }
                        else {
                            let code: String = raw.to_uppercase().chars().filter(|ch| ch.is_alphanumeric()).collect();
                            match s.roster.get(&code).cloned() {
                                None => { s.bad.push(Instant::now()); (json!({"error": "code"}), "404 Not Found") }
                                Some(p) => { s.sessions.insert(t.clone(), code); (json!({"pid": p.pid, "code": p.code, "name": p.name, "char": p.ch}), "200 OK") }
                            }
                        }
                    } else {
                        let name = clean(j["name"].as_str(), 40); let ch = clean(j["char"].as_str(), 40);
                        if name.is_empty() { (json!({"error": "nom"}), "400 Bad Request") }
                        else {
                            let p = Player { code: Self::new_code(&s), pid: Self::new_pid(&s), name: name.clone(), ch: ch.clone(), token: Value::Null };
                            s.roster.insert(p.code.clone(), p.clone()); s.order.push(p.code.clone()); s.sessions.insert(t.clone(), p.code.clone());
                            joined = Some(json!({"code": p.code, "pid": p.pid, "name": name, "char": ch}));
                            (json!({"pid": p.pid, "code": p.code, "name": name, "char": ch, "isNew": true}), "200 OK")
                        }
                    }
                };
                let ok = reply.1 == "200 OK";
                rj(&mut c, reply.0, reply.1);
                if let Some(jn) = joined { self.js(&format!("window.onPlayerJoined && onPlayerJoined({})", js_json(&jn))); }
                if ok { self.players_changed(); }
            }
            ("POST", "/chat") => {
                let p = Self::player(&self.st.lock().unwrap(), j["t"].as_str().unwrap_or(""));
                let Some(p) = p else { rj(&mut c, json!({"error": "inconnu"}), "403 Forbidden"); return };
                let to = j["to"].as_str().unwrap_or("").to_string();
                let text: String = j["text"].as_str().unwrap_or("").chars().take(4000).collect::<String>().trim().to_string();
                let ok_to = to == "gm" || to == "all" || (to != p.pid && self.st.lock().unwrap().roster.values().any(|x| x.pid == to));
                if !ok_to || text.is_empty() { rj(&mut c, json!({"error": "message"}), "400 Bad Request"); return; }
                rj(&mut c, json!({"ok": true}), "200 OK");
                self.post(json!({ "from": p.pid, "fromName": p.name, "fromChar": p.ch, "to": to, "text": text }));
            }
            ("POST", "/move") => {
                let p = Self::player(&self.st.lock().unwrap(), j["t"].as_str().unwrap_or(""));
                let Some(p) = p else { rj(&mut c, json!({"error": "inconnu"}), "403 Forbidden"); return };
                if j["remove"].as_bool() == Some(true) {   // le joueur retire son pion
                    if let Some(map) = j["map"].as_str().filter(|m| m.len() <= 64) {
                        rj(&mut c, json!({"ok": true}), "200 OK");
                        self.js(&format!("window.onTokenMove && onTokenMove({})", js_json(&json!([p.pid, map, null, null]))));
                        return;
                    }
                }
                let (Some(map), Some(col), Some(row)) = (j["map"].as_str(), j["c"].as_i64(), j["r"].as_i64()) else { rj(&mut c, json!({"error": "case"}), "400 Bad Request"); return };
                if map.len() > 64 { rj(&mut c, json!({"error": "case"}), "400 Bad Request"); return; }
                rj(&mut c, json!({"ok": true}), "200 OK");
                self.js(&format!("window.onTokenMove && onTokenMove({})", js_json(&json!([p.pid, map, col, row]))));
            }
            ("POST", "/avatar") => {
                // image du pion choisie par le joueur : JPEG carré préparé par sa page (ou null pour la retirer)
                let p = Self::player(&self.st.lock().unwrap(), j["t"].as_str().unwrap_or(""));
                let Some(p) = p else { rj(&mut c, json!({"error": "inconnu"}), "403 Forbidden"); return };
                match j.get("img") {
                    None | Some(Value::Null) => self.js(&format!("window.onPlayerAvatar && onPlayerAvatar({})", js_json(&json!([p.pid, null])))),
                    Some(v) => {
                        let b = v.as_str().unwrap_or("");
                        let ok = b.len() <= 200_000 && crate::media::b64decode(b).map(|d| d.starts_with(&[0xFF, 0xD8, 0xFF])).unwrap_or(false);
                        if !ok { rj(&mut c, json!({"error": "image"}), "400 Bad Request"); return; }
                        self.js(&format!("window.onPlayerAvatar && onPlayerAvatar({})", js_json(&json!([p.pid, b]))));
                    }
                }
                rj(&mut c, json!({"ok": true}), "200 OK");
            }
            ("POST", p) if p.starts_with("/notes") => {
                let pl = Self::player(&self.st.lock().unwrap(), j["t"].as_str().unwrap_or(""));
                let Some(pl) = pl else { rj(&mut c, json!({"error": "inconnu"}), "403 Forbidden"); return };
                let r = match self.core() { Some(core) => notes_api(&core, &pl.name, &pl.code, &p[6..], &j), None => json!({"error": "action"}) };
                let st = if r.get("error").is_some() { "400 Bad Request" } else { "200 OK" };
                rj(&mut c, r, st);
            }
            ("GET", "/i18n") => {
                // langue de l'interface choisie par le MJ (ou celle demandée) : { lang, locale, strings }
                let Some(core) = self.core() else { rj(&mut c, json!({"lang": "GB_en", "locale": "en-GB", "strings": {}}), "200 OK"); return };
                let l = query.get("l").filter(|l| core.i18n.contains_key(*l)).cloned().unwrap_or_else(|| core.ui_lang.lock().unwrap().clone());
                let loc = core.i18n_langs.iter().find(|x| x[0] == l).map(|x| x[2].clone()).unwrap_or_else(|| "en-GB".into());
                rj(&mut c, json!({"lang": l, "locale": loc, "strings": core.i18n.get(&l).cloned().unwrap_or_default()}), "200 OK");
            }
            ("GET", "/i18n.js") => serve_static(&mut c, "i18n.js", "no-store", ""),
            ("GET", p) if p.starts_with("/a/") => {
                let name = &p[3..];
                // page d'un PDF montrée par le MJ : servie en image, et seulement cette page (« fichier.pdf#page » dans
                // allowed) ; le PDF lui-même n'est jamais servi
                if name.to_lowercase().ends_with(".pdf") {
                    if let Some(pg) = query.get("p").and_then(|v| v.parse::<i64>().ok()) {
                        let w = query.get("w").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1400).clamp(200, 1600);
                        let ok = self.st.lock().unwrap().allowed.contains(&format!("{name}#{pg}"));
                        let png = if ok { self.core().and_then(|core| crate::media::pdf_thumb(&core, name, pg, w)) } else { None };
                        match png {
                            Some(png) => respond(&mut c, "200 OK", "image/png", &png, "private, max-age=86400", ""),
                            None => respond(&mut c, "404 Not Found", "text/plain", b"", "no-store", ""),
                        }
                        return;
                    }
                }
                let allowed = self.st.lock().unwrap().allowed.contains(name);
                let file = if allowed { self.core().and_then(|core| core.locate_asset(name)) } else { None };
                let Some(file) = file else { respond(&mut c, "404 Not Found", "text/plain", b"", "no-store", ""); return };
                send_file(&mut c, &file, headers.get("range").map(|s| s.as_str()), 8 << 20, "private, max-age=86400", "");
            }
            ("GET", p) if p.starts_with("/vendor/") || p.starts_with("/fonts/") => serve_static(&mut c, &p[1..], "max-age=86400", ""),
            ("GET", "/favicon.ico") => respond(&mut c, "204 No Content", "text/plain", b"", "no-store", ""),
            _ => respond(&mut c, "404 Not Found", "text/plain; charset=utf-8", "Introuvable".as_bytes(), "no-store", ""),
        }
    }
}

fn gm_sees(m: &Value) -> bool { m["to"] == "gm" || m["from"] == "gm" }
fn player_sees(m: &Value, p: &Player) -> bool {
    let from = m["from"].as_str().unwrap_or(""); let to = m["to"].as_str().unwrap_or("");
    from == p.pid || to == p.pid || to == "all" || to == "*"
}
fn clean(s: Option<&str>, max: usize) -> String { s.unwrap_or("").replace('\n', " ").trim().chars().take(max).collect() }
fn find(h: &[u8], n: &[u8]) -> Option<usize> { h.windows(n.len()).position(|w| w == n) }

pub fn mime_of(path: &std::path::Path) -> String {
    mime_guess::from_path(path).first().map(|m| m.essence_str().to_string()).unwrap_or_else(|| "application/octet-stream".into())
}

fn respond(c: &mut TcpStream, status: &str, ty: &str, body: &[u8], cache: &str, extra: &str) {
    let h = format!("HTTP/1.1 {status}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n{extra}\r\n", body.len());
    let _ = c.write_all(h.as_bytes()); let _ = c.write_all(body); let _ = c.flush();
    let _ = c.shutdown(Shutdown::Write);
}

fn serve_static(c: &mut TcpStream, rel: &str, cache: &str, extra: &str) {
    let ok = !rel.is_empty() && rel.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && p.chars().all(|ch| ch.is_ascii_alphanumeric() || "._-".contains(ch)));
    let Some(f) = (if ok { WEB.get_file(rel) } else { None }) else { respond(c, "404 Not Found", "text/plain", b"", "no-store", ""); return };
    let mut mime = mime_of(std::path::Path::new(rel));
    if ["text/html", "text/css", "text/javascript", "application/javascript"].contains(&mime.as_str()) { mime += "; charset=utf-8"; }
    respond(c, "200 OK", &mime, f.contents(), cache, extra);
}

/// En-tête « Range: bytes=a-b » -> (début, fin) inclus ; une plage ouverte est limitée à max_chunk octets
pub fn byte_range(h: Option<&str>, total: u64, max_chunk: u64) -> Option<(u64, u64)> {
    let h = h?; if !h.starts_with("bytes=") || total == 0 { return None; }
    let spec = h[6..].split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    let (s, mut e) = if a.is_empty() {
        let n: u64 = b.parse().ok()?; if n == 0 { return None; } (total.saturating_sub(n), total - 1)
    } else {
        let s: u64 = a.parse().ok()?; (s, b.parse().unwrap_or(total - 1))
    };
    e = e.min(total - 1).min(s + max_chunk - 1);
    (s <= e).then_some((s, e))
}

fn send_file(c: &mut TcpStream, file: &std::path::Path, range: Option<&str>, max_chunk: u64, cache: &str, extra: &str) {
    let Ok(mut f) = std::fs::File::open(file) else { respond(c, "404 Not Found", "text/plain", b"", "no-store", ""); return };
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = mime_of(file);
    if let Some((s, e)) = byte_range(range, total, max_chunk) {
        let mut data = Vec::with_capacity((e - s + 1) as usize);
        let _ = f.seek(SeekFrom::Start(s));
        let _ = (&mut f).take(e - s + 1).read_to_end(&mut data);
        if data.is_empty() { respond(c, "416 Range Not Satisfiable", "text/plain", b"", "no-store", ""); return; }
        let ex = format!("Accept-Ranges: bytes\r\nContent-Range: bytes {s}-{}/{total}\r\n{extra}", s + data.len() as u64 - 1);
        respond(c, "206 Partial Content", &mime, &data, cache, &ex);
    } else {
        let mut data = vec![]; let _ = f.read_to_end(&mut data);
        respond(c, "200 OK", &mime, &data, cache, &format!("Accept-Ranges: bytes\r\n{extra}"));
    }
}

// ---------- lecteurs intégrés (YouTube, Vimeo, Dailymotion) servis sur http://127.0.0.1 ----------
// (la page de l'app n'envoie pas de Referer valable : YouTube refuserait la lecture, erreur 153)

pub struct EmbedHost { port: Mutex<u16> }

const EMBED_ALLOWED: [&str; 4] = ["https://www.youtube-nocookie.com/embed/", "https://www.youtube.com/embed/", "https://player.vimeo.com/video/", "https://www.dailymotion.com/embed/video/"];

impl EmbedHost {
    pub fn new() -> Arc<EmbedHost> { Arc::new(EmbedHost { port: Mutex::new(0) }) }
    pub fn start(self: &Arc<Self>, core: CoreRef) {
        let mut p = self.port.lock().unwrap();
        if *p == 0 {
            let Ok(l) = TcpListener::bind(("127.0.0.1", 0)) else { return };
            *p = l.local_addr().map(|a| a.port()).unwrap_or(0);
            let port = *p;
            thread::spawn(move || {
                for c in l.incoming().flatten() { thread::spawn(move || embed_serve(c, port)); }
            });
        }
        core.js(&format!("window.setEmbedBase && setEmbedBase({})", js_str(&format!("http://127.0.0.1:{}", *p))));
    }
}

fn embed_serve(mut c: TcpStream, port: u16) {
    let _ = c.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buf = [0u8; 16384];
    let n = c.read(&mut buf).unwrap_or(0);
    let head = String::from_utf8_lossy(&buf[..n]).to_string();
    let target = head.split(' ').nth(1).unwrap_or("/").to_string();
    let (mut status, mut body, mut ty) = ("404 Not Found", "Introuvable".to_string(), "text/plain; charset=utf-8");
    if let Ok(u) = url::Url::parse(&format!("http://x{target}")) {
        if u.path() == "/embed" {
            if let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "u") {
                let v = v.to_string();
                if EMBED_ALLOWED.iter().any(|a| v.starts_with(a)) && !v.contains('"') && !v.contains('<') {
                    let origin: String = url::form_urlencoded::byte_serialize(format!("http://127.0.0.1:{port}").as_bytes()).collect();
                    let src = format!("{v}{}playsinline=1&origin={origin}", if v.contains('?') { "&" } else { "?" });
                    status = "200 OK"; ty = "text/html; charset=utf-8";
                    body = format!("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"referrer\" content=\"strict-origin-when-cross-origin\">\
<style>html,body{{margin:0;height:100%;background:#000;overflow:hidden}}iframe{{border:0;width:100%;height:100%;display:block}}</style></head>\
<body><iframe src=\"{}\" allow=\"autoplay; fullscreen; encrypted-media; picture-in-picture\" allowfullscreen referrerpolicy=\"strict-origin-when-cross-origin\"></iframe></body></html>", src.replace('&', "&amp;"));
                }
            }
        }
    }
    let h = format!("HTTP/1.1 {status}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nConnection: close\r\n\r\n", body.len());
    let _ = c.write_all(h.as_bytes()); let _ = c.write_all(body.as_bytes());
}

// ---------- notes des joueurs : « <dossier du tableau>/joueurs/<Nom>_<CODE>/[<dossier>/]<note>.md » ----------

/// Dossier des notes d'un joueur, renommé si le joueur a changé de nom
fn notes_dir(core: &crate::core::Core, name: &str, code: &str, create: bool) -> Option<std::path::PathBuf> {
    let root = core.assets_dir().join("joueurs");
    let want = root.join(format!("{}_{code}", crate::core::portable_name(name, "Joueur")));
    let found = std::fs::read_dir(&root).ok().and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| {
        let n = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        n.ends_with(&format!("_{code}")) || n == code
    }));
    if let Some(f) = found {
        if f != want && !want.exists() && std::fs::rename(&f, &want).is_ok() { return Some(want); }
        return Some(f);
    }
    if !create { return None; }
    std::fs::create_dir_all(&want).ok()?;
    Some(want)
}
/// Nom de dossier ou de note reçu de la page : "" (racine) ou un nom portable
fn part(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    if s.is_empty() { return Some(String::new()); }
    (s == crate::core::portable_name(s, "") && !s.starts_with('.')).then(|| s.to_string())
}
fn unique(dir: &std::path::Path, base: &str, ext: &str) -> std::path::PathBuf {
    let mut u = dir.join(format!("{base}{ext}")); let mut i = 2;
    while u.exists() { u = dir.join(format!("{base}_{i}{ext}")); i += 1; }
    u
}

/// /notes (liste), /notes/read, /notes/write, /notes/op (newNote, newDir, renameNote, moveNote, deleteNote, renameDir, deleteDir)
fn notes_api(core: &crate::core::Core, pname: &str, code: &str, action: &str, j: &Value) -> Value {
    use std::fs;
    let Some(root) = notes_dir(core, pname, code, !action.is_empty()) else { return json!({"dirs": [], "notes": []}) };
    let dir = part(&j["dir"]); let name = part(&j["name"]);
    let dir_url = dir.as_ref().map(|d| if d.is_empty() { root.clone() } else { root.join(d) });
    let note_url = name.as_ref().filter(|n| !n.is_empty()).and_then(|n| dir_url.as_ref().map(|d| d.join(format!("{n}.md"))));
    let trash = |u: &std::path::Path| {   // gardé de côté pendant la session, puis corbeille
        let rd = root.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        let hold_dir = core.removed_dir().join("joueurs").join(rd);
        let ext = u.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let stem = u.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        let hold = unique(&hold_dir, &stem, &ext);
        let _ = fs::create_dir_all(&hold_dir);
        let _ = crate::core::move_path(u, &hold);
    };
    let stem = |p: &std::path::Path| p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let fname = |p: &std::path::Path| p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    match action {
        "" => {
            let mut dirs: Vec<String> = vec![]; let mut notes: Vec<Value> = vec![];
            fn scan(u: &std::path::Path, d: &str, dirs: &mut Vec<String>, notes: &mut Vec<Value>) {
                let Ok(rd) = std::fs::read_dir(u) else { return };
                for e in rd.flatten() {
                    let f = e.path(); let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with('.') { continue; }
                    if f.is_dir() { if d.is_empty() { dirs.push(n.clone()); scan(&f, &n, dirs, notes); } }
                    else if f.extension().map(|x| x.eq_ignore_ascii_case("md")).unwrap_or(false) {
                        let m = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or_else(now_ms);
                        notes.push(json!({"dir": d, "name": f.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(), "mtime": m}));
                    }
                }
            }
            scan(&root, "", &mut dirs, &mut notes);
            dirs.sort_by_key(|a| a.to_lowercase());
            json!({"dirs": dirs, "notes": notes, "folder": fname(&root)})
        }
        "/read" => match note_url.and_then(|u| fs::read_to_string(u).ok()) { Some(t) => json!({"text": t}), None => json!({"error": "note"}) },
        "/write" => {
            let (Some(u), Some(t)) = (note_url, j["text"].as_str()) else { return json!({"error": "note"}) };
            if !u.is_file() || t.len() > 200_000 { return json!({"error": "note"}); }
            if crate::atomic_write(&u, t.as_bytes()).is_err() { return json!({"error": "écriture"}); }
            json!({"ok": true})
        }
        "/op" => {
            let op = j["op"].as_str().unwrap_or("");
            let new_name = crate::core::portable_name(j["newName"].as_str().unwrap_or(""), "");
            match op {
                "newNote" => {
                    let Some(d) = dir_url.filter(|d| d.is_dir()) else { return json!({"error": "dossier"}) };
                    let base = if new_name.is_empty() { crate::core::portable_name(&core.l("Nouvelle note"), "Note") } else { new_name };
                    let u = unique(&d, &base, ".md");
                    if fs::write(&u, b"").is_err() { return json!({"error": "écriture"}); }
                    json!({"name": stem(&u)})
                }
                "newDir" => {
                    let base = if new_name.is_empty() { crate::core::portable_name(&core.l("Nouveau dossier"), "Dossier") } else { new_name };
                    let u = unique(&root, &base, "");
                    if fs::create_dir(&u).is_err() { return json!({"error": "écriture"}); }
                    json!({"dir": fname(&u)})
                }
                "renameNote" | "moveNote" => {
                    let Some(u) = note_url.filter(|u| u.is_file()) else { return json!({"error": "note"}) };
                    let to = if op == "moveNote" { part(&j["to"]) } else { dir.clone() };
                    let Some(td) = to else { return json!({"error": "dossier"}) };
                    let tu = if td.is_empty() { root.clone() } else { root.join(&td) };
                    if !tu.is_dir() { return json!({"error": "dossier"}); }
                    let base = if op == "renameNote" { new_name } else { stem(&u) };
                    if base.is_empty() { return json!({"error": "nom"}); }
                    if tu.join(format!("{base}.md")) == u { return json!({"name": base, "dir": td}); }
                    let dest = unique(&tu, &base, ".md");
                    if fs::rename(&u, &dest).is_err() { return json!({"error": "écriture"}); }
                    json!({"name": stem(&dest), "dir": td})
                }
                "deleteNote" => {
                    let Some(u) = note_url.filter(|u| u.is_file()) else { return json!({"error": "note"}) };
                    trash(&u); json!({"ok": true})
                }
                "renameDir" => {
                    let (Some(d), Some(u)) = (dir.clone().filter(|d| !d.is_empty()), dir_url.filter(|u| u.is_dir())) else { return json!({"error": "dossier"}) };
                    if new_name.is_empty() { return json!({"error": "dossier"}); }
                    if new_name == d { return json!({"dir": d}); }
                    let dest = unique(&root, &new_name, "");
                    if fs::rename(&u, &dest).is_err() { return json!({"error": "écriture"}); }
                    json!({"dir": fname(&dest)})
                }
                "deleteDir" => {   // ses notes reviennent à la racine
                    let Some(u) = dir_url.filter(|u| u.is_dir() && dir.as_deref().map(|d| !d.is_empty()).unwrap_or(false)) else { return json!({"error": "dossier"}) };
                    if let Ok(rd) = fs::read_dir(&u) {
                        for e in rd.flatten() {
                            let f = e.path();
                            if f.extension().map(|x| x.eq_ignore_ascii_case("md")).unwrap_or(false) { let _ = fs::rename(&f, unique(&root, &stem(&f), ".md")); }
                        }
                    }
                    trash(&u); json!({"ok": true})
                }
                _ => json!({"error": "op"}),
            }
        }
        _ => json!({"error": "action"}),
    }
}
