#!/bin/bash
# Lance l'auto-test dans l'image de compilation (xvfb) avec le binaire compilé : ./test/run-selftest.sh arm64
set -euo pipefail
cd "$(dirname "$0")/.."
arch=${1:-arm64}
docker run --rm --platform "linux/$arch" -v "$PWD:/k" -w /k "kraken-linux-build:$arch" bash -c '
  set -e
  export HOME=/tmp/home KTMP=/tmp/kt; mkdir -p $HOME $KTMP/audio
  mkdir -p $HOME/.local/share/Kraken-selftest/session-assets/audio
  ffmpeg -loglevel error -f lavfi -i "sine=frequency=440:duration=4" -ar 44100 $HOME/.local/share/Kraken-selftest/session-assets/audio/test.wav
  mkdir -p $KTMP/lib/Musique && cp $HOME/.local/share/Kraken-selftest/session-assets/audio/test.wav $KTMP/lib/Musique/a.wav
  printf "Musique/a.wav\n" > $KTMP/lib/liste.m3u
  ffmpeg -loglevel error -f lavfi -i "color=red:s=40x20" -frames:v 1 $HOME/.local/share/Kraken-selftest/session-assets/carte.png
  printf "window.KTMP=%s;\n" "\"$KTMP\"" > /tmp/st.js; cat test/selftest.js >> /tmp/st.js
  export KRAKEN_SELFTEST=/tmp/st.js KRAKEN_SUPPORT=Kraken-selftest WEBKIT_DISABLE_COMPOSITING_MODE=1
  (timeout 90 dbus-run-session -- xvfb-run -a -s "-screen 0 1440x900x24" dist/'$arch'/kraken-bin > /tmp/app.log 2>&1 || true) &
  sleep 6; U=http://127.0.0.1:18765; T=tok0123456789abcdefghij
  for i in 1 2 3 4 5 6 7 8; do curl -s -o /dev/null $U/ && break; sleep 1; done
  echo "player.html: $(curl -s -o /dev/null -w "%{http_code} %{size_download}" $U/)"
  echo "join: $(curl -s -X POST -d "{\"t\":\"$T\",\"name\":\"Zoé Test\",\"char\":\"Mage\"}" $U/join)"
  echo "newNote: $(curl -s -X POST -d "{\"t\":\"$T\",\"op\":\"newNote\",\"dir\":\"\",\"newName\":\"Journal\"}" $U/notes/op)"
  echo "write: $(curl -s -X POST -d "{\"t\":\"$T\",\"dir\":\"\",\"name\":\"Journal\",\"text\":\"# Jour 1\"}" $U/notes/write)"
  echo "list: $(curl -s -X POST -d "{\"t\":\"$T\"}" $U/notes)"
  echo "i18n ES: $(curl -s "$U/i18n?l=ES_es" | head -c 80)"
  echo "events: $(timeout 2 curl -s -N "$U/events?t=$T" | grep -c "^event:")"
  wait
  grep -v "^$" /tmp/app.log | grep -E "SELFTEST|panic|rror" || true
  echo "--- fichiers"; find $KTMP -maxdepth 4 | sort
'
