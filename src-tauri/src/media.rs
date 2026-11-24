// Médias et fichiers : images, sons, vidéos (ffmpeg), PDF (poppler-utils), archives .zip, migration des tableaux,
// export de playlists vers un autre tableau, capture d'une zone de l'écran (portail XDG, sinon outils classiques).
// Mêmes rappels vers la page que sur macOS.
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::core::{canon, core, js_str, json as js_json, json_quote, move_path, new_id, output, portable_name, run, which, Core, CoreRef};
use crate::fp;

const IMAGE_EXT: [&str; 10] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "avif", "tif", "tiff"];
const AUDIO_EXT: [&str; 8] = ["mp3", "ogg", "oga", "wav", "flac", "m4a", "aac", "opus"];
const VIDEO_EXT: [&str; 14] = ["mp4", "m4v", "mov", "webm", "mkv", "avi", "mpg", "mpeg", "wmv", "flv", "ogv", "3gp", "ts", "mts"];
const WEB_VIDEO: [&str; 4] = ["mp4", "m4v", "mov", "webm"];

pub fn b64decode(s: &str) -> Option<Vec<u8>> {
    let mut map = [255u8; 256];
    for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().enumerate() { map[*c as usize] = i as u8; }
    map[b'-' as usize] = 62; map[b'_' as usize] = 63;
    let mut out = Vec::with_capacity(s.len() * 3 / 4); let mut acc = 0u32; let mut n = 0;
    for b in s.bytes() {
        if b == b'=' { break; }
        let v = map[b as usize]; if v == 255 { continue; }
        acc = (acc << 6) | v as u32; n += 1;
        if n == 4 { out.extend_from_slice(&[(acc >> 16) as u8, (acc >> 8) as u8, acc as u8]); acc = 0; n = 0; }
    }
    match n { 2 => out.push((acc >> 4) as u8), 3 => { out.push((acc >> 10) as u8); out.push((acc >> 2) as u8); } _ => {} }
    Some(out)
}

fn ext_of(p: &Path, def: &str) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).filter(|e| !e.is_empty()).unwrap_or_else(|| def.into()) }
fn stem_of(p: &Path) -> String { p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() }
fn file_name(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }

pub fn xdg_open(target: &str) { let t = target.to_string(); std::thread::spawn(move || { run("xdg-open", &[&t]); }); }

/// Montre un fichier dans le gestionnaire de fichiers (sélectionné si possible)
pub fn reveal(p: &Path) {
    let uri = url::Url::from_file_path(p).map(|u| u.to_string()).unwrap_or_default();
    let dir = if p.is_dir() { p.to_path_buf() } else { p.parent().map(Path::to_path_buf).unwrap_or_default() };
    std::thread::spawn(move || {
        let ok = run("gdbus", &["call", "--session", "--dest", "org.freedesktop.FileManager1", "--object-path", "/org/freedesktop/FileManager1",
            "--method", "org.freedesktop.FileManager1.ShowItems", &format!("['{uri}']"), ""]);
        if !ok { run("xdg-open", &[&dir.to_string_lossy()]); }
    });
}

fn image_size(p: &Path) -> (u64, u64) {
    if let Ok(s) = imagesize::size(p) { return (s.width.max(1) as u64, s.height.max(1) as u64); }
    // SVG : attributs width/height ou viewBox
    if let Ok(t) = fs::read_to_string(p) {
        let num = |k: &str| t.find(&format!("{k}=\"")).and_then(|i| t[i + k.len() + 2..].split('"').next()).and_then(|v| v.trim_end_matches("px").parse::<f64>().ok());
        if let (Some(w), Some(h)) = (num("width"), num("height")) { return (w.max(1.) as u64, h.max(1.) as u64); }
        if let Some(vb) = t.find("viewBox=\"").and_then(|i| t[i + 9..].split('"').next()) {
            let v: Vec<f64> = vb.split([' ', ',']).filter_map(|x| x.parse().ok()).collect();
            if v.len() == 4 { return (v[2].max(1.) as u64, v[3].max(1.) as u64); }
        }
    }
    (1, 1)
}

/// Copie une image dans le dossier des médias, sous son nom d'origine rendu portable : { name, w, h }
fn copy_image(c: &Core, src: &Path) -> Option<Value> {
    let name = c.new_media_name(&stem_of(src), &ext_of(src, "png"), "", "image", &[]);
    let dest = c.new_asset_url(&name).ok()?;
    fs::copy(src, &dest).ok()?;
    let (w, h) = image_size(&dest);
    Some(json!({ "name": name, "w": w, "h": h }))
}

pub fn import_images(app: &AppHandle, x: f64, y: f64, replace: Option<String>) {
    let c = core(app);
    let multi = replace.is_none();
    let d = app.dialog().file().set_title(c.l(if multi { "Importer des images" } else { "Remplacer l’image" })).add_filter("Images", &IMAGE_EXT);
    let done = move |paths: Vec<PathBuf>| {
        let mut refs = vec![]; let mut failed = vec![];
        for p in &paths { match copy_image(&c, p) { Some(r) => refs.push(r), None => failed.push(file_name(p)) } }
        if !refs.is_empty() {
            let rep = replace.as_deref().map(js_str).unwrap_or_else(|| "null".into());
            c.js(&format!("addImageRefs({}, {x}, {y}, {rep})", js_json(&Value::Array(refs))));
        }
        if !failed.is_empty() { c.toast(&c.lv("Import impossible : {fichiers}", &[("fichiers", failed.join(", "))])); }
    };
    if multi { d.pick_files(move |ps| done(ps.unwrap_or_default().into_iter().filter_map(fp).collect())); }
    else { d.pick_file(move |p| done(p.and_then(fp).into_iter().collect())); }
}

