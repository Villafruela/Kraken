// État partagé de l'app et rangement des médias — même organisation que la version macOS :
// tableau « Nom/Nom.json » + médias dans « Nom/ » (images/, audio/, pdf/, video/, fonts/, joueurs/) ;
// ancien rangement « Nom.json » + « Nom/ » à côté encore lu ; dossier de session tant que le tableau n'a pas
// de fichier ; médias retirés gardés de côté pendant la session puis mis à la corbeille.
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tauri::{AppHandle, Manager};
use unicode_normalization::UnicodeNormalization;

pub const MEDIA_DIRS: [&str; 4] = ["images/", "audio/", "pdf/", "video/"];

pub struct Core {
    pub app: AppHandle,
    pub support_dir: PathBuf,
    pub doc_url: Mutex<Option<PathBuf>>,
    pub known_dirs: Mutex<HashSet<PathBuf>>,
    pub boards_dir: Mutex<Option<PathBuf>>,
    pub recent: Mutex<Vec<String>>,
    pub thumbs: Mutex<HashMap<String, Vec<u8>>>,
    /// « audio/Titre.mp3 » -> « audio/musique/<playlist>/Titre.mp3 » (envoyé par la page)
    pub audio_layout: Mutex<HashMap<String, String>>,
    pub ui_lang: Mutex<String>,
    /// bibliothèque audio partagée entre tableaux (Réglages › Audio) : morceaux référencés « lib:<chemin relatif> »
    pub audio_lib: Mutex<Option<PathBuf>>,
    /// code -> { texte français -> traduction } ; langues [code, nom, locale]
    pub i18n: HashMap<String, HashMap<String, String>>,
    pub i18n_langs: Vec<[String; 3]>,
}

pub type CoreRef = Arc<Core>;

pub fn core(app: &AppHandle) -> CoreRef {
    app.state::<CoreRef>().inner().clone()
}

/// Fichiers interface_PAYS_langue.json : ceux de l'app, puis ceux de « <données>/Kraken/i18n » (sans recompiler)
fn load_i18n(support: &Path) -> (HashMap<String, HashMap<String, String>>, Vec<[String; 3]>) {
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut langs: HashMap<String, [String; 3]> = HashMap::new();
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    if let Some(d) = crate::server::WEB.get_dir("i18n") {
        for f in d.files() { files.push((f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), f.contents().to_vec())); }
    }
    if let Ok(rd) = fs::read_dir(support.join("i18n")) {
        let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect(); v.sort();
        for p in v { if let Ok(b) = fs::read(&p) { files.push((p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), b)); } }
    }
    for (name, bytes) in files {
        let Some(code) = name.strip_prefix("interface_").and_then(|s| s.strip_suffix(".json")) else { continue };
        let b = code.as_bytes();
        if !(b.len() == 5 && b[0].is_ascii_uppercase() && b[1].is_ascii_uppercase() && b[2] == b'_' && b[3].is_ascii_lowercase() && b[4].is_ascii_lowercase()) { continue; }
        let Ok(o) = serde_json::from_slice::<Value>(&bytes) else { continue };
        let e = out.entry(code.to_string()).or_default();
        if let Some(s) = o["strings"].as_object() { for (k, v) in s { if let Some(v) = v.as_str() { e.insert(k.clone(), v.to_string()); } } }
        let loc_def = { let (a, b) = code.split_once('_').unwrap(); format!("{b}-{a}") };
        langs.insert(code.to_string(), [code.to_string(), o["meta"]["langue"].as_str().unwrap_or(code).to_string(), o["meta"]["locale"].as_str().map(String::from).unwrap_or(loc_def)]);
    }
    let first = ["GB_en", "US_en", "ES_es", "FR_fr"];
    let mut list: Vec<[String; 3]> = first.iter().filter_map(|c| langs.get(*c).cloned()).collect();
    let mut rest: Vec<&String> = langs.keys().filter(|k| !first.contains(&k.as_str())).collect(); rest.sort();
    list.extend(rest.into_iter().filter_map(|k| langs.get(k).cloned()));
    (out, list)
}

