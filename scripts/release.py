#!/usr/bin/env python3
"""Prépare une version à publier sur GitHub.

    python3 scripts/release.py <dossier de paquets> [<autre dossier> ...]

- copie les paquets (.AppImage, .deb, .rpm, .dmg, .zip) dans release/ (exclu de git :
  ces fichiers vont dans une « Release » GitHub, pas dans le dépôt) ;
- écrit SHA256SUMS.txt (empreintes des paquets) à la racine et dans release/ ;
- calcule l'empreinte de l'exécutable contenu dans chaque .deb (/usr/bin/<nom>) ;
- réécrit dans README.md les tableaux placés entre les marqueurs
  <!-- EMPREINTES:DEBUT --> et <!-- EMPREINTES:FIN -->.

Compatible Python 3.9, sans dépendance (utilise `ar`, présent sur macOS et Linux).
"""
import hashlib
import io
import os
import shutil
import subprocess
import sys
import tarfile

EXTS = ('.AppImage', '.deb', '.rpm', '.dmg', '.zip')
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEBUT, FIN = '<!-- EMPREINTES:DEBUT -->', '<!-- EMPREINTES:FIN -->'


def sha256(data_or_path):
    h = hashlib.sha256()
    if isinstance(data_or_path, bytes):
        h.update(data_or_path)
    else:
        with open(data_or_path, 'rb') as f:
            for bloc in iter(lambda: f.read(1 << 20), b''):
                h.update(bloc)
    return h.hexdigest()


def executables_du_deb(chemin):
    """[(chemin dans le paquet, sha256)] des fichiers de usr/bin/ d'un .deb."""
    membres = subprocess.run(['ar', 't', chemin], capture_output=True, text=True, check=True).stdout.split()
    data = next(m for m in membres if m.startswith('data.tar'))
    brut = subprocess.run(['ar', 'p', chemin, data], capture_output=True, check=True).stdout
    res = []
    with tarfile.open(fileobj=io.BytesIO(brut)) as tar:
        for m in tar.getmembers():
            nom = m.name.lstrip('./')
            if m.isfile() and nom.startswith('usr/bin/'):
                res.append(('/' + nom, sha256(tar.extractfile(m).read())))
    return res


def arch(nom):
    if any(a in nom for a in ('aarch64', 'arm64')):
        return 'ARM64'
    if any(a in nom for a in ('x86_64', 'amd64')):
        return 'x86_64'
    return ''


def main(dossiers):
    sortie = os.path.join(ROOT, 'release')
    os.makedirs(sortie, exist_ok=True)
    for f in os.listdir(sortie):
        os.remove(os.path.join(sortie, f))
    paquets = []
    for d in dossiers:
        for f in sorted(os.listdir(d)):
            if f.endswith(EXTS) and not f.startswith('.'):
                shutil.copy2(os.path.join(d, f), os.path.join(sortie, f))
                paquets.append(f)
    if not paquets:
        sys.exit('aucun paquet trouvé dans : ' + ', '.join(dossiers))
    paquets.sort(key=lambda f: (arch(f) != 'x86_64', f.rsplit('.', 1)[-1], f))

    sommes = [(f, sha256(os.path.join(sortie, f))) for f in paquets]
    texte = ''.join('%s  %s\n' % (h, f) for f, h in sommes)
    for cible in (os.path.join(ROOT, 'SHA256SUMS.txt'), os.path.join(sortie, 'SHA256SUMS.txt')):
        with open(cible, 'w') as out:
            out.write(texte)

    lignes = [DEBUT, '', '| Fichier | Architecture | SHA-256 |', '|---|---|---|']
    lignes += ['| `%s` | %s | `%s` |' % (f, arch(f), h) for f, h in sommes]
    exes = [(arch(f), p, h) for f in paquets if f.endswith('.deb') for p, h in executables_du_deb(os.path.join(sortie, f))]
    if exes:
        lignes += ['', 'Exécutable installé par le paquet .deb (pour vérifier une installation existante) :', '',
                   '| Architecture | Exécutable | SHA-256 |', '|---|---|---|']
        lignes += ['| %s | `%s` | `%s` |' % e for e in exes]
    lignes += ['', FIN]

    readme = os.path.join(ROOT, 'README.md')
    s = open(readme, encoding='utf-8').read()
    a, b = s.index(DEBUT), s.index(FIN) + len(FIN)
    with open(readme, 'w', encoding='utf-8') as out:
        out.write(s[:a] + '\n'.join(lignes) + s[b:])
    print(texte, end='')
    for e in exes:
        print('exécutable %s %s %s' % e)


if __name__ == '__main__':
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(sys.argv[1:])