pub fn pick_image(app: &AppHandle, key: String) {
    let c = core(app);
    app.dialog().file().set_title(c.l(if key == "map" { "Choisir l’image de la carte" } else { "Choisir une image" })).add_filter("Images", &IMAGE_EXT)
        .pick_file(move |p| {
            let Some(src) = p.and_then(fp) else { return };
            match copy_image(&c, &src) {
                Some(r) => c.js(&format!("onPickedImage({}, {}, {}, {})", js_str(&key), js_str(r["name"].as_str().unwrap_or("")), r["w"], r["h"])),
                None => c.toast(&c.lv("Import impossible : {fichiers}", &[("fichiers", file_name(&src))])),
            }
        });
}

// ---------- audio ----------

/// Sons copiés dans « audio/ » sous leur nom (ou liés : « ext:<chemin> ») ; durées mesurées par la page avant l'ajout
pub fn import_audio(app: &AppHandle, target: String, link: bool) {
    let c = core(app);
    let title = if target.starts_with("pl:") { "Ajouter des morceaux à la playlist" } else if target.starts_with("pad:") { "Choisir le bruitage du pad" } else { "Charger des bruitages dans les pads" };
    let mut d = app.dialog().file().set_title(c.l(title)).add_filter("Audio", &AUDIO_EXT);
    if let Some(b) = c.audio_lib.lock().unwrap().clone() { d = d.set_directory(b); }
    d.pick_files(move |ps| {
            let mut refs: Vec<Value> = vec![]; let mut failed = vec![];
            for src in ps.unwrap_or_default().into_iter().filter_map(fp) {
                // dans la bibliothèque partagée : jamais copié, lié de façon portable
                if let Some(r) = c.lib_ref(&src) { refs.push(json!({ "file": r, "title": stem_of(&src), "dur": 0 })); continue; }
                if link { refs.push(json!({ "file": format!("ext:{}", src.to_string_lossy()), "title": stem_of(&src), "dur": 0 })); continue; }
                let taken: Vec<String> = refs.iter().filter_map(|r| r["file"].as_str().map(String::from)).collect();
                let name = c.new_audio_name(&stem_of(&src), &ext_of(&src, "mp3"), &taken);
                match c.new_asset_url(&name).and_then(|d| fs::copy(&src, d)) {
                    Ok(_) => refs.push(json!({ "file": name, "title": stem_of(&src), "dur": 0 })),
                    Err(_) => failed.push(file_name(&src)),
                }
            }
            if !refs.is_empty() { c.js(&format!("__krakenAddAudio({}, {})", js_str(&target), js_json(&Value::Array(refs)))); }
            if !failed.is_empty() { c.toast(&c.lv("Import impossible : {fichiers}", &[("fichiers", failed.join(", "))])); }
        });
}

// ---------- bibliothèque audio partagée (Réglages › Audio) ----------
// Un dossier commun à tous les tableaux : un morceau qui s'y trouve est référencé « lib:<chemin relatif> » et n'est
// jamais copié dans le dossier d'un tableau. Relatif : la bibliothèque peut changer de place, il suffit de la désigner à nouveau.

const LIB_EXT: [&str; 11] = ["mp3", "m4a", "aac", "wav", "aif", "aiff", "flac", "ogg", "oga", "opus", "caf"];

pub fn pick_audio_lib(app: &AppHandle) {
    let c = core(app);
    let mut d = app.dialog().file().set_title(c.l("Bibliothèque audio partagée"));
    if let Some(b) = c.audio_lib.lock().unwrap().clone() { d = d.set_directory(b); }
    d.pick_folder(move |p| { if let Some(p) = p.and_then(fp) { c.js(&format!("onAudioLibPicked({})", js_str(&p.to_string_lossy()))); } });
}

fn hidden(p: &Path) -> bool { p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true) }

/// Fichiers de la bibliothèque (récursif, fichiers cachés exclus) : (chemin relatif, chemin), triés
fn lib_walk(root: &Path, exts: &[&str]) -> Vec<(String, PathBuf)> {
    fn go(dir: &Path, root: &Path, exts: &[&str], out: &mut Vec<(String, PathBuf)>, depth: usize) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if hidden(&p) { continue; }
            if p.is_dir() { if depth > 0 { go(&p, root, exts, out, depth - 1); } continue; }
            if exts.contains(&ext_of(&p, "").as_str()) {
                if let Ok(r) = p.strip_prefix(root) { out.push((r.to_string_lossy().to_string(), p.clone())); }
            }
        }
    }
    let root = canon(root);
    let mut out = vec![];
    go(&root, &root, exts, &mut out, 12);
    out.sort_by_key(|(r, _)| r.to_lowercase());
    out
}