impl Core {
    pub fn new(app: AppHandle) -> Core {
        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share"));
        let folder = std::env::var("KRAKEN_SUPPORT").unwrap_or_else(|_| "Kraken".into());
        let support_dir = base.join(folder);
        let _ = fs::create_dir_all(&support_dir);
        let (i18n, i18n_langs) = load_i18n(&support_dir);
        // langue : celle des réglages (anglais à la première utilisation, français pour les réglages d'avant la traduction)
        let lang = fs::read_to_string(support_dir.join("prefs.json")).ok()
            .map(|p| serde_json::from_str::<Value>(&p).ok().and_then(|o| o["lang"].as_str().map(String::from)).unwrap_or_else(|| "FR_fr".into()))
            .unwrap_or_else(|| "GB_en".into());
        Core {
            app,
            support_dir,
            doc_url: Mutex::new(None),
            known_dirs: Mutex::new(HashSet::new()),
            boards_dir: Mutex::new(None),
            recent: Mutex::new(vec![]),
            thumbs: Mutex::new(HashMap::new()),
            audio_layout: Mutex::new(HashMap::new()),
            ui_lang: Mutex::new(lang),
            audio_lib: Mutex::new(None),
            i18n,
            i18n_langs,
        }
    }

    // ---------- textes de l'interface ----------

    /// Texte dans la langue choisie ; « {nom} » remplacé par vars
    pub fn l(&self, s: &str) -> String { self.lv(s, &[]) }
    pub fn lv(&self, s: &str, vars: &[(&str, String)]) -> String {
        let lang = self.ui_lang.lock().unwrap().clone();
        let mut r = self.i18n.get(&lang).and_then(|m| m.get(s)).cloned().unwrap_or_else(|| s.to_string());
        for (k, v) in vars { r = r.replace(&format!("{{{k}}}"), v); }
        r
    }

    pub fn board_url(&self) -> PathBuf { self.support_dir.join("board.json") }
    pub fn prefs_url(&self) -> PathBuf { self.support_dir.join("prefs.json") }
    pub fn session_assets_dir(&self) -> PathBuf { self.support_dir.join("session-assets") }
    pub fn removed_dir(&self) -> PathBuf { self.support_dir.join("removed-media") }

    // ---------- rangement « Nom/Nom.json » ----------

    pub fn same_name(a: &str, b: &str) -> bool { a.nfc().eq(b.nfc()) }
    pub fn is_board_dir(json: &Path) -> bool {
        let parent = json.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let stem = json.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        !stem.is_empty() && Self::same_name(&parent, &stem)
    }
    /// Dossier du tableau : « Nom/Nom.json » -> « Nom/ » ; ancien rangement « Nom.json » + « Nom/ » à côté
    pub fn sidecar(json: &Path) -> PathBuf {
        if Self::is_board_dir(json) { json.parent().map(Path::to_path_buf).unwrap_or_default() } else { json.with_extension("") }
    }
    /// Fichier choisi dans la fenêtre Enregistrer : « Dossier/Nom.json » -> « Dossier/Nom/Nom.json » (« Nom 2 » si pris)
    pub fn board_file_url_for(&self, chosen: &Path) -> PathBuf {
        if Self::is_board_dir(chosen) { return chosen.to_path_buf(); }
        let parent = chosen.parent().map(Path::to_path_buf).unwrap_or_default();
        let base = chosen.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Kraken".into());
        let cur = self.doc().map(|d| canon(&d));
        let (mut name, mut i) = (base.clone(), 2);
        loop {
            let u = parent.join(&name).join(format!("{name}.json"));
            if !parent.join(&name).exists() || Some(canon(&u)) == cur { return u; }
            name = format!("{base} {i}"); i += 1;
        }
    }
    /// Passe un tableau au rangement « Nom/Nom.json » ; renvoie son nouvel emplacement
    pub fn adopt_layout(json: &Path) -> PathBuf {
        if !json.exists() { return json.to_path_buf(); }
        let base = json.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if Self::is_board_dir(json) {
            // archive d'avant : « Nom/Nom.json » + « Nom/Nom/… » -> médias remontés d'un niveau
            let dir = json.parent().unwrap().to_path_buf(); let inner = dir.join(&base);
            if inner.is_dir() {
                if let Ok(rd) = fs::read_dir(&inner) { for e in rd.flatten() { let to = dir.join(e.file_name()); if !to.exists() { let _ = move_path(&e.path(), &to); } } }
                if fs::read_dir(&inner).map(|r| r.flatten().all(|e| e.file_name() == ".DS_Store")).unwrap_or(false) { let _ = fs::remove_dir_all(&inner); }
            }
            return json.to_path_buf();
        }
        let dir = json.with_extension(""); let dest = dir.join(format!("{base}.json"));
        if fs::create_dir_all(&dir).is_err() || dest.exists() { return json.to_path_buf(); }
        match move_path(json, &dest) { Ok(()) => dest, Err(_) => json.to_path_buf() }
    }

