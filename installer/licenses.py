"""Writes THIRD-PARTY.txt: every library inside interust.exe, with its licence. Run in the project folder:
python installer/licenses.py x86_64-pc-windows-msvc > installer/files/THIRD-PARTY.txt"""
import json, os, subprocess, sys

GIVE = "THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF\nMERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR\nANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH\nTHE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."
MIT = """MIT License

Copyright (c) WHO

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

""" + GIVE
BSD = """Copyright (c) WHO. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:
1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this
   software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE
USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""
# not Rust libraries, so cargo does not know them
MORE = [("QuickJS-ng (MIT) https://github.com/quickjs-ng/quickjs", MIT.replace("WHO", "2017-2026 Fabrice Bellard, 2017-2025 Charlie Gordon, 2023-2026 Ben Noordhuis, 2023-2026 Saul Ibarra Corretge")),
        ("Microsoft Edge WebView2 loader (BSD-3-Clause) https://www.nuget.org/packages/Microsoft.Web.WebView2", BSD.replace("WHO", "Microsoft Corporation")),
        ("HaGeZi's Pop-Up Ads list (GPL-3.0) https://github.com/hagezi/dns-blocklists", "GNU General Public License version 3, the same text as in LICENSE.txt. The list is in assets/popup-domains.txt of the source code, without its comments.")]

if "android" in sys.argv[1]:  # run in the folder android
    MORE = [("HaGeZi's Pop-Up Ads list and Multi LIGHT list (GPL-3.0) https://github.com/hagezi/dns-blocklists", "GNU General Public License version 3, the same text as in the file LICENSE. The lists are in assets/popup-domains.txt and assets/ad-domains.txt of the source code, without their comments.")]
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", sys.argv[1]]))
pk = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
seen, todo = set(), [meta["resolve"]["root"]]
while todo:  # what is only needed to build is not inside the program
    i = todo.pop()
    if i not in seen:
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
texts = {}
for i in sorted(seen, key=lambda i: pk[i]["name"]):
    p, d = pk[i], os.path.dirname(pk[i]["manifest_path"])
    if p["name"] in ("interust", "interust-android"):
        continue
    name = f'{p["name"]} {p["version"]} ({p["license"] or "see below"}) {p["repository"] or ""}'.strip()
    found = sorted(f for f in os.listdir(d) if f.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")) and os.path.isfile(os.path.join(d, f)))
    if not found:
        # these name their licence but do not carry its text; MIT is the choice where there are two
        who = ", ".join(a.split(" <")[0] for a in p["authors"]) or f'the {p["name"]} authors'
        t = (BSD if "BSD" in p["license"] else MIT).replace("WHO", who)
        texts.setdefault(t, [t, []])[1].append(name)
    for f in found:
        t = open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip()
        texts.setdefault(" ".join(t.split()), [t, []])[1].append(name)
for n, t in MORE:
    texts.setdefault(t, [t, []])[1].append(n)
out = ["Interust contains the work of others. Thank you to all of them.", "Interust itself is under GPL-3.0-or-later, see LICENSE.txt."]
for t, names in texts.values():
    out += ["", "=" * 100, *sorted(set(names)), "-" * 100, t]
sys.stdout.reconfigure(encoding="utf-8", newline="\r\n")
print("\n".join(out))