/// Contenu de la bibliothèque : un groupe par dossier contenant des fichiers audio, plus les playlists .m3u/.m3u8
/// -> onAudioLib({ root, groups: [{ name, rel, kind: "dir"|"m3u", files: [rel] }] }) ; root vide si pas de bibliothèque
pub fn list_audio_lib(c: &CoreRef) {
    let Some(base) = c.audio_lib.lock().unwrap().clone() else { c.js("onAudioLib({\"root\":\"\",\"groups\":[]})"); return };
    let c = c.clone();
    std::thread::spawn(move || {
        let root = base.to_string_lossy().to_string();
        if !base.is_dir() { c.js(&format!("onAudioLib({})", js_json(&json!({ "root": root, "missing": true, "groups": [] })))); return; }
        let mut groups: Vec<Value> = vec![];
        let mut order: Vec<String> = vec![]; let mut by_dir: std::collections::HashMap<String, Vec<String>> = Default::default();
        for (rel, _) in lib_walk(&base, &LIB_EXT) {
            let dir = Path::new(&rel).parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
            if !by_dir.contains_key(&dir) { order.push(dir.clone()); }
            by_dir.entry(dir).or_default().push(rel);
        }
        for d in order {
            let name = Path::new(&d).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            groups.push(json!({ "name": name, "rel": d, "kind": "dir", "files": by_dir.remove(&d).unwrap_or_default() }));
        }
        // playlists : lignes = chemins (relatifs au fichier .m3u ou absolus), gardés s'ils sont dans la bibliothèque
        for (rel, u) in lib_walk(&base, &["m3u", "m3u8"]) {
            let Ok(bytes) = fs::read(&u) else { continue };
            let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
            let mut files = vec![];
            for line in text.lines() {
                let l = line.trim();
                if l.is_empty() || l.starts_with('#') || l.contains("://") { continue; }
                let f = if l.starts_with('/') { PathBuf::from(l) } else { u.parent().unwrap_or(Path::new("/")).join(l) };
                if f.is_file() { if let Some(r) = c.lib_ref(&f) { files.push(r[4..].to_string()); } }
            }
            if !files.is_empty() { groups.push(json!({ "name": stem_of(&u), "rel": rel, "kind": "m3u", "files": files })); }
        }
        c.js(&format!("onAudioLib({})", js_json(&json!({ "root": root, "groups": groups }))));
    });
}

/// Ajoute des fichiers de la bibliothèque (chemins relatifs) à une cible de la page (« pl:<id> », « bank:<n> »)
pub fn add_lib_files(c: &CoreRef, target: String, files: Vec<String>) {
    let mut refs: Vec<Value> = vec![]; let mut missing = 0;
    for rel in files {
        let r = format!("lib:{rel}");
        match c.lib_file(&r) { Some(u) => refs.push(json!({ "file": r, "title": stem_of(&u), "dur": 0 })), None => missing += 1 }
    }
    // durées mesurées par la page (shim) avant addAudioRefs
    if !refs.is_empty() { c.js(&format!("__krakenAddAudio({}, {})", js_str(&target), js_json(&Value::Array(refs)))); }
    if missing > 0 { c.toast(&c.lv("{n} fichier(s) introuvable(s) dans la bibliothèque", &[("n", missing.to_string())])); }
}

fn same_content(a: &Path, b: &Path) -> bool {
    let (Ok(mut fa), Ok(mut fb)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let (mut ba, mut bb) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let (Ok(na), Ok(nb)) = (fa.read(&mut ba), fb.read(&mut bb)) else { return false };
        if na != nb || ba[..na] != bb[..nb] { return false; }
        if na == 0 { return true; }
    }
}

/// Dédoublonnage : fichier du tableau identique octet pour octet à un fichier de la bibliothèque -> sa référence « lib: »
/// -> onAudioLibDedup({ ancien: "lib:…" }, n fichiers examinés)
pub fn dedup_audio_lib(c: &CoreRef, names: Vec<String>) {
    let Some(base) = c.audio_lib.lock().unwrap().clone() else { return };
    let todo: Vec<(String, PathBuf)> = names.into_iter().filter(|n| !n.starts_with("lib:")).filter_map(|n| c.locate_asset(&n).map(|u| (n, u))).collect();
    let c = c.clone();
    std::thread::spawn(move || {
        let mut by_size: std::collections::HashMap<u64, Vec<(String, PathBuf)>> = Default::default();
        for (rel, u) in lib_walk(&base, &LIB_EXT) { if let Ok(m) = fs::metadata(&u) { by_size.entry(m.len()).or_default().push((rel, u)); } }
        let mut map = serde_json::Map::new();
        for (name, src) in &todo {
            let Some(cands) = fs::metadata(src).ok().and_then(|m| by_size.get(&m.len())) else { continue };
            if let Some((rel, _)) = cands.iter().find(|(_, u)| same_content(u, src)) { map.insert(name.clone(), Value::String(format!("lib:{rel}"))); }
        }
        c.js(&format!("onAudioLibDedup({}, {})", js_json(&Value::Object(map)), todo.len()));
    });
}

