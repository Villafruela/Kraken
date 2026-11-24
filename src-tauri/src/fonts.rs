// Polices des blocs texte rangées avec le tableau : « <nom>/fonts/ » + fonts/fonts.json
// ({ famille: [{ file, weight, style }] }) — même format que la version macOS, donc les archives passent d'un
// système à l'autre. Les polices installées sont trouvées avec fontconfig (fc-list) ; une face d'une collection
// .ttc/.otc est réécrite en fichier autonome, lisible par les navigateurs.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Map, Value};

use crate::core::{output, Core};

#[derive(Clone, Debug)]
pub struct Face { pub families: Vec<String>, pub file: PathBuf, pub index: u32, pub weight: i64, pub italic: bool }

/// Faces installées (fc-list), lues une fois
fn faces() -> &'static Vec<Face> {
    static F: OnceLock<Vec<Face>> = OnceLock::new();
    F.get_or_init(|| {
        let out = output("fc-list", &["--format", "%{family}\t%{weight}\t%{slant}\t%{index}\t%{file}\n"]).unwrap_or_default();
        out.lines().filter_map(|l| {
            let p: Vec<&str> = l.splitn(5, '\t').collect();
            if p.len() < 5 { return None; }
            let families: Vec<String> = p[0].split(',').map(|s| s.trim().replace("\\-", "-")).filter(|s| !s.is_empty()).collect();
            if families.is_empty() { return None; }
            Some(Face { families, weight: p[1].trim().parse().unwrap_or(80), italic: p[2].trim().parse::<i64>().unwrap_or(0) > 0, index: p[3].trim().parse().unwrap_or(0), file: PathBuf::from(p[4].trim()) })
        }).collect()
    })
}

/// Familles installées (premier nom de chaque face), triées, pour les menus de police
pub fn families() -> Vec<String> {
    let set: HashSet<String> = faces().iter().map(|f| f.families[0].clone()).filter(|f| !f.starts_with('.')).collect();
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

pub fn installed(family: &str) -> bool { faces().iter().any(|f| f.families.iter().any(|n| n == family)) }

/// poids fontconfig -> poids CSS
fn css_weight(w: i64) -> i64 {
    match w { ..=20 => 100, 21..=45 => 200, 46..=65 => 300, 66..=90 => 400, 91..=140 => 500, 141..=190 => 600, 191..=202 => 700, 203..=207 => 800, _ => 900 }
}

fn safe(s: &str) -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).collect() }

/// Une face d'une collection TrueType/OpenType -> fichier sfnt autonome
fn extract_ttc(data: &[u8], index: u32) -> Option<(Vec<u8>, &'static str)> {
    let be32 = |o: usize| -> Option<u32> { data.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) };
    let be16 = |o: usize| -> Option<u16> { data.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]])) };
    let base = if &data.get(0..4)? == b"ttcf" { be32(12 + 4 * index as usize)? as usize } else { 0 };
    let n = be16(base + 4)? as usize;
    let mut tables: Vec<(u32, Vec<u8>)> = vec![];
    for i in 0..n {
        let r = base + 12 + 16 * i;
        let (tag, off, len) = (be32(r)?, be32(r + 8)? as usize, be32(r + 12)? as usize);
        tables.push((tag, data.get(off..off + len)?.to_vec()));
    }
    tables.sort_by_key(|t| t.0);
    let cff = tables.iter().any(|t| t.0 == 0x43464620);
    let sum = |d: &[u8]| -> u32 { d.chunks(4).fold(0u32, |s, c| { let mut b = [0u8; 4]; b[..c.len()].copy_from_slice(c); s.wrapping_add(u32::from_be_bytes(b)) }) };
    let mut p2 = 1usize; let mut log = 0u16;
    while p2 * 2 <= n { p2 *= 2; log += 1; }
    let mut out: Vec<u8> = vec![];
    out.extend_from_slice(&(if cff { 0x4F54544Fu32 } else { 0x00010000 }).to_be_bytes());
    for v in [n as u16, (p2 * 16) as u16, log, (n * 16 - p2 * 16) as u16] { out.extend_from_slice(&v.to_be_bytes()); }
    let mut offset = 12 + 16 * n; let mut head_off: Option<usize> = None; let mut body: Vec<u8> = vec![];
    for (tag, mut d) in tables {
        if tag == 0x68656164 && d.len() >= 12 { d[8..12].copy_from_slice(&[0; 4]); head_off = Some(offset); }
        for v in [tag, sum(&d), offset as u32, d.len() as u32] { out.extend_from_slice(&v.to_be_bytes()); }
        let pad = (4 - d.len() % 4) % 4;
        offset += d.len() + pad;
        body.extend_from_slice(&d); body.extend(std::iter::repeat(0u8).take(pad));
    }
    out.extend_from_slice(&body);
    if let Some(h) = head_off { let adj = 0xB1B0AFBAu32.wrapping_sub(sum(&out)); out[h + 8..h + 12].copy_from_slice(&adj.to_be_bytes()); }
    Some((out, if cff { "otf" } else { "ttf" }))
}

