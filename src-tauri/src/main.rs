// Kraken pour Linux — coquille Tauri (WebKitGTK) autour de la même page web que la version macOS.
// La page croit parler à WKWebView : shim/linux-shim.js imite window.webkit.messageHandlers.kraken et transmet
// chaque commande à `kraken` ci-dessous ; Rust répond en appelant les fonctions globales de la page.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod fonts;
mod media;
mod server;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tauri::menu::{MenuBuilder, MenuItemBuilder, Submenu, SubmenuBuilder};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, Wry};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::core::{core, js_str, json as js_json, Core, CoreRef};
use crate::server::{EmbedHost, PlayerServer};

const SHIM: &str = include_str!("../../shim/linux-shim.js");

pub struct RecentMenu(pub Mutex<Option<Submenu<Wry>>>);

fn s(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or("").to_string() }
fn strs(v: &Value, k: &str) -> Vec<String> { v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() }
pub fn fp(p: FilePath) -> Option<PathBuf> { p.into_path().ok() }

#[tauri::command]
fn kraken(app: AppHandle, msg: Value) {
    let c = core(&app);
    let srv = app.state::<Arc<PlayerServer>>().inner().clone();
    let cmd = s(&msg, "cmd");
    match cmd.as_str() {
        "autosave" => { let p = c.board_url(); let d = s(&msg, "data"); std::thread::spawn(move || { let _ = atomic_write(&p, d.as_bytes()); }); }
        "saveFile" => {
            let data = s(&msg, "data"); let silent = msg["silent"].as_bool().unwrap_or(false);
            let (assets, fonts) = (strs(&msg, "assets"), strs(&msg, "fonts"));
            c.set_audio_layout(&msg["audio"]);
            let path = s(&msg, "path");
            if !path.is_empty() { write_board(&c, &data, Path::new(&path), &assets, &fonts, silent); return; }
            let name = msg["name"].as_str().map(String::from).unwrap_or_else(|| c.l("Sans titre") + ".json");
            let mut d = app.dialog().file().set_title(c.l("Enregistrer le tableau")).set_file_name(&name).add_filter("Kraken", &["json"]);
            if let Some(b) = c.boards_dir.lock().unwrap().clone() { d = d.set_directory(b); }
            let c2 = c.clone();
            d.save_file(move |p| { if let Some(mut p) = p.and_then(fp) {
                if p.extension().is_none() { p.set_extension("json"); }
                let target = c2.board_file_url_for(&p);
                write_board(&c2, &data, &target, &assets, &fonts, false);
            } });
        }
        "open" => open_board_dialog(&app),
        "putAsset" => {
            let name = s(&msg, "name"); let payload = s(&msg, "data");
            let bytes = if msg["base64"].as_bool().unwrap_or(true) { media::b64decode(&payload) }
                        else { Some(percent_encoding::percent_decode_str(&payload).collect::<Vec<u8>>()) };
            if let Some(b) = bytes {
                if let Err(e) = c.new_asset_url(&name).and_then(|u| atomic_write(&u, &b)) { c.toast(&c.lv("Image non enregistrée : {erreur}", &[("erreur", e.to_string())])); }
            }
        }
        "importImages" => media::import_images(&app, msg["x"].as_f64().unwrap_or(0.), msg["y"].as_f64().unwrap_or(0.), msg["replace"].as_str().map(String::from)),
        "lang" => {
            let l = msg["lang"].as_str().unwrap_or("GB_en").to_string();
            let changed = { let mut u = c.ui_lang.lock().unwrap(); if *u != l { *u = l; true } else { false } };
            if changed { let a = app.clone(); let _ = app.run_on_main_thread(move || { let _ = build_menu(&a); }); }
        }
        "docState" => {
            let path = s(&msg, "path"); let dirty = msg["dirty"].as_bool().unwrap_or(false);
            let title = if !path.is_empty() {
                let u = PathBuf::from(&path);
                c.set_doc(Some(u.clone()));
                format!("{}{} — {}", if dirty { "• " } else { "" }, u.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), crate::core::tilde(u.parent().unwrap_or(Path::new("/"))))
            } else {
                c.set_doc(None);
                format!("{}{} — {}", if dirty { "• " } else { "" }, msg["name"].as_str().unwrap_or("Kraken"), c.l("Pas encore enregistré"))
            };
            if let Some(w) = app.get_webview_window("main") { let _ = w.set_title(&title); }
        }
        "prefs" => { let _ = atomic_write(&c.prefs_url(), s(&msg, "data").as_bytes()); }
        "appearance" => apply_appearance(&app, &s(&msg, "bg")),
        "server" => srv.configure(msg["enabled"].as_bool().unwrap_or(false), msg["port"].as_i64().unwrap_or(8080)),
        "netHello" => srv.gm_hello(),
        "pointer" => srv.pointer(msg["data"].as_str().unwrap_or("null")),
        "publish" => srv.publish(msg["data"].as_str().unwrap_or("{\"items\":[]}").to_string(), strs(&msg, "assets")),
        "roster" => srv.set_roster(serde_json::from_str::<Vec<Value>>(msg["data"].as_str().unwrap_or("[]")).unwrap_or_default()),
        "pickImage" => media::pick_image(&app, s(&msg, "key")),
        "chatSend" => srv.gm_send(&s(&msg, "to"), &s(&msg, "text")),
        "chatClear" => srv.clear_chat(),
        "copyText" => { use tauri_plugin_clipboard_manager::ClipboardExt; let _ = app.clipboard().write_text(s(&msg, "text")); }
        "exportZip" => {
            c.set_audio_layout(&msg["audio"]);
            let o = media::ZipOpts { players: msg["players"].as_bool().unwrap_or(true), music: msg["music"].as_bool().unwrap_or(true), links: strs(&msg, "links") };
            let name = msg["name"].as_str().map(String::from).unwrap_or_else(|| c.l("Scénario"));
            media::export_zip(&app, name, s(&msg, "data"), strs(&msg, "assets"), strs(&msg, "fonts"), o)
        }
        "importZip" => media::import_zip(&app),
        "capture" => media::capture_screen(&app, msg["x"].as_f64().unwrap_or(0.), msg["y"].as_f64().unwrap_or(0.)),
        "boardsDir" => { let p = s(&msg, "path"); *c.boards_dir.lock().unwrap() = (!p.is_empty()).then(|| PathBuf::from(p)); }
        "pickBoardsDir" => {
            let mut d = app.dialog().file().set_title(c.l("Dossier des tableaux"));
            if let Some(b) = c.boards_dir.lock().unwrap().clone() { d = d.set_directory(b); }
            let c2 = c.clone();
            d.pick_folder(move |p| { if let Some(p) = p.and_then(fp) { c2.js(&format!("onBoardsDirPicked({})", js_str(&p.to_string_lossy()))); } });
        }
        "migrateBoards" => media::migrate_boards(&c, strs(&msg, "paths"), msg["from"].as_str().map(String::from), s(&msg, "to")),
        "listBoards" => media::list_boards(&c, strs(&msg, "paths"), msg["dir"].as_str().map(String::from)),
        "adoptBoards" => media::adopt_boards(&c, strs(&msg, "paths"), msg["dir"].as_str().map(String::from)),
        "pickMigrateSource" => {
            let to = s(&msg, "to"); let c2 = c.clone();
            app.dialog().file().set_title(c.l("Migrer les tableaux d’un dossier")).pick_folder(move |p| {
                if let Some(p) = p.and_then(fp) { media::migrate_boards(&c2, vec![], Some(p.to_string_lossy().to_string()), to); }
            });
        }
        "revealPath" => { let p = PathBuf::from(s(&msg, "path")); if p.exists() { media::reveal(&p); } }
        "embedHost" => app.state::<Arc<EmbedHost>>().inner().clone().start(c.clone()),
        "pickVideo" => media::pick_video(&app),
        "fontFaces" => { let fam = strs(&msg, "families"); let c2 = c.clone(); std::thread::spawn(move || fonts::send_font_faces(&c2, &fam)); }
        "recentBoards" => { *c.recent.lock().unwrap() = strs(&msg, "paths"); rebuild_recent(&app); }
        "pickPdf" => media::pick_pdf(&app),
        "openPdf" => media::open_pdf(&c, &s(&msg, "file"), msg["page"].as_i64().unwrap_or(1)),
        "importAudio" => media::import_audio(&app, s(&msg, "target"), msg["link"].as_bool().unwrap_or(false)),
        "renameAudio" => media::rename_audio(&c, msg["items"].as_array().map(|a| a.as_slice()).unwrap_or(&[])),
        "audioLib" => { let p = s(&msg, "path"); *c.audio_lib.lock().unwrap() = (!p.is_empty()).then(|| PathBuf::from(p)); }
        "pickAudioLib" => media::pick_audio_lib(&app),
        "listAudioLib" => media::list_audio_lib(&c),
        "addLibFiles" => media::add_lib_files(&c, s(&msg, "target"), strs(&msg, "files")),
        "dedupAudioLib" => media::dedup_audio_lib(&c, strs(&msg, "files")),
        "pickAudioTarget" => media::pick_audio_target(&app),
        "writeAudioTarget" => media::write_audio_target(&c, &msg),
        "openUrl" => { let u = s(&msg, "url"); if u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:") { media::xdg_open(&u); } }
        "selftestLog" => println!("SELFTEST {}", s(&msg, "text")),
        "selftestQuit" => app.exit(0),
        _ => {}
    }
}