    pub fn doc(&self) -> Option<PathBuf> { self.doc_url.lock().unwrap().clone() }
    /// Change le tableau courant ; l'ancien dossier de médias reste consultable pendant la session
    pub fn set_doc(&self, p: Option<PathBuf>) {
        let mut d = self.doc_url.lock().unwrap();
        if *d == p { return; }
        if let Some(old) = d.take() { self.known_dirs.lock().unwrap().insert(Self::sidecar(&old)); }
        *d = p;
    }
    pub fn assets_dir(&self) -> PathBuf {
        self.doc().map(|d| Self::sidecar(&d)).unwrap_or_else(|| self.session_assets_dir())
    }

    // ---------- noms des médias ----------

    pub fn set_audio_layout(&self, raw: &Value) {
        let mut out = HashMap::new();
        if let Some(o) = raw.as_object() {
            for (k, v) in o {
                let Some(v) = v.as_str() else { continue };
                let last = |s: &str| s.rsplit('/').next().unwrap_or("").to_string();
                if !k.starts_with("audio/") || !v.starts_with("audio/") || last(k) != last(v) { continue; }
                if v.split('/').any(|p| p.is_empty() || p == "." || p == "..") { continue; }
                out.insert(k.clone(), v.to_string());
            }
        }
        *self.audio_layout.lock().unwrap() = out;
    }

    /// « fichier.png » -> images/fichier.png ; « audio/… » rangé selon la page ; « pdf/… », « video/… », « fonts/… » gardent leur dossier
    pub fn asset_rel(&self, name: &str) -> String {
        if let Some(r) = self.audio_layout.lock().unwrap().get(name) { return r.clone(); }
        let last = name.rsplit('/').next().unwrap_or(name);
        for dir in MEDIA_DIRS.iter().chain(["fonts/"].iter()) {
            if name.starts_with(dir) { return format!("{dir}{last}"); }
        }
        format!("images/{last}")
    }
    /// Ancien rangement : images à la racine du dossier de médias
    pub fn legacy_rel(&self, name: &str) -> String {
        let last = name.rsplit('/').next().unwrap_or(name);
        if name.starts_with("audio/") || name.starts_with("pdf/") { self.asset_rel(name) } else { last.to_string() }
    }

    /// Cherche un média : dossier courant, dossier de session, dossiers vus pendant la session, médias retirés
    pub fn locate_asset(&self, name: &str) -> Option<PathBuf> {
        // fichier audio lié (resté à sa place) : « ext:<chemin absolu> »
        if let Some(p) = name.strip_prefix("ext:") { let u = PathBuf::from(p); return u.is_file().then_some(u); }
        // morceau de la bibliothèque partagée : « lib:<chemin relatif> »
        if name.starts_with("lib:") { return self.lib_file(name); }
        let clean = self.asset_rel(name);
        let last = name.rsplit('/').next().unwrap_or("").to_string();
        if last.is_empty() || last.starts_with('.') || name.split('/').any(|p| p == "..") { return None; }
        let is_audio = name.starts_with("audio/");
        let mut dirs = vec![self.assets_dir(), self.session_assets_dir()];
        dirs.extend(self.known_dirs.lock().unwrap().iter().cloned());
        dirs.push(self.removed_dir());
        for dir in dirs {
            let mut rels = vec![clean.clone(), self.legacy_rel(name)];
            if is_audio { rels.push(format!("audio/{last}")); }
            for rel in rels { let u = dir.join(&rel); if u.is_file() { return Some(u); } }
            // audio rangé dans un autre sous-dossier (playlist renommée depuis le dernier enregistrement)
            if is_audio { if let Some(u) = find_file(&dir.join("audio"), &last, 4) { return Some(u); } }
        }
        None
    }