/// Anciens fichiers audio nommés par Kraken (« audio/1a2b3c4d.mp3 ») : copiés sous le nom du morceau
pub fn rename_audio(c: &CoreRef, items: &[Value]) {
    let mut map = serde_json::Map::new();
    for it in items {
        let (Some(old), title) = (it["file"].as_str(), it["title"].as_str().unwrap_or("")) else { continue };
        if map.contains_key(old) { continue; }
        let Some(src) = c.locate_asset(old) else { continue };
        let taken: Vec<String> = map.values().filter_map(|v| v.as_str().map(String::from)).collect();
        let name = c.new_audio_name(title, &ext_of(Path::new(old), "mp3"), &taken);
        if c.new_asset_url(&name).and_then(|d| fs::copy(&src, d)).is_ok() { map.insert(old.to_string(), Value::String(name)); }
    }
    c.js(&format!("onAudioRenamed({})", js_json(&Value::Object(map))));
}

/// Export de playlists : choix du tableau de destination, dont le texte est renvoyé à la page (onAudioTarget)
pub fn pick_audio_target(app: &AppHandle) {
    let c = core(app);
    let mut d = app.dialog().file().set_title(c.l("Exporter vers un autre tableau")).add_filter("Kraken", &["json"]);
    if let Some(b) = c.boards_dir.lock().unwrap().clone() { d = d.set_directory(b); }
    d.pick_file(move |p| {
        let Some(u) = p.and_then(fp) else { return };
        match fs::read_to_string(&u) {
            Ok(text) => c.js(&format!("onAudioTarget({}, {})", js_str(&u.to_string_lossy()), js_str(&text))),
            Err(_) => c.toast(&c.l("Ce fichier n’est pas un tableau Kraken")),
        }
    });
}

/// Écrit le tableau de destination : fichiers copiés dans son dossier audio/ ou liés (« kraken-link:<f> » -> « ext:<chemin> »)
pub fn write_audio_target(c: &CoreRef, b: &Value) {
    let path = b["path"].as_str().unwrap_or("");
    let Some(mut text) = b["data"].as_str().map(String::from) else { return };
    if !path.to_lowercase().ends_with(".json") || !Path::new(path).is_file() { return; }
    let url = PathBuf::from(path); let folder = Core::sidecar(&url);
    let mut missing = 0;
    let r: std::io::Result<()> = (|| {
        for pair in b["copies"].as_array().cloned().unwrap_or_default() {
            let (Some(from), Some(to)) = (pair[0].as_str(), pair[1].as_str()) else { continue };
            let file = to.rsplit('/').next().unwrap_or("");
            let src = (to == format!("audio/{file}") && !file.starts_with('.') && !file.is_empty()).then(|| c.locate_asset(from)).flatten();
            let Some(src) = src else { missing += 1; continue };
            let dest = folder.join("audio").join(file);
            if let Some(p) = dest.parent() { fs::create_dir_all(p)?; }
            if !dest.exists() { fs::copy(&src, &dest)?; }
        }
        for f in b["links"].as_array().cloned().unwrap_or_default() {
            let Some(f) = f.as_str() else { continue };
            let mark = json_quote(&format!("kraken-link:{f}"));
            match c.locate_asset(f) {
                Some(src) => text = text.replace(&mark, &json_quote(&format!("ext:{}", src.to_string_lossy()))),
                None => { missing += 1; text = text.replace(&mark, &json_quote(f)); }
            }
        }
        crate::atomic_write(&url, text.as_bytes())
    })();
    if let Err(e) = r { c.toast(&c.lv("Export impossible : {erreur}", &[("erreur", e.to_string())])); return; }
    let msg = b["msg"].as_str().unwrap_or("").to_string();
    c.toast(&if missing > 0 { msg + &c.lv(" · {n} fichier(s) introuvable(s)", &[("n", missing.to_string())]) } else { msg });
}

// ---------- vidéos ----------

fn video_size(p: &Path) -> (u64, u64) {
    let o = output("ffprobe", &["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:stream_side_data=rotation", "-of", "json", &p.to_string_lossy()]);
    if let Some(v) = o.and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        let st = &v["streams"][0];
        let (w, h) = (st["width"].as_u64().unwrap_or(0), st["height"].as_u64().unwrap_or(0));
        let rot = st["side_data_list"].as_array().and_then(|l| l.iter().find_map(|d| d["rotation"].as_i64())).unwrap_or(0);
        if w > 0 && h > 0 { return if rot.abs() == 90 { (h, w) } else { (w, h) }; }
    }
    (1280, 720)
}

pub fn pick_video(app: &AppHandle) {
    let c = core(app);
    app.dialog().file().set_title(c.l("Ajouter une vidéo")).add_filter("Video", &VIDEO_EXT).pick_file(move |p| {
        let Some(src) = p.and_then(fp) else { return };
        let title = stem_of(&src); let ext = ext_of(&src, "mp4");
        let direct = WEB_VIDEO.contains(&ext.as_str());
        let name = c.new_media_name(&title, if direct { &ext } else { "mp4" }, "video/", "video", &[]);
        let Ok(dest) = c.new_asset_url(&name) else { c.toast(&c.l("Dossier des médias inaccessible")); return };
        if !direct { c.toast(&c.lv("Conversion de « {titre} » en MP4 pour les navigateurs…", &[("titre", title.clone())])); }
        std::thread::spawn(move || {
            let ok = if direct { fs::copy(&src, &dest).is_ok() } else if which("ffmpeg").is_some() {
                run("ffmpeg", &["-nostdin", "-y", "-loglevel", "error", "-i", &src.to_string_lossy(), "-c:v", "libx264", "-preset", "veryfast", "-crf", "22", "-pix_fmt", "yuv420p",
                    "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart", &dest.to_string_lossy()])
            } else { false };
            if !ok || !dest.is_file() {
                let _ = fs::remove_file(&dest);
                c.toast(&c.lv("Vidéo illisible : convertissez « {fichier} » en MP4 (H.264) puis réessayez", &[("fichier", file_name(&src))]));
                return;
            }
            let (w, h) = video_size(&dest);
            c.js(&format!("onVideoPicked({})", js_json(&json!({ "file": name, "title": title, "w": w, "h": h }))));
        });
    });
}