pub fn atomic_write(p: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(d) = p.parent() { fs::create_dir_all(d)?; }
    let tmp = p.with_extension(format!("tmp-{}", crate::core::new_id()));
    fs::write(&tmp, data)?;
    fs::rename(&tmp, p).or_else(|_| { let r = fs::copy(&tmp, p).map(|_| ()); let _ = fs::remove_file(&tmp); r })
}

/// Enregistre le tableau : .json + médias rangés dans son dossier « Nom/ » + polices + notes des joueurs ; médias inutilisés retirés
pub fn write_board(c: &CoreRef, data: &str, url: &Path, names: &[String], fonts: &[String], silent: bool) {
    let target = Core::sidecar(url);
    let mut missing = 0;
    let r: std::io::Result<()> = (|| {
        fs::create_dir_all(&target)?;
        let tcanon = crate::core::canon(&target);
        for n in names {
            let dest = target.join(c.asset_rel(n));
            if dest.exists() { continue; }
            if let Some(p) = dest.parent() { fs::create_dir_all(p)?; }
            let legacy = target.join(c.legacy_rel(n));
            if legacy != dest && legacy.is_file() { crate::core::move_path(&legacy, &dest)?; }   // ancien rangement -> images/
            else if let Some(src) = c.locate_asset(n) {
                // déjà dans le dossier du tableau (audio rangé ailleurs) : déplacé ; sinon copié
                if crate::core::canon(&src).starts_with(&tcanon) { crate::core::move_path(&src, &dest)?; } else { fs::copy(src, &dest)?; }
            } else { missing += 1; }
        }
        atomic_write(url, data.as_bytes())?;
        // notes des joueurs : suivent le tableau (premier enregistrement, « Enregistrer sous… »)
        let (from, to) = (c.assets_dir().join("joueurs"), target.join("joueurs"));
        if from.is_dir() && crate::core::canon(&from) != crate::core::canon(&to) {
            if to.exists() { fs::remove_dir_all(&to)?; }
            crate::core::copy_recursive(&from, &to)?;
        }
        Ok(())
    })();
    match r {
        Ok(()) => {
            c.set_doc(Some(url.to_path_buf()));
            fonts::bundle_fonts(c, fonts, &target, true);
            let pruned = c.prune_media(&target, names);
            if pruned > 0 { c.toast(&c.lv("{n} média(s) inutilisé(s) retiré(s) du dossier du tableau", &[("n", pruned.to_string())])); }
            if missing > 0 { c.toast(&c.lv("{n} fichier(s) introuvable(s), non copié(s) dans le dossier du tableau", &[("n", missing.to_string())])); }
            c.js(&format!("onBoardSaved({}, {})", js_str(&url.to_string_lossy()), silent));
        }
        Err(e) => c.toast(&c.lv("Échec de l’enregistrement : {erreur}", &[("erreur", e.to_string())])),
    }
}

