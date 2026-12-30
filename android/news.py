"""Writes android.json, which the app reads to see whether there is a newer version:
    python3 news.py 0.4.0 Interust.apk > android.json"""
import hashlib, json, os, sys

version, apk = sys.argv[1:]
text = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "WHATSNEW.txt"), encoding="utf-8").read().replace("\r", "").split("\n")
if text[0].strip() != version:
    sys.exit(f"android/WHATSNEW.txt must begin with {version} and say what is new.")
notes = []
for line in text[1:]:
    if not line.strip():
        break
    notes.append(line)
raw = open(apk, "rb").read()
print(json.dumps({"version": version, "notes": "\n".join(notes), "size": len(raw), "sha256": hashlib.sha256(raw).hexdigest()}))