    /// « lib:<rel> » -> fichier de la bibliothèque (None si pas de bibliothèque, chemin hors bibliothèque ou fichier absent)
    pub fn lib_file(&self, r: &str) -> Option<PathBuf> {
        let base = self.audio_lib.lock().unwrap().clone()?;
        let rel = r.strip_prefix("lib:")?;
        if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|p| p.is_empty() || p == "." || p == "..") { return None; }
        let u = base.join(rel);
        u.is_file().then_some(u)
    }
    /// Fichier situé dans la bibliothèque -> « lib:<rel> », sinon None
    pub fn lib_ref(&self, p: &Path) -> Option<String> {
        let base = canon(&self.audio_lib.lock().unwrap().clone()?);
        let rel = canon(p).strip_prefix(&base).ok()?.to_string_lossy().to_string();
        (!rel.is_empty()).then(|| format!("lib:{rel}"))
    }

    pub fn new_asset_url(&self, name: &str) -> std::io::Result<PathBuf> {
        let u = self.assets_dir().join(self.asset_rel(name));
        if let Some(p) = u.parent() { fs::create_dir_all(p)?; }
        Ok(u)
    }

    /// Nom d'un média importé, d'après son nom d'origine rendu portable : « <dossier><nom>.<ext> », numéroté s'il existe
    pub fn new_media_name(&self, title: &str, ext: &str, dir: &str, fallback: &str, taken: &[String]) -> String {
        let e = portable_name(&ext.to_lowercase(), "bin"); let base = portable_name(title, fallback);
        let used: HashSet<String> = taken.iter().map(|t| t.to_lowercase()).collect();
        let mut name = format!("{dir}{base}.{e}"); let mut i = 2;
        while used.contains(&name.to_lowercase()) || self.locate_asset(&name).is_some() { name = format!("{dir}{base}_{i}.{e}"); i += 1; }
        name
    }
    pub fn new_audio_name(&self, title: &str, ext: &str, taken: &[String]) -> String {
        self.new_media_name(title, if ext.is_empty() { "mp3" } else { ext }, "audio/", "audio", taken)
    }

    /// Anciens noms créés par Kraken : 8 caractères [0-9a-z] + extension de 2 à 5 caractères
    pub fn is_generated(name: &str) -> bool {
        let Some((stem, ext)) = name.rsplit_once('.') else { return false };
        stem.len() == 8 && stem.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
            && (2..=5).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
    }

    /// Retire du dossier de médias les fichiers que le tableau n'utilise plus ; renvoie leur nombre
    pub fn prune_media(&self, target: &Path, keep: &[String]) -> usize {
        let keep: HashSet<String> = keep.iter().map(|n| self.asset_rel(n)).collect();
        let mut files: Vec<(PathBuf, String, bool)> = vec![];   // (fichier, chemin relatif, rangé dans un sous-dossier de médias)
        for sub in std::iter::once("").chain(MEDIA_DIRS.iter().copied()) {
            let dir = target.join(sub);
            if sub == "audio/" {
                let mut all = vec![]; walk_files(&dir, &mut all, 6);
                for f in all { if let Ok(rel) = f.strip_prefix(&dir) { let r = format!("audio/{}", rel.to_string_lossy()); files.push((f, r, true)); } }
            } else if let Ok(rd) = fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    files.push((e.path(), if sub.is_empty() { format!("images/{n}") } else { format!("{sub}{n}") }, !sub.is_empty()));
                }
            }
        }
        let mut n = 0;
        for (f, rel, managed) in files {
            let name = f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if !f.is_file() || name == ".DS_Store" { continue; }
            if !managed && (name.to_lowercase().ends_with(".json") || !Self::is_generated(&name)) { continue; }
            if keep.contains(&rel) { continue; }
            let hold = self.removed_dir().join(&rel);
            if let Some(p) = hold.parent() { let _ = fs::create_dir_all(p); }
            let ok = if hold.exists() { fs::remove_file(&f).is_ok() } else { move_path(&f, &hold).is_ok() };
            if ok { n += 1; }
        }
        remove_empty_dirs(&target.join("audio"));
        n
    }

    /// Fin de session : les médias retirés partent à la corbeille
    pub fn trash_removed_media(&self) {
        let d = self.removed_dir();
        if !d.exists() { return; }
        let named = self.support_dir.join(self.lv("Médias retirés par Kraken {date}", &[("date", chrono_stamp())]));
        if fs::rename(&d, &named).is_ok() {
            if trash::delete(&named).is_err() { let _ = fs::remove_dir_all(&named); }
        } else if trash::delete(&d).is_err() { let _ = fs::remove_dir_all(&d); }
    }

    // ---------- page ----------

    pub fn js(&self, code: &str) {
        if let Some(w) = self.app.get_webview_window("main") { let _ = w.eval(code); }
    }
    pub fn toast(&self, msg: &str) { self.js(&format!("toast({})", js_str(msg))); }
}