fn open_board_dialog(app: &AppHandle) {
    let c = core(app);
    let mut d = app.dialog().file().set_title(c.l("Ouvrir un tableau")).add_filter("Kraken", &["json"]);
    if let Some(b) = c.boards_dir.lock().unwrap().clone() { d = d.set_directory(b); }
    d.pick_file(move |p| { if let Some(p) = p.and_then(fp) { open_board_file(&c, &p); } });
}
pub fn open_board_file(c: &CoreRef, picked: &Path) {
    let url = if media::is_board(picked) { Core::adopt_layout(picked) } else { picked.to_path_buf() };
    let url = url.as_path();
    match fs::read_to_string(url) {
        Ok(text) => { c.set_doc(Some(url.to_path_buf())); c.js(&format!("openBoardText({}, {})", js_str(&text), js_str(&url.to_string_lossy()))); }
        Err(e) => c.toast(&c.lv("Lecture impossible : {erreur}", &[("erreur", e.to_string())])),
    }
}

fn apply_appearance(app: &AppHandle, bg: &str) {
    let theme = match bg { "white" | "gray" => Some(tauri::Theme::Light), "black" => Some(tauri::Theme::Dark), _ => None };
    if let Some(w) = app.get_webview_window("main") { let _ = w.set_theme(theme); }
}

