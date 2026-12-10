<div align="center">

<img src="assets/logo.png" alt="Logo Kraken" width="160" />

# Kraken

<img src="assets/capture.png" alt="Capture d’écran de Kraken : un scénario Shadowdark préparé sur le tableau" width="100%" />

<p><b>La table du maître de jeu, sans bords.</b><br />
Préparez la partie sur un tableau infini, puis dévoilez-la à vos joueurs sur le réseau local.</p>

<p>
<a href="../../releases/latest"><b>Télécharger pour Linux et macOS</b></a> ·
<a href="#points-forts">Points forts</a> ·
<a href="#installation">Installation</a> ·
<a href="#empreintes-sha-256">Empreintes SHA-256</a> ·
<a href="#compiler-depuis-les-sources">Compiler</a>
</p>

<p>
<img alt="Linux x86_64 et ARM64" src="https://img.shields.io/badge/Linux-x86__64%20%7C%20ARM64-2b6cb0" />
<img alt="macOS 12+ universel" src="https://img.shields.io/badge/macOS-12%2B%20universel-2b6cb0" />
<img alt="AppImage, deb, rpm" src="https://img.shields.io/badge/paquets-AppImage%20%C2%B7%20deb%20%C2%B7%20rpm-4a5568" />
<img alt="Licence GPL v3" src="https://img.shields.io/badge/licence-GPL%20v3-2f855a" />
<img alt="Langues" src="https://img.shields.io/badge/interface-FR%20%C2%B7%20EN%20%C2%B7%20ES-805ad5" />
</p>

</div>

---

Kraken rassemble sur **un seul tableau sans bords** tout ce dont un maître de jeu a besoin :
notes, images, cartes, PNJ, chronologies, documents PDF, vidéos et ambiance sonore.
Pendant la partie, les joueurs rejoignent la table **depuis le navigateur de leur téléphone ou de
leur ordinateur** — sans rien installer, sans compte, sans serveur sur Internet —
et ne voient que ce que vous décidez de leur dévoiler.

## Points forts

<table>
<tr>
<td width="50%" valign="top">

<h3>🗺️ Un tableau infini</h3>
Blocs Markdown, images, formes, PDF, vidéos, tableurs et frises chronologiques posés librement
et <b>reliés par des connecteurs courbes</b> (8 nœuds par bloc). Plusieurs <b>onglets</b> par tableau,
annulation par onglet, grille magnétique ; même un tableau de plusieurs centaines de blocs reste fluide :
seuls les blocs visibles sont dessinés.

</td>
<td width="50%" valign="top">

<h3>📱 Les joueurs rejoignent depuis leur téléphone</h3>
Kraken intègre un serveur pour le <b>réseau local</b> : les joueurs ouvrent une adresse dans
leur navigateur, c'est tout. Chacun reçoit un <b>code de 4 caractères</b> pour retrouver son
personnage et son pion à la séance suivante. Rien ne passe par Internet.

</td>
</tr>
<tr>
<td valign="top">

<h3>🌫️ Cartes avec grille et brouillard de guerre</h3>
Grille réglable au pixel pour coller à la carte dessinée, <b>pions des joueurs</b> déplacés
case par case, <b>PNJ</b> rangés en dossiers et posés en autant d'exemplaires que nécessaire.
Brouillard en rectangles, ellipses ou lignes brisées : une zone n'apparaît aux joueurs
qu'une fois déverrouillée <i>et</i> atteinte par un pion. <b>Rotation à 90° et miroirs</b> de la carte,
grille, pions et brouillard compris.

</td>
<td valign="top">

<h3>🎭 Vous décidez de ce qui est dévoilé</h3>
Préparez tout à l'avance, puis dévoilez un bloc, une carte ou une vidéo au bon moment.
Une vidéo dévoilée est <b>synchronisée</b> : les joueurs suivent votre lecture, vos pauses
et votre position.

</td>
</tr>
<tr>
<td valign="top">

<h3>🎵 Ambiance sonore et captures</h3>
Playlists de <b>musique</b> et listes de <b>bruitages</b> à déclencher pendant la partie,
directement depuis la barre latérale, avec volume normalisé. Une <b>bibliothèque audio partagée</b>
sert à tous les tableaux sans dupliquer les fichiers (playlists <code>.m3u</code> reconnues). <b>Capturez une zone de l'écran</b>
(<kbd>Ctrl</kbd> <kbd>⇧</kbd> <kbd>X</kbd>) pour l'ajouter aussitôt au tableau.

</td>
<td valign="top">

<h3>📜 PDF, frises et tableurs</h3>
Des cartes qui ouvrent un PDF <b>à la bonne page</b> (livre de règles, scénario) ;
des frises en placement libre, par date ou par année ; un tableur avec formules
(<code>=SOMME(B2:B8)</code>, <code>SI</code>, <code>MOYENNE</code>…) et collage depuis un tableur.