// ---------- PDF ----------

fn pdf_pages(p: &Path) -> usize {
    if let Some(o) = output("pdfinfo", &[&p.to_string_lossy()]) {
        if let Some(n) = o.lines().find_map(|l| l.strip_prefix("Pages:").and_then(|v| v.trim().parse().ok())) { return n; }
    }
    // sans poppler-utils : compte grossier des objets /Type /Page
    let Ok(d) = fs::read(p) else { return 0 };
    if !d.starts_with(b"%PDF") { return 0; }
    let t = String::from_utf8_lossy(&d);
    let n = (t.matches("/Type /Page").count() + t.matches("/Type/Page").count()) as i64 - (t.matches("/Type /Pages").count() + t.matches("/Type/Pages").count()) as i64;
    n.max(1) as usize
}

pub fn pick_pdf(app: &AppHandle) {
    let c = core(app);
    app.dialog().file().set_title(c.l("Lier une page d’un PDF")).add_filter("PDF", &["pdf"]).pick_file(move |p| {
        let Some(src) = p.and_then(fp) else { return };
        let name = c.new_media_name(&stem_of(&src), "pdf", "pdf/", "document", &[]);
        match c.new_asset_url(&name).and_then(|d| fs::copy(&src, &d).map(|_| d)) {
            Ok(dest) => {
                let pages = pdf_pages(&dest);
                if pages == 0 { let _ = fs::remove_file(&dest); c.toast(&c.l("Ce PDF est illisible")); return; }
                c.js(&format!("onPdfPicked({})", js_json(&json!({ "file": name, "title": stem_of(&src), "pages": pages }))));
            }
            Err(e) => c.toast(&c.lv("Import impossible : {fichiers}", &[("fichiers", e.to_string())])),
        }
    });
}