// ---------- protocole kraken-asset:// ----------

fn asset_response(app: &AppHandle, req: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::Response;
    let c = core(app);
    let uri = req.uri();
    let host = uri.host().unwrap_or("");
    let raw = uri.path().trim_start_matches('/');
    let name = percent_encoding::percent_decode_str(raw).decode_utf8_lossy().to_string();
    let notfound = || Response::builder().status(404).header("Access-Control-Allow-Origin", "*").body(vec![]).unwrap();
    if host == "thumb" {
        let q: std::collections::HashMap<String, String> = uri.query().unwrap_or("").split('&').filter_map(|kv| kv.split_once('=')).map(|(a, b)| (a.into(), b.into())).collect();
        let file = if name.starts_with("pdf/") { name.clone() } else { format!("pdf/{name}") };
        let page = q.get("p").and_then(|v| v.parse().ok()).unwrap_or(1);
        let width = q.get("w").and_then(|v| v.parse().ok()).unwrap_or(600);
        return match media::pdf_thumb(&c, &file, page, width) {
            Some(png) => Response::builder().status(200).header("Content-Type", "image/png").header("Access-Control-Allow-Origin", "*").body(png).unwrap(),
            None => notfound(),
        };
    }
    let Some(file) = c.locate_asset(&name) else { return notfound() };
    let Ok(mut f) = fs::File::open(&file) else { return notfound() };
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = server::mime_of(&file);
    let range = req.headers().get("range").and_then(|v| v.to_str().ok());
    use std::io::{Read, Seek, SeekFrom};
    let b = Response::builder().header("Content-Type", &mime).header("Accept-Ranges", "bytes").header("Access-Control-Allow-Origin", "*");
    if let Some((st, en)) = server::byte_range(range, total, 4 << 20) {
        let mut data = Vec::with_capacity((en - st + 1) as usize);
        let _ = f.seek(SeekFrom::Start(st));
        let _ = (&mut f).take(en - st + 1).read_to_end(&mut data);
        let end = st + data.len().max(1) as u64 - 1;
        b.status(206).header("Content-Range", format!("bytes {st}-{end}/{total}")).header("Content-Length", data.len().to_string()).body(data).unwrap()
    } else {
        let mut data = vec![]; let _ = f.read_to_end(&mut data);
        b.status(200).header("Content-Length", data.len().to_string()).body(data).unwrap()
    }
}