</td>
</tr>
<tr>
<td valign="top">

<h3>💾 Vos données restent chez vous</h3>
Chaque tableau est un <b>dossier ordinaire</b> : un fichier <code>.json</code> lisible et ses médias
(images, audio, pdf, video). Facile à sauvegarder, à synchroniser ou à versionner avec git.
Enregistrement automatique, copie de secours continue, et <b>export du scénario complet en .zip</b>
(médias et polices compris) pour le transmettre à un autre maître de jeu, sous Linux ou macOS.

</td>
<td valign="top">

<h3>🐧 Natif sous Linux</h3>
Application Tauri (Rust + WebKitGTK) : exécutable d'environ 10 Mo, paquets <b>AppImage,
.deb et .rpm</b> pour <b>x86_64 et ARM64</b>, interface en <b>français, anglais (GB/US) et
espagnol</b>, polices et couleurs personnalisables par tableau.

</td>
</tr>
</table>

## Installation

Téléchargez le paquet de votre système dans les <a href="../../releases/latest">versions publiées</a>,
vérifiez son empreinte (<a href="#empreintes-sha-256">ci-dessous</a>), puis :

| Système | Fichier | Installation |
|---|---|---|
| macOS 12+ (Apple Silicon et Intel) | `Kraken_1.3.1_macOS_universal.zip` | décompresser, glisser Kraken dans Applications |
| Debian, Ubuntu, Mint (x86_64) | `Kraken_1.3.1_amd64.deb` | `sudo apt install ./Kraken_1.3.1_amd64.deb` |
| Fedora, openSUSE (x86_64) | `Kraken-1.3.1-1.x86_64.rpm` | `sudo dnf install ./Kraken-1.3.1-1.x86_64.rpm` |
| Debian, Ubuntu (ARM64) | `Kraken_1.3.1_arm64.deb` | `sudo apt install ./Kraken_1.3.1_arm64.deb` |
| Fedora (ARM64) | `Kraken-1.3.1-1.aarch64.rpm` | `sudo dnf install ./Kraken-1.3.1-1.aarch64.rpm` |
| Toute distribution (ARM64) | `Kraken_1.3.1_aarch64.AppImage` | `chmod +x Kraken_1.3.1_aarch64.AppImage && ./Kraken_1.3.1_aarch64.AppImage` |

Paquets compilés sur Ubuntu 22.04 (glibc 2.35) : ils fonctionnent sur Ubuntu 22.04+, Debian 12,
Fedora 36+, Mint 21 et suivantes.

<details>
<summary><b>macOS : « Kraken ne peut pas être ouvert car le développeur ne peut pas être vérifié »</b></summary>

L'application n'est pas signée par un compte développeur Apple. Après avoir vérifié son empreinte
(ci-dessous), autorisez-la une fois :

```bash
xattr -dr com.apple.quarantine /Applications/Kraken.app
```

ou bien : clic droit sur l'application › <i>Ouvrir</i>.
</details>

**Outils utilisés par Kraken sous Linux** : `poppler-utils` (aperçus et pages des PDF), greffons GStreamer
`good` et `libav` (lecture vidéo), `ffmpeg` (conversion des vidéos dans un format lisible partout)
et `xdg-desktop-portal` (capture d'une zone de l'écran). Le .deb installe poppler et GStreamer ;
le .rpm installe poppler. Ajoutez le reste si besoin :

```bash
sudo apt install ffmpeg xdg-desktop-portal                                        # Debian, Ubuntu, Mint
sudo dnf install ffmpeg-free gstreamer1-plugins-good gstreamer1-plugin-libav      # Fedora
```

<details>
<summary><b>Les joueurs n'arrivent pas à se connecter</b></summary>

Les joueurs doivent être sur le même réseau local que l'ordinateur du maître de jeu.
Vérifiez que le pare-feu laisse passer le port <code>8080</code> (par exemple
<code>sudo firewall-cmd --add-port=8080/tcp</code> sous Fedora) et qu'un VPN actif
n'interdit pas les connexions locales (option « Autoriser le réseau local » du VPN).
</details>

## Empreintes SHA-256

Pour certifier que le fichier téléchargé est bien celui publié ici, comparez son empreinte :

<!-- EMPREINTES:DEBUT -->