/// Ouvre le PDF à la page demandée, dans la visionneuse installée qui sait aller à une page
pub fn open_pdf(c: &CoreRef, file: &str, page: i64) {
    let Some(p) = c.locate_asset(file) else { c.toast(&c.l("PDF introuvable dans le dossier du tableau")); return };
    let f = p.to_string_lossy().to_string(); let n = page.max(1).to_string();
    let viewers: [(&str, Vec<String>); 7] = [
        ("evince", vec!["-i".into(), n.clone(), f.clone()]), ("papers", vec!["-i".into(), n.clone(), f.clone()]),
        ("okular", vec!["-p".into(), n.clone(), f.clone()]), ("atril", vec!["-i".into(), n.clone(), f.clone()]),
        ("xreader", vec!["-i".into(), n.clone(), f.clone()]), ("zathura", vec!["-P".into(), n.clone(), f.clone()]),
        ("qpdfview", vec![format!("{f}#{n}")]),
    ];
    for (tool, args) in viewers {
        if which(tool).is_some() {
            let _ = std::process::Command::new(tool).args(&args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            return;
        }
    }
    xdg_open(&f);
}

/// Miniature d'une page (PNG) pour la carte du lien sur le tableau
pub fn pdf_thumb(c: &Core, file: &str, page: i64, width: i64) -> Option<Vec<u8>> {
    let key = format!("{file}|{page}|{width}");
    if let Some(d) = c.thumbs.lock().unwrap().get(&key) { return Some(d.clone()); }
    let src = c.locate_asset(file)?;
    let tmp = std::env::temp_dir().join(format!("kraken-thumb-{}", new_id()));
    let pg = page.max(1).to_string(); let w = width.clamp(64, 1600).to_string();
    let ok = run("pdftoppm", &["-f", &pg, "-l", &pg, "-scale-to", &w, "-png", "-singlefile", &src.to_string_lossy(), &tmp.to_string_lossy()]);
    let png_path = tmp.with_extension("png");
    let data = if ok { fs::read(&png_path).ok() } else { None };
    let _ = fs::remove_file(&png_path);
    let data = data?;
    let mut cache = c.thumbs.lock().unwrap();
    if cache.len() > 200 { cache.clear(); }
    cache.insert(key, data.clone());
    Some(data)
}

// ---------- archive du scénario (.zip) : « Nom/Nom.json » + médias dans « Nom/ » ----------

fn safe_name(raw: &str) -> String { raw.replace(['/', ':', '\\'], "-") }

pub struct ZipOpts { pub players: bool, pub music: bool, pub links: Vec<String> }

/// Archive « Nom/Nom.json » + médias (même rangement que sur le disque, « joueurs/ » si players).
/// music : audio copié (fichiers liés compris) ; sinon l'audio devient lié aux fichiers de cet ordinateur.
pub fn build_zip(c: &CoreRef, name: &str, data: &str, names: &[String], fonts: &[String], o: &ZipOpts, out: &Path) -> Result<usize, String> {
    let tmp = std::env::temp_dir().join(format!("kraken-zip-{}", new_id()));
    let root = tmp.join(name);
    let mut missing = 0;
    let r: std::io::Result<()> = (|| {
        fs::create_dir_all(&root)?;
        let mut text = data.to_string();
        for n in names {
            if !o.music && n.starts_with("audio/") {
                if let Some(src) = c.locate_asset(n) { text = text.replace(&json_quote(n), &json_quote(&format!("ext:{}", src.to_string_lossy()))); }
                continue;
            }
            let Some(src) = c.locate_asset(n) else { missing += 1; continue };
            let dest = root.join(c.asset_rel(n));
            if let Some(p) = dest.parent() { fs::create_dir_all(p)?; }
            if !dest.exists() { fs::copy(src, &dest)?; }
        }
        if o.music {
            let mut taken: std::collections::HashSet<String> = names.iter().map(|n| n.rsplit('/').next().unwrap_or("").to_lowercase()).collect();
            for l in &o.links {
                let Some(src) = c.locate_asset(l) else { missing += 1; continue };
                let base = portable_name(&stem_of(&src), "audio"); let ext = ext_of(&src, "mp3");
                let (mut file, mut i) = (format!("{base}.{ext}"), 2);
                while taken.contains(&file.to_lowercase()) { file = format!("{base}_{i}.{ext}"); i += 1; }
                taken.insert(file.to_lowercase());
                let dest = root.join("audio").join(&file);
                if let Some(p) = dest.parent() { fs::create_dir_all(p)?; }
                fs::copy(&src, &dest)?;
                text = text.replace(&json_quote(l), &json_quote(&format!("audio/{file}")));
            }
        }
        fs::write(root.join(format!("{name}.json")), &text)?;
        crate::fonts::bundle_fonts(c, fonts, &root, false);
        let notes = c.assets_dir().join("joueurs");
        if o.players && notes.is_dir() { crate::core::copy_recursive(&notes, &root.join("joueurs"))?; }
        let _ = fs::remove_file(out);
        let f = fs::File::create(out)?;
        let mut z = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        fn add(z: &mut zip::ZipWriter<fs::File>, base: &Path, p: &Path, opt: zip::write::SimpleFileOptions) -> std::io::Result<()> {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                z.add_directory(format!("{rel}/"), opt).map_err(std::io::Error::other)?;
                let mut kids: Vec<PathBuf> = fs::read_dir(p)?.flatten().map(|e| e.path()).collect(); kids.sort();
                for k in kids { add(z, base, &k, opt)?; }
            } else {
                z.start_file(rel, opt).map_err(std::io::Error::other)?;
                let mut buf = vec![]; fs::File::open(p)?.read_to_end(&mut buf)?; z.write_all(&buf)?;
            }
            Ok(())
        }
        add(&mut z, &tmp, &root, opt)?;
        z.finish().map_err(std::io::Error::other)?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    r.map(|_| missing).map_err(|e| e.to_string())
}

pub fn export_zip(app: &AppHandle, raw: String, data: String, names: Vec<String>, fonts: Vec<String>, o: ZipOpts) {
    let c = core(app);
    let name = safe_name(if raw.is_empty() { "Scénario" } else { &raw });
    let mut d = app.dialog().file().set_title(c.l("Exporter le scénario")).set_file_name(format!("{name}.zip")).add_filter("Zip", &["zip"]);
    if let Some(b) = c.boards_dir.lock().unwrap().clone() { d = d.set_directory(b); }
    d.save_file(move |p| {
        let Some(mut out) = p.and_then(fp) else { return };
        if out.extension().is_none() { out.set_extension("zip"); }
        c.toast(&c.l("Création de l’archive…"));
        std::thread::spawn(move || match build_zip(&c, &name, &data, &names, &fonts, &o, &out) {
            Ok(missing) => {
                let f = file_name(&out);
                c.toast(&if missing > 0 { c.lv("Scénario exporté : {fichier} ({n} fichier(s) introuvable(s))", &[("fichier", f), ("n", missing.to_string())]) }
                         else { c.lv("Scénario exporté : {fichier}", &[("fichier", f)]) });
                reveal(&out);
            }
            Err(e) => c.toast(&c.lv("Export impossible : {erreur}", &[("erreur", e)])),
        });
    });
}

pub fn import_zip(app: &AppHandle) {
    let c = core(app);
    let mut d = app.dialog().file().set_title(c.l("Importer un scénario (.zip)")).add_filter("Zip", &["zip"]);
    if let Some(b) = c.boards_dir.lock().unwrap().clone() { d = d.set_directory(b); }
    d.pick_file(move |p| { if let Some(z) = p.and_then(fp) { open_zip(&c, &z); } });
}

/// Décompresse à côté de l'archive : le dossier du tableau (« Nom », « Nom 2 »…) est posé là, puis le tableau s'ouvre
pub fn open_zip(c: &CoreRef, zip_path: &Path) {
    let c = c.clone(); let zip_path = zip_path.to_path_buf();
    std::thread::spawn(move || {
        let parent = zip_path.parent().map(Path::to_path_buf).unwrap_or_default();
        let tmp = parent.join(format!(".kraken-import-{}", new_id()));
        let ok = fs::File::open(&zip_path).ok().and_then(|f| zip::ZipArchive::new(f).ok()).map(|mut a| a.extract(&tmp).is_ok()).unwrap_or(false);
        // le tableau : un .json Kraken à la racine de l'archive ou un ou deux niveaux plus bas
        let mut found: Option<PathBuf> = None;
        if ok {
            let mut cands: Vec<PathBuf> = vec![]; crate::core::walk_files(&tmp, &mut cands, 1);
            cands.sort_by_key(|p| p.components().count());
            found = cands.into_iter().find(|p| is_board(p));
        }
        // anciennes archives (« Nom.json » + « Nom/ », ou « Nom/Nom/… ») : remises au rangement « Nom/Nom.json »
        let placed = found.and_then(|f| move_board(&f, &parent).ok());
        let _ = fs::remove_dir_all(&tmp);
        let Some(url) = placed else { c.toast(&c.l("Cette archive ne contient pas de scénario Kraken")); return };
        let Ok(text) = fs::read_to_string(&url) else { c.toast(&c.l("Cette archive ne contient pas de scénario Kraken")); return };
        c.set_doc(Some(url.clone()));
        c.js(&format!("openBoardText({}, {})", js_str(&text), js_str(&url.to_string_lossy())));
        let dir = url.parent().map(file_name).unwrap_or_default();
        c.toast(&c.lv("Scénario importé dans le dossier « {dossier} », à côté de l’archive", &[("dossier", dir)]));
    });
}

// ---------- dossier des tableaux et migration ----------

pub fn is_board(p: &Path) -> bool {
    p.extension().map(|e| e.eq_ignore_ascii_case("json")).unwrap_or(false)
        && fs::read(p).ok().and_then(|d| serde_json::from_slice::<Value>(&d).ok()).map(|o| o.get("S").is_some()).unwrap_or(false)
}

/// Tableau rangé dans le dossier des tableaux (directement, ou dans son dossier « Nom/ ») ?
fn in_home(p: &Path, home: &Path) -> bool {
    p.parent().map(|x| x == home).unwrap_or(false) || Core::sidecar(p).parent().map(|x| x == home).unwrap_or(false)
}

pub fn list_boards(c: &CoreRef, paths: Vec<String>, scan: Option<String>) {
    let mut cands: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    cands.extend(c.recent.lock().unwrap().iter().map(PathBuf::from));
    if let Some(d) = c.doc() { cands.push(d); }
    if let Some(sc) = scan.filter(|s| !s.is_empty()) { if let Ok(rd) = fs::read_dir(sc) { cands.extend(rd.flatten().map(|e| e.path())); } }
    let home = c.boards_dir.lock().unwrap().clone().map(|h| canon(&h));
    let mut seen = std::collections::HashSet::new(); let mut out = vec![];
    for u in cands {
        let p = canon(&u);
        if !seen.insert(p.clone()) || !p.is_file() || !is_board(&p) { continue; }
        if let Some(h) = &home { if in_home(&p, h) { continue; } }
        out.push(json!({ "path": p.to_string_lossy(), "name": stem_of(&p) }));
    }
    c.js(&format!("window.onBoardsList && onBoardsList({})", js_json(&Value::Array(out))));
}

/// Déplace un tableau (son dossier « Nom/ » : .json et médias) dans dst ; nom déjà pris -> « Nom 2/Nom 2.json »
pub fn move_board(json: &Path, dst: &Path) -> std::io::Result<PathBuf> {
    let src = Core::adopt_layout(json);
    if !Core::is_board_dir(&src) { return Err(std::io::Error::other("rangement")); }
    let dir = src.parent().unwrap().to_path_buf(); let base = stem_of(&src);
    let (mut name, mut i) = (base.clone(), 2);
    while dst.join(&name).exists() || dst.join(format!("{name}.json")).exists() { name = format!("{base} {i}"); i += 1; }
    let dest_dir = dst.join(&name);
    move_path(&dir, &dest_dir)?;
    let dest_json = dest_dir.join(format!("{name}.json"));
    if name != base { fs::rename(dest_dir.join(file_name(&src)), &dest_json)?; }
    Ok(dest_json)
}

/// Range au nouveau format les tableaux connus et ceux du dossier des tableaux ; la page met à jour ses chemins
pub fn adopt_boards(c: &CoreRef, paths: Vec<String>, dir: Option<String>) {
    let mut cands: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    if let Some(d) = c.doc() { cands.push(d); }
    if let Some(d) = dir.filter(|s| !s.is_empty()) {
        if let Ok(rd) = fs::read_dir(d) { cands.extend(rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("json")).unwrap_or(false))); }
    }
    let current = c.doc().map(|d| canon(&d));
    let support = canon(&c.support_dir);
    let mut seen = std::collections::HashSet::new(); let mut moved: Vec<Value> = vec![]; let mut new_current: Option<String> = None;
    for u in cands {
        let p = canon(&u);
        if !seen.insert(p.clone()) || !p.is_file() || !is_board(&p) || p.starts_with(&support) { continue; }
        let n = Core::adopt_layout(&p);
        if n != p {
            moved.push(json!([p.to_string_lossy(), n.to_string_lossy()]));
            if Some(&p) == current.as_ref() { new_current = Some(n.to_string_lossy().to_string()); }
        }
    }
    if let Some(p) = &new_current { c.set_doc(Some(PathBuf::from(p))); }
    let cur = new_current.as_deref().map(js_str).unwrap_or_else(|| "null".into());
    c.js(&format!("window.onBoardsAdopted && onBoardsAdopted({}, {cur})", js_json(&Value::Array(moved))));
}