// ---------- menus ----------

fn build_menu(app: &AppHandle) -> tauri::Result<()> {
    let c = core(app);
    let it = |id: &str, t: &str, acc: Option<&str>| -> tauri::Result<tauri::menu::MenuItem<Wry>> {
        let mut b = MenuItemBuilder::with_id(id, c.l(t));
        if let Some(a) = acc { b = b.accelerator(a); }
        b.build(app)
    };
    let recent = SubmenuBuilder::with_id(app, "recent", c.l("Ouvrir un tableau récent")).build()?;
    let file = SubmenuBuilder::new(app, c.l("Fichier"))
        .item(&it("new", "Nouveau tableau…", Some("CmdOrCtrl+N"))?)
        .item(&it("open", "Ouvrir un tableau…", Some("CmdOrCtrl+O"))?)
        .item(&recent)
        .separator()
        .item(&it("save", "Enregistrer", Some("CmdOrCtrl+S"))?)
        .item(&it("saveas", "Enregistrer sous…", Some("CmdOrCtrl+Shift+S"))?)
        .item(&it("rename", "Renommer le tableau…", Some("CmdOrCtrl+Shift+R"))?)
        .separator()
        .item(&it("importimg", "Importer une image…", Some("CmdOrCtrl+Shift+I"))?)
        .item(&it("capture", "Capturer une zone de l’écran…", Some("CmdOrCtrl+Shift+X"))?)
        .separator()
        .item(&it("exportzip", "Exporter le scénario (.zip)…", Some("CmdOrCtrl+Shift+E"))?)
        .item(&it("importzip", "Importer un scénario (.zip)…", Some("CmdOrCtrl+Shift+O"))?)
        .separator()
        .item(&it("prefs", "Réglages…", Some("CmdOrCtrl+Comma"))?)
        .item(&it("revealdata", "Afficher les données de sauvegarde", None)?)
        .separator()
        .item(&it("quit", "Quitter Kraken", Some("CmdOrCtrl+Q"))?)
        .build()?;
    let edit = SubmenuBuilder::new(app, c.l("Édition"))
        .item(&it("undo", "Annuler (menu Édition)", Some("CmdOrCtrl+Z"))?)
        .item(&it("redo", "Rétablir", Some("CmdOrCtrl+Shift+Z"))?)
        .separator()
        .item(&it("front", "Premier plan", Some("CmdOrCtrl+Shift+BracketRight"))?)
        .item(&it("up", "Avancer d’un plan", Some("CmdOrCtrl+BracketRight"))?)
        .item(&it("down", "Reculer d’un plan", Some("CmdOrCtrl+BracketLeft"))?)
        .item(&it("back", "Arrière-plan", Some("CmdOrCtrl+Shift+BracketLeft"))?)
        .build()?;
    let view = SubmenuBuilder::new(app, c.l("Présentation"))
        .item(&it("fit", "Tout afficher (vue)", Some("CmdOrCtrl+Shift+1"))?)
        .item(&it("zoomin", "Zoom avant", Some("CmdOrCtrl+Equal"))?)
        .item(&it("zoomout", "Zoom arrière", Some("CmdOrCtrl+Minus"))?)
        .item(&it("zoomreset", "Taille réelle", Some("CmdOrCtrl+0"))?)
        .separator()
        .item(&it("dots", "Afficher / masquer la grille", Some("CmdOrCtrl+Quote"))?)
        .item(&it("snap", "Aimant (magnétisme de la grille)", Some("CmdOrCtrl+Shift+G"))?)
        .separator()
        .item(&it("side", "Afficher / masquer la barre latérale", Some("CmdOrCtrl+Backslash"))?)
        .item(&it("tab:props", "Propriétés", Some("CmdOrCtrl+Alt+1"))?)
        .item(&it("tab:chat", "Joueurs et messages", Some("CmdOrCtrl+Alt+2"))?)
        .item(&it("tab:npc", "PNJ", Some("CmdOrCtrl+Alt+3"))?)
        .item(&it("tab:audio", "Ambiance sonore", Some("CmdOrCtrl+Alt+4"))?)
        .separator()
        .item(&it("fullscreen", "Plein écran", Some("F11"))?)
        .build()?;
    let help = SubmenuBuilder::new(app, c.l("Aide"))
        .item(&it("help", "Raccourcis de Kraken", Some("F1"))?)
        .item(&it("about", "À propos de Kraken", None)?)
        .build()?;
    let menu = MenuBuilder::new(app).items(&[&file, &edit, &view, &help]).build()?;
    app.set_menu(menu)?;
    *app.state::<RecentMenu>().0.lock().unwrap() = Some(recent);
    rebuild_recent(app);
    Ok(())
}

