// Kraken — traduction de l'interface (page du MJ et page des joueurs).
// Les textes viennent des fichiers « i18n/interface_PAYS_langue.json » : { "texte français": "traduction", … }.
// La clé est le texte français tel qu'il est écrit dans l'app ; « {nom} » marque une valeur remplie par l'app.
// - tx('Texte {nom}', { nom }) : textes composés dans le code (toasts, compteurs, titres avec un nom…) ;
// - le reste (boutons, info-bulles, aides, menus de la page) est traduit directement dans la page :
//   nœuds texte et attributs title / placeholder / aria-label / alt dont le texte entier est une clé.
//   Le contenu des utilisateurs (blocs du tableau, messages, noms…) est exclu : translate="no".
(function(){
  'use strict';
  // langues disponibles : fournies par l'app (fichiers trouvés), sinon les quatre d'origine
  const LANGS = Array.isArray(window.__krakenLangs) && window.__krakenLangs.length ? window.__krakenLangs.slice() : [
    ['GB_en', 'English (UK)', 'en-GB'],
    ['US_en', 'English (US)', 'en-US'],
    ['ES_es', 'Español (España)', 'es-ES'],
    ['FR_fr', 'Français (France)', 'fr-FR'],
  ];
  const ATTRS = ['title', 'placeholder', 'aria-label', 'alt', 'data-tip'];
  let lang = 'FR_fr', dict = {}, on = false;

  function tx(s, vars){
    let r = s == null ? '' : String(s);
    if (on && Object.prototype.hasOwnProperty.call(dict, r)) r = dict[r];
    if (vars) r = r.replace(/\{(\w+)\}/g, (m, k) => Object.prototype.hasOwnProperty.call(vars, k) ? vars[k] : m);
    return r;
  }
  const look = s => Object.prototype.hasOwnProperty.call(dict, s) ? dict[s] : null;
  // texte d'un nœud : espaces de début et de fin gardés, le reste doit être une clé
  function trString(v){
    const m = /^(\s*)([\s\S]*?)(\s*)$/.exec(v);
    if (!m[2]) return null;
    const r = look(m[2].replace(/\s+/g, ' '));
    return r == null ? null : m[1] + r + m[3];
  }
  const skipText = n => { const p = n.parentElement; return !p || !!p.closest('[translate="no"],script,style,textarea,[contenteditable="true"]'); };
  function trText(n){
    const v = n.nodeValue;
    if (n.__out === v) return;              // déjà traduit par nous
    n.__src = v;
    if (!on || skipText(n)) { n.__out = undefined; return; }
    const r = trString(v);
    if (r != null && r !== v){ n.__out = r; n.nodeValue = r; } else n.__out = undefined;
  }
  function trAttr(el, a){
    const v = el.getAttribute(a); if (v == null) return;
    const out = el.__out || (el.__out = {}), src = el.__src || (el.__src = {});
    if (out[a] === v) return;
    src[a] = v;
    if (!on){ out[a] = undefined; return; }
    const r = trString(v);
    if (r != null && r !== v){ out[a] = r; el.setAttribute(a, r); } else out[a] = undefined;
  }
  function walk(root){
    if (!root) return;
    if (root.nodeType === 3){ trText(root); return; }
    if (root.nodeType !== 1 && root.nodeType !== 9 && root.nodeType !== 11) return;
    const tw = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n = tw.nextNode(); n; n = tw.nextNode()) trText(n);
    if (root.nodeType === 1) ATTRS.forEach(a => { if (root.hasAttribute(a)) trAttr(root, a); });
    if (root.querySelectorAll) root.querySelectorAll('[title],[placeholder],[aria-label],[alt],[data-tip]').forEach(el => ATTRS.forEach(a => { if (el.hasAttribute(a)) trAttr(el, a); }));
  }
  // retraduit toute la page depuis les textes d'origine (changement de langue)
  function retranslate(){
    const tw = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_TEXT);
    for (let n = tw.nextNode(); n; n = tw.nextNode()){
      if (n.__out !== undefined && n.__out === n.nodeValue && n.__src != null){ n.__out = undefined; n.nodeValue = n.__src; }
      trText(n);
    }
    document.querySelectorAll('[title],[placeholder],[aria-label],[alt],[data-tip]').forEach(el => ATTRS.forEach(a => {
      if (!el.hasAttribute(a)) return;
      if (el.__out && el.__out[a] !== undefined && el.__out[a] === el.getAttribute(a) && el.__src && el.__src[a] != null){ el.__out[a] = undefined; el.setAttribute(a, el.__src[a]); }
      trAttr(el, a);
    }));
    if (document.__titleSrc != null) document.title = tx(document.__titleSrc);
  }
  const obs = new MutationObserver(ms => {
    for (const m of ms){
      if (m.type === 'childList') m.addedNodes.forEach(walk);
      else if (m.type === 'characterData') trText(m.target);
      else if (m.type === 'attributes') trAttr(m.target, m.attributeName);
    }
  });
  function start(){
    walk(document.documentElement);
    obs.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
  }
  function setLang(code, d, loc){
    if (loc && !LANGS.some(l => l[0] === code)) LANGS.push([code, code, loc]);   // page joueurs : langue choisie par le MJ
    lang = LANGS.some(l => l[0] === code) ? code : 'FR_fr';
    dict = d && typeof d === 'object' ? (d.strings || d) : {};
    on = Object.keys(dict).length > 0;
    document.documentElement.lang = locale().slice(0, 2);
    retranslate();
  }
  const locale = () => (LANGS.find(l => l[0] === lang) || ['', '', 'fr-FR'])[2];
  window.I18N = { tx, setLang, start, locale, LANGS, get lang(){ return lang; } };
  window.tx = tx;
  // page du MJ dans l'app : langue des réglages dès le chargement (les textes créés avant le démarrage sont traduits)
  // première utilisation : anglais (Royaume-Uni) ; réglages d'avant la traduction : français
  try {
    const all = window.__krakenI18n;
    if (all){
      const p = window.__krakenPrefs ? JSON.parse(window.__krakenPrefs) : null;
      const code = (p && p.lang) || (p ? 'FR_fr' : 'GB_en');
      lang = code; dict = all[code] || {}; on = Object.keys(dict).length > 0;
    }
  } catch(e){}
})();