pub fn migrate_boards(c: &CoreRef, paths: Vec<String>, from: Option<String>, to: String) {
    if to.is_empty() { return; }
    let c = c.clone();
    std::thread::spawn(move || {
        let dst = PathBuf::from(&to);
        let current = c.doc().map(|d| canon(&d));
        let mut list: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        if let Some(d) = from.filter(|s| !s.is_empty()) {
            if let Ok(rd) = fs::read_dir(d) {
                for e in rd.flatten() {
                    let u = e.path();
                    if u.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) { list.push(u); }
                    else { let j = u.join(format!("{}.json", file_name(&u))); if j.is_file() { list.push(j); } }   // rangement « Nom/Nom.json »
                }
            }
        }
        let mut moved: Vec<Value> = vec![]; let mut failed: Vec<String> = vec![]; let mut new_current: Option<String> = None;
        if fs::create_dir_all(&dst).is_err() { failed.push(file_name(&dst)); }
        let dstc = canon(&dst);
        let mut seen = std::collections::HashSet::new();
        for json in list {
            let p = canon(&json);
            if !seen.insert(p.clone()) || !p.is_file() || !is_board(&p) || in_home(&p, &dstc) { continue; }
            match move_board(&p, &dst) {
                Ok(n) => {
                    moved.push(json!([p.to_string_lossy(), n.to_string_lossy()]));
                    if Some(&p) == current.as_ref() { new_current = Some(n.to_string_lossy().to_string()); }
                }
                Err(_) => failed.push(stem_of(&p)),
            }
        }
        if let Some(p) = &new_current { c.set_doc(Some(PathBuf::from(p))); }
        let cur = new_current.as_deref().map(js_str).unwrap_or_else(|| "null".into());
        c.js(&format!("onBoardsMigrated({}, {}, {cur})", js_json(&Value::Array(moved)), js_json(&json!(failed))));
    });
}

