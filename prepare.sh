#!/bin/bash
# Prépare la version Linux à partir de la version macOS : copie l'interface (../Kraken/web) en adaptant
# les libellés « Mac » des traductions (-> « cet ordinateur ») et fabrique les icônes depuis Kraken.icns (outil sips du Mac).
set -euo pipefail
cd "$(dirname "$0")"
SRC=../Kraken
rm -rf web.new && cp -R "$SRC/web" web.new
# textes « Mac » -> « cet ordinateur » : seulement dans les traductions (le texte français de la page sert de clé)
python3 - web.new/i18n <<'PY'
import json, os, re, sys
d = sys.argv[1]
rules = {
  'FR': [(r'\bun autre Mac\b', 'un autre ordinateur'), (r'\b(ce|le) Mac\b', 'cet ordinateur'), (r'\bdu Mac\b', 'de cet ordinateur')],
  'GB': [(r'\banother Mac\b', 'another computer'), (r'\b(this|the) Mac\b', 'this computer'), (r'\bMac\b', 'computer')],
  'ES': [(r'\botro Mac\b', 'otro ordenador'), (r'\b(este|el) Mac\b', 'este ordenador'), (r'\bMac\b', 'ordenador')],
}
rules['US'] = rules['GB']
for f in sorted(os.listdir(d)):
    m = re.match(r'interface_([A-Z]{2})_[a-z]{2}\.json$', f)
    if not m or m.group(1) not in rules: continue
    p = os.path.join(d, f); o = json.load(open(p, encoding='utf-8'))
    st = o.setdefault('strings', {})
    for k in [k for k in list(st) if 'Mac' in k] + ([k for k in json.load(open(os.path.join(d, 'interface_FR_fr.json'), encoding='utf-8'))['strings'] if 'Mac' in k] if m.group(1) == 'FR' else []):
        v = st.get(k, k)
        for a, b in rules[m.group(1)]: v = re.sub(a, b, v)
        st[k] = v
    json.dump(o, open(p, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
PY
# mise à jour sur place (pas de rm + mv : Nextcloud rejouait la suppression de web/ après coup et le vidait)
mkdir -p web && rsync -a --delete --exclude .DS_Store web.new/ web/ && rm -rf web.new
if [ ! -f src-tauri/icons/icon.png ] || [ "$SRC/Kraken.app/Contents/Resources/Kraken.icns" -nt src-tauri/icons/icon.png ]; then
  ICNS="$SRC/Kraken.app/Contents/Resources/Kraken.icns"
  sips -s format png "$ICNS" --out src-tauri/icons/icon-src.png >/dev/null
  sips -z 512 512 src-tauri/icons/icon-src.png --out src-tauri/icons/icon.png >/dev/null
  sips -z 256 256 src-tauri/icons/icon-src.png --out "src-tauri/icons/128x128@2x.png" >/dev/null
  sips -z 128 128 src-tauri/icons/icon-src.png --out src-tauri/icons/128x128.png >/dev/null
  sips -z 32 32 src-tauri/icons/icon-src.png --out src-tauri/icons/32x32.png >/dev/null
  rm -f src-tauri/icons/icon-src.png
fi
echo "web/ et icônes prêts"
