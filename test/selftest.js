// Auto-test de la version Linux : lancé par KRAKEN_SELFTEST=<ce fichier> (voir run-selftest.sh)
(async () => {
  const log = t => NATIVE.postMessage({ cmd: 'selftestLog', text: String(t) });
  const wait = ms => new Promise(r => setTimeout(r, ms));
  try {
    await wait(1500);
    log('page:' + (typeof S) + ' items:' + (S.items ? S.items.length : '?') + ' lang:' + I18N.lang + ' langs:' + (window.__krakenLangs || []).length);
    log('i18n-fr-mac:' + I18N.tx('Polices installées sur le Mac'));
    prefs.server = { on: true, port: 18765 }; applyPrefs();
    await wait(1500);
    log('net:' + JSON.stringify(net && { running: net.running, port: net.port }));
    await wait(12000);   // appels HTTP des joueurs faits par curl (run-selftest.sh)
    log('roster:' + roster.map(p => p.name + '/' + p.code).join(','));
    // audio : continuité et niveau sonore (fichier de test posé par le script)
    NATIVE.postMessage({ cmd: 'audio', op: 'play', key: 'A', file: 'audio/test.wav', vol: 0.8, loop: true, cont: 1 });
    window.onAudioLoud = (f, db) => log('loud:' + f + ':' + db);
    NATIVE.postMessage({ cmd: 'analyzeAudio', files: ['audio/test.wav'] });
    await wait(5000);
    log('audio-ok');
    // bibliothèque audio partagée (1.2.0) : liste, ajout « lib: », dédoublonnage
    NATIVE.postMessage({ cmd: 'audioLib', path: KTMP + '/lib' });
    window.onAudioLib = d => log('lib:' + JSON.stringify(d.groups.map(g => [g.kind, g.rel, g.files])));
    NATIVE.postMessage({ cmd: 'listAudioLib' });
    window.addAudioRefs = (t, refs) => log('libadd:' + t + ':' + JSON.stringify(refs.map(r => [r.file, Math.round(r.dur)])));
    NATIVE.postMessage({ cmd: 'addLibFiles', target: 'pl:x', files: ['Musique/a.wav', 'absent.wav'] });
    window.onAudioLibDedup = (m, n) => log('dedup:' + JSON.stringify(m) + ' n=' + n);
    NATIVE.postMessage({ cmd: 'dedupAudioLib', files: ['audio/test.wav'] });
    // orientation d'une carte (rotation 90°)
    window.onImageOriented = (k, name, w, h) => log('orient:' + k + ':' + name + ':' + w + 'x' + h);
    NATIVE.postMessage({ cmd: 'orientImage', src: 'carte.png', m: [0, -1, 1, 0], key: 'k1' });
    await wait(3000);
    // enregistrement : rangement « Nom/Nom.json », médias nommés, notes du joueur
    filePath = KTMP + '/Plan.json'; updateDocState(); saveBoard(false, true);
    await wait(2000);
    log('saved:' + filePath);
  } catch (e) { log('FAIL ' + e + ' ' + (e.stack || '')); }
  await wait(1000);
  NATIVE.postMessage({ cmd: 'selftestQuit' });
})();