// ---------- capture d'une zone de l'écran ----------

/// Capture interactive : portail XDG (GNOME, KDE, Wayland…), sinon un outil en ligne de commande
fn capture_to(dest: &Path) -> bool {
    let portal = tauri::async_runtime::block_on(async {
        let req = ashpd::desktop::screenshot::Screenshot::request().interactive(true).modal(true).send().await.ok()?;
        let resp = req.response().ok()?;
        resp.uri().to_file_path().ok()
    });
    if let Some(src) = portal {
        if fs::copy(&src, dest).is_ok() { let _ = fs::remove_file(&src); return true; }
    }
    let d = dest.to_string_lossy().to_string();
    let tools: Vec<(&str, Vec<String>)> = vec![
        ("gnome-screenshot", vec!["-a".into(), "-f".into(), d.clone()]),
        ("spectacle", vec!["-r".into(), "-b".into(), "-n".into(), "-o".into(), d.clone()]),
        ("xfce4-screenshooter", vec!["-r".into(), "-s".into(), d.clone()]),
        ("maim", vec!["-s".into(), d.clone()]),
        ("scrot", vec!["-s".into(), "-o".into(), d.clone()]),
        ("import", vec![d.clone()]),
    ];
    for (tool, args) in tools {
        if which(tool).is_none() { continue; }
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        run(tool, &a);
        return dest.is_file();
    }
    if which("grim").is_some() && which("slurp").is_some() {
        if let Some(g) = output("slurp", &[]) { run("grim", &["-g", g.trim(), &d]); }
        return dest.is_file();
    }
    false
}

pub fn capture_screen(app: &AppHandle, x: f64, y: f64) {
    let c = core(app);
    let stamp = crate::core::date_fmt("+%Y-%m-%d_%Hh%M").unwrap_or_else(new_id);
    let name = c.new_media_name(&format!("Capture_{stamp}"), "png", "", "Capture", &[]);
    let Ok(dest) = c.new_asset_url(&name) else { return };
    let w = app.get_webview_window("main");
    if let Some(w) = &w { let _ = w.minimize(); }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        let ok = capture_to(&dest);
        if let Some(w) = &w { let _ = w.unminimize(); let _ = w.set_focus(); }
        if !ok || !dest.is_file() {
            let _ = fs::remove_file(&dest);
            if !ok { c.toast(&c.l("Capture annulée (ou aucun outil de capture d’écran disponible)")); }
            return;
        }
        let (iw, ih) = image_size(&dest);
        c.js(&format!("addImageRefs([{{ name: {}, w: {iw}, h: {ih} }}], {x}, {y}, null); toast({})", js_str(&name), js_str(&c.l("Capture ajoutée au tableau"))));
    });
}
