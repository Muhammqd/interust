#!/bin/bash
# The signature of an update, made with OpenSSL alone so that the secret key never meets a library
# from elsewhere. Used by .github/workflows/publish.yml. The key, 64 hex digits, is in INTERUST_KEY.
#   sign.sh pub                 the public key that belongs to it
#   sign.sh check JSON SIG      was this made with the same key?
#   sign.sh release SETUP VER   writes update.json, update.json.sig and notes.txt here
set -euo pipefail
stop() { echo "$1" >&2; exit 1; }
k=$(tr -cd '0-9a-f' <<<"${INTERUST_KEY:-}")
[ ${#k} = 64 ] || stop 'The secret INTERUST_KEY is missing or is not a key. Run publish.bat again.'
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
bytes() { printf "$(sed 's/../\\x&/g' <<<"$1")"; }
hex() { od -An -v -tx1 | tr -d ' \n'; }
(umask 077; bytes "302e020100300506032b657004220420$k" > "$d/key")
case "${1:-}" in
  pub) openssl pkey -inform DER -in "$d/key" -pubout -outform DER | tail -c 32 | hex; echo ;;
  check)
    bytes "$(tr -cd '0-9a-f' < "$3")" > "$d/sig"
    openssl pkeyutl -verify -inkey "$d/key" -keyform DER -rawin -in "$2" -sigfile "$d/sig" >/dev/null 2>&1 ||
      stop 'This is not the secret key of the earlier versions: people who have them would never get this update. Put the old key back (publish.bat explains how).' ;;
  release)
    [ "$(head -1 WHATSNEW.txt | tr -d '\r ')" = "$3" ] || stop "WHATSNEW.txt must begin with $3"
    tr -d '\r' < WHATSNEW.txt | sed '1d;/^[[:space:]]*$/,$d' > notes.txt
    jq -nc --arg v "$3" --rawfile n notes.txt --arg h "$(sha256sum "$2" | cut -c1-64)" --argjson s "$(stat -c %s "$2")" \
      '{version: $v, notes: ($n | rtrimstr("\n")), size: $s, sha256: $h}' > update.json
    openssl pkeyutl -sign -inkey "$d/key" -keyform DER -rawin -in update.json -out "$d/sig"
    hex < "$d/sig" > update.json.sig ;;
  *) stop 'See the top of sign.sh' ;;
esac