| Fichier | Architecture | SHA-256 |
|---|---|---|
| `Kraken_1.3.1_amd64.deb` | x86_64 | `31ada391594f89f6517081d6cf4bd54167f02233416655af5c7544e6158a4f75` |
| `Kraken-1.3.1-1.x86_64.rpm` | x86_64 | `7f9e033878fde3340af163df04d17e48d06a9860f884d6df12f05bbfe2fda0d6` |
| `Kraken_1.3.1_aarch64.AppImage` | ARM64 | `6f61c9fc4789c84e923715dff41b6531df62e2eb2b74b4b30e0c47c6115c2645` |
| `Kraken_1.3.1_arm64.deb` | ARM64 | `c02fb2364b70745c9329ccde936b0dbc83bd6f96417b0ed05a5bcee485f2ff6f` |
| `Kraken-1.3.1-1.aarch64.rpm` | ARM64 | `59d3bc597ca748a93d9b6cfaa5eec37b5154535b6c8e0c61f7d7fda41225866c` |
| `Kraken_1.3.1_macOS_universal.zip` |  | `0af5fcfec93ad57a5ba6d25ff2e3ffec0142ba7a20415591e7fa0b988353ab06` |

Exécutable installé par le paquet .deb (pour vérifier une installation existante) :

| Architecture | Exécutable | SHA-256 |
|---|---|---|
| x86_64 | `/usr/bin/kraken` | `d240bdf1912d2e5dc71118650a9d497c8c21cc37239016ca9a6fcb498423d27a` |
| ARM64 | `/usr/bin/kraken` | `fb975fc16b45c1567c613d333bf11ad87457068fc08e42b6c62adcd63d608c4b` |

<!-- EMPREINTES:FIN -->

Vérification (le fichier <code>SHA256SUMS.txt</code> est joint à chaque version) :

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Raccourcis principaux

| Action | Geste |
|---|---|
| Relier deux blocs | survoler un bloc, tirer depuis un de ses nœuds vers l'autre bloc |
| Nouveau bloc Markdown | double-clic dans le vide |
| Éditer un texte ou une étiquette | double-clic |
| Déplacer la vue | <kbd>Espace</kbd> + glisser, ou clic droit |
| Zoomer | molette de la souris, ou <kbd>Ctrl</kbd> + molette (pavé tactile : pincer) |
| Ajouter une image | glisser-déposer ou coller |
| Enregistrer | <kbd>Ctrl</kbd> <kbd>S</kbd> |

---

## Compiler depuis les sources

La compilation se fait dans Docker (Ubuntu 22.04), depuis Linux ou macOS ;
les paquets arrivent dans <code>dist/&lt;arch&gt;/</code>.

```bash
./build.sh arm64      # ou amd64 ; sans argument : les deux
```

L'AppImage ne se construit pas sous émulation (<code>linuxdeploy</code>) : compilez-la sur une
machine de la même architecture. Directement sous Linux (Debian/Ubuntu) :

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev build-essential curl
npm install -g @tauri-apps/cli@2
tauri build
```

Les empreintes de ce README et <code>SHA256SUMS.txt</code> sont produites par
<code>python3 scripts/release.py dist/amd64 dist/arm64</code>, qui range aussi les paquets
dans <code>release/</code>, prêts à joindre à une version GitHub.

<details>
<summary><b>Architecture du code</b></summary>

| Élément | Rôle |
|---|---|
| `web/index.html` | interface complète du maître de jeu (tableau, cartes, PNJ, ambiance…) |
| `web/player.html` | table de jeu affichée aux joueurs dans leur navigateur |
| `web/i18n/` | traductions `interface_PAYS_langue.json` (FR, GB, US, ES) |
| `shim/linux-shim.js` | pont entre l'interface et l'application native |
| `src-tauri/src/main.rs` | Tauri 2 : fenêtre, menus, fichiers, réglages |
| `src-tauri/src/server.rs` | serveur local des joueurs (port 8080) |
| `src-tauri/src/media.rs` | PDF (poppler), vidéos (ffmpeg), capture d'écran (portail XDG) |
| `src-tauri/src/fonts.rs` | polices installées (fontconfig) copiées avec le tableau, même format que sous macOS |
| `test/` | auto-test sans écran (`xvfb`) : `KRAKEN_SELFTEST=test/selftest.js` |
| `prepare.sh` | recopie l'interface depuis la version macOS (`../Kraken/web`) quand elle est présente |

</details>

## Licence

Kraken est un logiciel libre : vous pouvez le redistribuer et le modifier selon les termes de la
**GNU General Public License version 3**, ou (à votre choix) toute version ultérieure
(voir <a href="LICENSE">LICENSE</a>). Il est distribué sans aucune garantie.

Copyright © 2026 nvillafruela.
Bibliothèques incluses : <a href="https://marked.js.org">marked</a> (MIT) et
<a href="https://github.com/cure53/DOMPurify">DOMPurify</a> (Apache 2.0 / MPL 2.0) ;
polices Instrument Sans, Source Serif 4 et JetBrains Mono (SIL Open Font License).
