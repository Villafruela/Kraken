// Kraken pour Linux — pont entre la page (écrite pour la coquille macOS / WKWebView) et la coquille Tauri.
// La page envoie ses commandes par window.webkit.messageHandlers.kraken.postMessage({ cmd, … }) :
// on les transmet à Rust (commande « kraken »). Rust répond en appelant les fonctions globales de la page.
// L'ambiance sonore (platines A/B et bruitages) est jouée ici, avec des éléments <audio>.
(() => {
  if (window.__krakenShim) return;
  window.__krakenShim = true;
  const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
  const send = msg => { invoke('kraken', { msg }).catch(e => console.error('kraken', msg && msg.cmd, e)); };

  /* ---------- ambiance sonore ---------- */
  // Continuité (comme la version macOS) : un morceau en boucle avec « cont » > 0 se relance sous lui-même avant
  // la fin, en fondu enchaîné à puissance constante (pas de coupure à la jonction).
  const players = {};   // clé (« A », « B », « sfx:<id> ») -> HTMLAudioElement
  const vols = {}, cont = {}, joins = {};   // volume voulu ; durée du fondu de continuité ; fondu en cours { old, dur }
  let timer = null, tick = 0;
  const src = file => 'kraken-asset://f/' + encodeURIComponent(file);
  const clamp01 = v => Math.max(0, Math.min(1, +v || 0));
  function pushState(){
    const st = {};
    for (const [k, a] of Object.entries(players)) st[k] = { t: a.currentTime || 0, d: isFinite(a.duration) ? a.duration : 0, p: !a.paused && !a.ended };
    if (window.onAudioState) window.onAudioState(st);
    if (!Object.keys(players).length && timer){ clearInterval(timer); timer = null; }
  }
  const startTimer = () => { if (!timer) timer = setInterval(step, 50); };
  // WebKitGTK : le lecteur <audio> refuse les adresses kraken-asset:// (FormatError), alors que fetch les lit.
  // On joue donc une copie en mémoire (adresse blob:), gardée pour les 16 derniers fichiers.
  const blobs = new Map();   // fichier -> Promise<adresse blob:>
  const inUse = f => Object.values(players).some(p => p.__file === f) || Object.values(joins).some(j => j.old.__file === f);
  function blobUrl(file){
    let p = blobs.get(file);
    if (p){ blobs.delete(file); blobs.set(file, p); return p; }
    p = fetch(src(file)).then(r => { if (!r.ok) throw new Error(r.status); return r.blob(); }).then(b => URL.createObjectURL(b));
    p.catch(() => blobs.delete(file));
    blobs.set(file, p);
    for (const [f, q] of blobs){
      if (blobs.size <= 16) break;
      if (f === file || inUse(f)) continue;
      blobs.delete(f); q.then(u => URL.revokeObjectURL(u), () => {});
    }
    return p;
  }
  const play = el => { el.__play = true; if (el.getAttribute('src')) el.play().catch(() => {}); };
  const kill = el => { el.__dead = true; el.__play = false; try { el.pause(); el.removeAttribute('src'); el.load(); } catch(_){} };
  function endJoin(key){
    const j = joins[key]; if (!j) return;
    delete joins[key]; kill(j.old);
    if (players[key]) players[key].volume = vols[key] ?? 1;
  }
  function setLoop(key, b){
    const c = +b.cont || 0;
    if (b.loop && c > 0) cont[key] = c; else delete cont[key];
    if (players[key]) players[key].loop = !!b.loop && !cont[key];
  }
  function newEl(key, file){
    const el = new Audio();
    el.preload = 'auto';
    el.addEventListener('ended', () => ended(key, el, 'end'));
    el.addEventListener('error', () => { if (!el.__dead) ended(key, el, el.currentTime > 0 ? 'error' : 'missing'); });
    el.__file = file;
    blobUrl(file).then(u => { if (el.__dead) return; el.src = u; if (el.__play) el.play().catch(() => {}); },
                       () => { if (!el.__dead) ended(key, el, 'missing'); });
    return el;
  }
  function step(){
    for (const [key, c] of Object.entries(cont)){
      const p = players[key];
      if (joins[key] || !p || p.paused || !isFinite(p.duration) || p.duration < 3) continue;
      const left = p.duration - p.currentTime;
      if (left > Math.min(c, p.duration / 3)) continue;
      const q = newEl(key, p.__file); q.loop = false; q.volume = 0; q.__file = p.__file;
      play(q);
      players[key] = q;
      joins[key] = { old: p, dur: Math.max(0.05, left) };
    }
    for (const [key, j] of Object.entries(joins)){
      const q = players[key];
      if (!q){ kill(j.old); delete joins[key]; continue; }
      const e = Math.min(1, (q.currentTime || 0) / j.dur), v = vols[key] ?? 1;
      q.volume = clamp01(v * Math.sin(e * Math.PI / 2));
      j.old.volume = clamp01(v * Math.cos(e * Math.PI / 2));
      if (e >= 1) endJoin(key);
    }
    if (++tick % 5 === 0) pushState();
  }
  function ended(key, a, why){
    if (players[key] !== a) return;   // ancien lecteur d'un fondu de continuité : ignoré
    delete players[key]; endJoin(key);
    kill(a);
    if (window.onAudioEnded) window.onAudioEnded(key, why);
    pushState();
  }
  function audio(b){
    const key = b.key || '', a = players[key];
    switch (b.op){
      case 'play': {
        if (a){ kill(a); delete players[key]; }
        endJoin(key);
        if (!b.file) break;
        vols[key] = clamp01(b.vol ?? 1);
        const el = newEl(key, b.file); el.__file = b.file; el.volume = vols[key];
        players[key] = el;
        setLoop(key, b);
        const at = +b.at || 0;
        if (at > 0) el.addEventListener('loadedmetadata', () => { try { el.currentTime = Math.min(at, el.duration || at); } catch(_){} }, { once: true });
        play(el);
        startTimer();
        break;
      }
      case 'pause': if (a){ a.__play = false; a.pause(); } if (joins[key]){ joins[key].old.__play = false; joins[key].old.pause(); } break;
      case 'resume': if (a){ play(a); startTimer(); } if (joins[key]) play(joins[key].old); break;
      case 'stop': if (a){ kill(a); delete players[key]; } endJoin(key); delete cont[key]; break;
      case 'vol': vols[key] = clamp01(b.vol); if (a && !joins[key]) a.volume = vols[key]; break;
      case 'loop': setLoop(key, b); break;
      case 'seek': if (a && typeof b.t === 'number'){ endJoin(key); try { a.currentTime = Math.max(0, Math.min(b.t, (a.duration || b.t) - 0.05)); } catch(_){} } break;
      case 'stopAll':
        for (const k of Object.keys(players)){ kill(players[k]); delete players[k]; }
        for (const k of Object.keys(joins)) endJoin(k);
        for (const k of Object.keys(cont)) delete cont[k];
        break;
    }
    pushState();
  }
  // Niveau sonore (normalisation), même mesure que la version macOS : moyenne quadratique par blocs de 400 ms,
  // sans les silences (−70 dB) ni les passages très calmes (−10 dB sous la moyenne)
  let actx = null;
  async function loudness(file){
    const buf = await (await fetch(src(file))).arrayBuffer();
    actx = actx || new (window.AudioContext || window.webkitAudioContext)();
    const ab = await new Promise((ok, ko) => actx.decodeAudioData(buf, ok, ko));
    const n = Math.max(1, Math.round(ab.sampleRate * 0.4)), chs = [];
    for (let c = 0; c < ab.numberOfChannels; c++) chs.push(ab.getChannelData(c));
    const blocks = [];
    for (let i = 0; i < ab.length; i += n){
      const len = Math.min(n, ab.length - i); let sum = 0;
      for (const x of chs) for (let k = i; k < i + len; k++) sum += x[k] * x[k];
      blocks.push(sum / (len * chs.length));
    }
    const loud = blocks.filter(v => v > 1e-7);
    if (!loud.length) return null;
    const mean = loud.reduce((a, b) => a + b, 0) / loud.length;
    const kept = loud.filter(v => v > mean * 0.1);
    const m = kept.length ? kept.reduce((a, b) => a + b, 0) / kept.length : mean;
    return Math.round(10 * Math.log10(m) * 10) / 10;
  }
  async function analyzeAudio(files){
    for (const f of files || []){
      try { const db = await loudness(f); if (db != null && window.onAudioLoud) window.onAudioLoud(f, db); } catch(_){}
    }
  }
  // morceaux importés : Rust ne lit pas les durées, on les mesure ici avant de les passer à la page
  window.__krakenAddAudio = async (target, refs) => {
    const dur = file => new Promise(res => {
      const el = new Audio(); let done = false;
      const fin = v => { if (!done){ done = true; res(v); el.removeAttribute('src'); } };
      el.preload = 'metadata';
      el.addEventListener('loadedmetadata', () => fin(isFinite(el.duration) ? el.duration : 0));
      el.addEventListener('error', () => fin(0));
      setTimeout(() => fin(0), 4000);
      el.src = src(file);
    });
    for (const r of refs) r.dur = await dur(r.file);
    if (window.addAudioRefs) window.addAudioRefs(target, refs);
  };

  /* ---------- orientation d'une carte (rotation 90°, miroirs) ---------- */
  // Comme la version macOS : nouvelle image = image d'origine transformée par m = [m00, m01, m10, m11]
  // (coordonnées image centrées, y vers le bas), toujours refaite depuis l'original -> onImageOriented(clé, nom, l, h).
  // Le nom dépend de l'original et de la transformation : deux cartes identiques partagent le même fichier.
  async function orientImage(b){
    const key = b.key || '', m = (b.m || []).map(Number), fail = () => window.onImageOriented && window.onImageOriented(key, null);
    try {
      if (m.length !== 4 || !b.src) return fail();
      const blob = await (await fetch(src(b.src))).blob();
      const img = await createImageBitmap(blob);
      const w0 = img.width, h0 = img.height, swap = m[0] === 0, cw = swap ? h0 : w0, ch = swap ? w0 : h0;
      const cv = document.createElement('canvas'); cv.width = cw; cv.height = ch;
      const g = cv.getContext('2d'); g.imageSmoothingQuality = 'high';
      g.setTransform(m[0], m[2], m[1], m[3], cw / 2, ch / 2);
      g.drawImage(img, -w0 / 2, -h0 / 2);
      const jpg = /\.jpe?g$/i.test(b.src), type = jpg ? 'image/jpeg' : 'image/png';
      const out = await new Promise(res => cv.toBlob(res, type, 0.92));
      if (!out) return fail();
      const data = await new Promise(res => { const r = new FileReader(); r.onload = () => res(String(r.result).split(',')[1] || ''); r.readAsDataURL(out); });
      const base = b.src.split('/').pop().replace(/\.[^.]*$/, '').replace(/_orient(_[a-z0-9]+)?$/, '');
      const code = m.map(v => v < 0 ? 'm' : v > 0 ? 'p' : 'z').join('');
      const name = base + '_orient_' + code + (jpg ? '.jpg' : '.png');
      await invoke('kraken', { msg: { cmd: 'putAsset', name, data, base64: true } });
      if (window.onImageOriented) window.onImageOriented(key, name, cw, ch);
    } catch(e){ console.error('orientImage', e); fail(); }
  }

  /* ---------- molette de souris = zoom du tableau ---------- */
  // Comme la version macOS : quand la page signale que le pointeur est sur le tableau (cmd « wheelZone »), un cran de
  // molette classique zoome (wheelZoom) au lieu de faire défiler. Pavé tactile (défilement fin, souvent en x et y) : inchangé.
  // Maj, Ctrl, Alt, ⌘ + molette : laissés à la page.
  let wheelZone = false;
  window.addEventListener('wheel', e => {
    if (!wheelZone || e.ctrlKey || e.shiftKey || e.altKey || e.metaKey || e.deltaX !== 0 || !e.deltaY) return;
    const line = e.deltaMode === 1, px = e.deltaMode === 0;
    if (!line && !(px && Math.abs(e.deltaY) >= 40)) return;          // petits pas : pavé tactile
    if (!window.wheelZoom) return;
    e.preventDefault(); e.stopImmediatePropagation();
    const notches = line ? e.deltaY / 3 : e.deltaY / 53;               // WebKitGTK : ~53 px par cran
    window.wheelZoom(-Math.max(-6, Math.min(6, notches)), e.clientX, e.clientY);
  }, { capture: true, passive: false });

  /* ---------- pont ---------- */
  window.webkit = window.webkit || {};
  window.webkit.messageHandlers = window.webkit.messageHandlers || {};
  window.webkit.messageHandlers.kraken = {
    postMessage(m){
      if (!m || typeof m !== 'object') return;
      if (m.cmd === 'audio'){ audio(m); return; }
      if (m.cmd === 'analyzeAudio'){ analyzeAudio(m.files); return; }
      if (m.cmd === 'orientImage'){ orientImage(m); return; }
      if (m.cmd === 'wheelZone'){ wheelZone = !!m.on; return; }
      send(m);
    }
  };

  // liens des blocs Markdown (target=_blank) : navigateur par défaut
  document.addEventListener('click', e => {
    const a = e.target.closest && e.target.closest('a[href]');
    if (!a) return;
    const href = a.getAttribute('href') || '';
    if (/^(https?:|mailto:)/i.test(href) && (a.target === '_blank' || !a.closest('#app'))){ e.preventDefault(); send({ cmd: 'openUrl', url: a.href }); }
  }, true);

  /* ---------- raccourcis affichés : ⌘ ⇧ ⌥ -> Ctrl, Maj, Alt ---------- */
  const KEYS = /[⌘⇧⌥]/;
  const fix = s => s.replace(/⇧⌘/g, 'Ctrl+Maj+').replace(/⌥⌘/g, 'Ctrl+Alt+').replace(/⌘⇧/g, 'Ctrl+Maj+').replace(/⌘/g, 'Ctrl+').replace(/⇧/g, 'Maj+').replace(/⌥/g, 'Alt+');
  const ATTRS = ['title', 'data-tip', 'aria-label', 'placeholder'];
  function fixNode(n){
    if (n.nodeType === 3){ if (KEYS.test(n.nodeValue) && !(n.parentNode && /^(TEXTAREA|SCRIPT|STYLE)$/.test(n.parentNode.nodeName))) n.nodeValue = fix(n.nodeValue); return; }
    if (n.nodeType !== 1) return;
    for (const a of ATTRS){ const v = n.getAttribute(a); if (v && KEYS.test(v)) n.setAttribute(a, fix(v)); }
    if (/^(TEXTAREA|SCRIPT|STYLE|INPUT)$/.test(n.nodeName)) return;
    for (const c of n.childNodes) fixNode(c);
  }
  const start = () => {
    fixNode(document.body);
    new MutationObserver(ms => ms.forEach(m => {
      if (m.type === 'attributes') fixNode(m.target);
      else if (m.type === 'characterData') fixNode(m.target);
      else m.addedNodes.forEach(fixNode);
    })).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
  };
  if (document.body) start(); else document.addEventListener('DOMContentLoaded', start);
})();