/// Styles installés d'une famille, écrits dans « dir/fonts/ »
fn export_system_faces(family: &str, dir: &Path) -> Vec<Value> {
    let mut out = vec![]; let mut seen = HashSet::new();
    for f in faces().iter().filter(|f| f.families.iter().any(|n| n == family)) {
        let ext = f.file.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let stem = safe(&f.file.file_stem().and_then(|s| s.to_str()).unwrap_or("font").to_string());
        // index >> 16 : instance nommée d'une police variable (le fichier entier est déjà copié avec l'index 0)
        if f.index >> 16 != 0 { continue; }
        let (bytes, ext) = match ext.as_str() {
            "ttf" | "otf" | "woff" | "woff2" if f.index == 0 => match fs::read(&f.file) { Ok(b) => (b, ext.clone()), Err(_) => continue },
            "ttc" | "otc" => match fs::read(&f.file).ok().and_then(|d| extract_ttc(&d, f.index)) { Some((b, e)) => (b, e.to_string()), None => continue },
            _ => continue,
        };
        let name = format!("fonts/{stem}{}.{ext}", if f.index > 0 { format!("-{}", f.index) } else { String::new() });
        if !seen.insert(name.clone()) { continue; }
        if fs::write(dir.join(&name), &bytes).is_ok() {
            out.push(json!({ "file": name, "weight": css_weight(f.weight), "style": if f.italic { "italic" } else { "normal" } }));
        }
    }
    out
}

pub fn read_manifest(dir: &Path) -> BTreeMap<String, Vec<Value>> {
    fs::read(dir.join("fonts/fonts.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}

/// Range dans « dir/fonts/ » les polices des familles demandées (installées, ou reprises d'un autre dossier de tableau).
/// prune : met de côté les fichiers des familles qui ne sont plus utilisées.
pub fn bundle_fonts(core: &Core, families: &[String], dir: &Path, prune: bool) -> BTreeMap<String, Vec<Value>> {
    let fdir = dir.join("fonts");
    let have = read_manifest(dir);
    let exists = |faces: &Vec<Value>, base: &Path| faces.iter().all(|f| base.join(f["file"].as_str().unwrap_or("-")).is_file());
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let wanted: HashSet<&String> = families.iter().filter(|f| !f.is_empty()).collect();
    for fam in wanted {
        if let Some(f) = have.get(fam) { if !f.is_empty() && exists(f, dir) { out.insert(fam.clone(), f.clone()); continue; } }
        let _ = fs::create_dir_all(&fdir);
        if installed(fam) {
            let f = export_system_faces(fam, dir);
            if !f.is_empty() { out.insert(fam.clone(), f); }
            continue;
        }
        let mut srcs = vec![core.assets_dir(), core.session_assets_dir()];
        srcs.extend(core.known_dirs.lock().unwrap().iter().cloned());
        for src in srcs {
            if src == dir { continue; }
            let Some(f) = read_manifest(&src).get(fam).cloned() else { continue };
            if f.is_empty() || !exists(&f, &src) { continue; }
            for face in &f {
                let rel = face["file"].as_str().unwrap_or("");
                let dst = dir.join(rel);
                if !dst.exists() { let _ = fs::copy(src.join(rel), &dst); }
            }
            out.insert(fam.clone(), f); break;
        }
    }
    if prune {
        let keep: HashSet<String> = out.values().flatten().filter_map(|f| f["file"].as_str()).map(|s| s.rsplit('/').next().unwrap_or(s).to_string()).collect();
        if let Ok(rd) = fs::read_dir(&fdir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n == "fonts.json" || keep.contains(&n) { continue; }
                let hold = core.removed_dir().join("fonts").join(&n);
                let _ = fs::create_dir_all(hold.parent().unwrap());
                if hold.exists() { let _ = fs::remove_file(e.path()); } else { let _ = crate::core::move_path(&e.path(), &hold); }
            }
        }
    }
    if !out.is_empty() || fdir.exists() {
        let mut merged: BTreeMap<String, Vec<Value>> = if prune { BTreeMap::new() } else { have.clone() };
        for (k, v) in &out { merged.insert(k.clone(), v.clone()); }
        let _ = fs::create_dir_all(&fdir);
        let m: Map<String, Value> = merged.into_iter().map(|(k, v)| (k, Value::Array(v))).collect();
        let _ = fs::write(fdir.join("fonts.json"), serde_json::to_vec_pretty(&Value::Object(m)).unwrap_or_default());
    }
    out
}

/// Pour la page : styles rangés avec le tableau, « installed » = police aussi installée sur cet ordinateur
pub fn send_font_faces(core: &Core, families: &[String]) {
    let man = bundle_fonts(core, families, &core.assets_dir(), false);
    let mut list = vec![];
    let inst: HashMap<&String, bool> = man.keys().map(|k| (k, installed(k))).collect();
    for (fam, f) in &man {
        for face in f { let mut e = face.clone(); e["family"] = json!(fam); e["installed"] = json!(inst[fam]); list.push(e); }
    }
    core.js(&format!("window.onFontFaces && onFontFaces({})", crate::core::json(&Value::Array(list))));
}