/// Fichier › Ouvrir un tableau récent : les 8 derniers tableaux existants (liste tenue par la page)
fn rebuild_recent(app: &AppHandle) {
    let Some(sub) = app.state::<RecentMenu>().0.lock().unwrap().clone() else { return };
    let list: Vec<String> = core(app).recent.lock().unwrap().iter().filter(|p| Path::new(p).is_file()).take(8).cloned().collect();
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Ok(items) = sub.items() { for i in items { let _ = sub.remove(&i); } }
        let names: Vec<String> = list.iter().map(|p| Path::new(p).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).collect();
        for (i, p) in list.iter().enumerate() {
            let n = &names[i];
            let dup = names.iter().filter(|x| *x == n).count() > 1;
            let t = if dup { format!("{n} — {}", Path::new(p).parent().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().to_string()).unwrap_or_default()) } else { n.clone() };
            if let Ok(mi) = MenuItemBuilder::with_id(format!("recent:{i}"), t).build(&app2) { let _ = sub.append(&mi); }
        }
        let c = core(&app2);
        if list.is_empty() { if let Ok(mi) = MenuItemBuilder::with_id("recent:none", c.l("Aucun tableau récent")).enabled(false).build(&app2) { let _ = sub.append(&mi); } }
        if let Ok(sep) = tauri::menu::PredefinedMenuItem::separator(&app2) { let _ = sub.append(&sep); }
        if let Ok(mi) = MenuItemBuilder::with_id("recentclear", c.l("Effacer le menu")).enabled(!list.is_empty()).build(&app2) { let _ = sub.append(&mi); }
    });
}