/// Nom de fichier portable : sans accents, espaces -> « _ », uniquement lettres, chiffres, « _ », « - » et « . »
pub fn portable_name(s: &str, fallback: &str) -> String {
    let latin = deunicode::deunicode(s);
    let mut out = String::new();
    for ch in latin.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '.' { out.push(ch); }
        else if !out.ends_with('_') { out.push('_'); }
    }
    while out.contains("__") { out = out.replace("__", "_"); }
    let out = out.trim_matches(|c| c == '_' || c == '.' || c == '-').to_string();
    if out.is_empty() { fallback.to_string() } else { out.chars().take(80).collect() }
}

/// Chaîne JSON telle que JSON.stringify l'écrit (barres obliques non échappées)
pub fn json_quote(s: &str) -> String { serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\"")) }

pub fn canon(p: &Path) -> PathBuf { fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()) }

fn find_file(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    let mut subs = vec![];
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() { subs.push(p); } else if e.file_name().to_string_lossy() == name { return Some(p); }
    }
    if depth == 0 { return None; }
    subs.into_iter().find_map(|s| find_file(&s, name, depth - 1))
}
pub fn walk_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() { if depth > 0 { walk_files(&p, out, depth - 1); } } else { out.push(p); }
    }
}
/// Retire les sous-dossiers vides ; garde le dossier lui-même
pub fn remove_empty_dirs(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            remove_empty_dirs(&p);
            if fs::read_dir(&p).map(|r| r.flatten().all(|x| x.file_name() == ".DS_Store")).unwrap_or(false) { let _ = fs::remove_dir_all(&p); }
        }
    }
}

pub fn js_str(s: &str) -> String { serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()) }
pub fn json(v: &Value) -> String { serde_json::to_string(v).unwrap_or_else(|_| "null".into()) }

pub fn new_id() -> String {
    use rand::Rng;
    const C: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut r = rand::thread_rng();
    (0..8).map(|_| C[r.gen_range(0..C.len())] as char).collect()
}

/// Déplace un fichier ou un dossier (copie + suppression si le renommage traverse des disques)
pub fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if fs::rename(from, to).is_ok() { return Ok(()); }
    copy_recursive(from, to)?;
    if from.is_dir() { fs::remove_dir_all(from) } else { fs::remove_file(from) }
}
pub fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() { copy_recursive(&e.path(), &to.join(e.file_name()))?; }
        Ok(())
    } else {
        if let Some(p) = to.parent() { fs::create_dir_all(p)?; }
        fs::copy(from, to).map(|_| ())
    }
}

/// Date et heure locales « JJ-MM-AA HHhMM » (heure locale via `date`)
pub fn chrono_stamp() -> String { date_fmt("+%d-%m-%y %Hh%M").unwrap_or_else(|| "session".into()) }
pub fn date_fmt(f: &str) -> Option<String> {
    std::process::Command::new("date").arg(f).output().ok()
        .and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// ~/chemin pour l'affichage
pub fn tilde(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    match std::env::var("HOME") { Ok(h) if !h.is_empty() && s.starts_with(&h) => format!("~{}", &s[h.len()..]), _ => s }
}

/// Programme disponible dans le PATH ?
pub fn which(tool: &str) -> Option<PathBuf> {
    if tool.contains('/') { let p = PathBuf::from(tool); return p.is_file().then_some(p); }
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(tool)).find(|p| p.is_file()))
}
pub fn run(tool: &str, args: &[&str]) -> bool {
    std::process::Command::new(tool).args(args).stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false)
}
pub fn output(tool: &str, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new(tool).args(args).stdin(std::process::Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}