fn menu_event(app: &AppHandle, id: &str) {
    let c = core(app);
    let js = |code: &str| c.js(code);
    match id {
        "new" => js("document.getElementById('bNew').click()"),
        "open" => open_board_dialog(app),
        "save" => js("saveBoard(false)"),
        "saveas" => js("saveBoard(true)"),
        "rename" => js("document.getElementById('boardName').focus()"),
        "importimg" => js("importImagesUI()"),
        "capture" => js("captureScreen()"),
        "exportzip" => js("exportScenario()"),
        "importzip" => media::import_zip(app),
        "prefs" => js("openPrefs()"),
        "revealdata" => media::reveal(&c.board_url()),
        "quit" => app.exit(0),
        "undo" => js("(document.activeElement && document.activeElement.closest && document.activeElement.closest('input,textarea')) ? document.execCommand('undo') : undo()"),
        "redo" => js("(document.activeElement && document.activeElement.closest && document.activeElement.closest('input,textarea')) ? document.execCommand('redo') : redo()"),
        "front" => js("zOrder('front')"), "up" => js("zOrder('up')"), "down" => js("zOrder('down')"), "back" => js("zOrder('back')"),
        "fit" => js("fitView()"), "zoomin" => js("zoomCenter(1.2)"), "zoomout" => js("zoomCenter(1/1.2)"), "zoomreset" => js("zoomCenter(1 / view.z)"),
        "dots" => js("toggleDots()"), "snap" => js("toggleSnap()"), "side" => js("togglePanel()"),
        "help" => js("openHelp()"),
        "about" => js(&format!("toast({})", js_str(&format!("Kraken — Linux — {}", env!("CARGO_PKG_VERSION"))))),
        "fullscreen" => if let Some(w) = app.get_webview_window("main") { let f = w.is_fullscreen().unwrap_or(false); let _ = w.set_fullscreen(!f); },
        "recentclear" => js("clearRecent()"),
        _ if id.starts_with("tab:") => js(&format!("showTab({})", js_str(&id[4..]))),
        _ if id.starts_with("recent:") => {
            let i: usize = id[7..].parse().unwrap_or(usize::MAX);
            let list: Vec<String> = c.recent.lock().unwrap().iter().filter(|p| Path::new(p).is_file()).take(8).cloned().collect();
            match list.get(i) { Some(p) => open_board_file(&c, Path::new(p)), None => c.toast(&c.l("Ce tableau a été déplacé ou supprimé")) }
        }
        _ => {}
    }
}

// ---------- démarrage ----------

fn boot_script(c: &Core) -> String {
    let mut boot = String::from("window.__krakenNative = true; window.__krakenOS = 'linux';");
    boot += &format!("window.__krakenFonts = {};", js_json(&json!(fonts::families())));
    if let Ok(b) = fs::read_to_string(c.board_url()) {
        if !b.is_empty() {
            boot += &format!("window.__krakenBoard = {};", js_str(&b));
            if let Ok(o) = serde_json::from_str::<Value>(&b) {
                if let Some(fp) = o["filePath"].as_str().filter(|s| !s.is_empty()) { c.set_doc(Some(PathBuf::from(fp))); }
            }
        }
    }
    if let Ok(p) = fs::read_to_string(c.prefs_url()) { if !p.is_empty() { boot += &format!("window.__krakenPrefs = {};", js_str(&p)); } }
    boot += &format!("window.__krakenI18n = {}; window.__krakenLangs = {};", js_json(&json!(c.i18n)), js_json(&json!(c.i18n_langs)));
    boot + "\n" + SHIM
}

fn main() {
    let srv = PlayerServer::new();
    let srv_exit = srv.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(srv.clone())
        .manage(EmbedHost::new())
        .manage(RecentMenu(Mutex::new(None)))
        .register_asynchronous_uri_scheme_protocol("kraken-asset", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || responder.respond(asset_response(&app, &req)));
        })
        .invoke_handler(tauri::generate_handler![kraken])
        .setup(move |app| {
            let c: CoreRef = Arc::new(Core::new(app.handle().clone()));
            app.manage(c.clone());
            srv.attach(c.clone());
            c.trash_removed_media();   // reste d'une session interrompue
            build_menu(app.handle())?;
            let selftest = std::env::var("KRAKEN_SELFTEST").ok().and_then(|p| fs::read_to_string(p).ok());
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Kraken")
                .inner_size(1440.0, 900.0)
                .min_inner_size(640.0, 480.0)
                .center()
                .disable_drag_drop_handler()
                .initialization_script(&boot_script(&c))
                .on_page_load(move |w, p| {
                    if p.event() == PageLoadEvent::Finished {
                        if let Some(code) = &selftest { let _ = w.eval(code); }
                    }
                })
                .build()?;
            Ok(())
        })
        .on_menu_event(|app, ev| menu_event(app, ev.id().as_ref()))
        .build(tauri::generate_context!())
        .expect("démarrage de Kraken impossible")
        .run(move |app, ev| {
            if let tauri::RunEvent::Exit = ev {
                srv_exit.stop();
                if let Some(c) = app.try_state::<CoreRef>() { c.trash_removed_media(); }
            }
        });
}
