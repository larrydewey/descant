"""Makes assets/sounds.sf2, the instruments Descant plays.

    python3 tools/get_sounds.py

The orchestra comes from recordings by Versilian Studios (tools/orchestra.txt); pianos, organs, voices, guitars and
a few others from FluidR3 GM, taken from Debian. Downloads 1.5 GB, once. Give a path to use a FluidR3 package you
already have.
"""
import hashlib
import io
import pathlib
import subprocess
import sys
import tarfile
import urllib.request

import get_orchestra
import sounds

NAME = "fluid-soundfont-gm_3.1-5.2_all.deb"
FROM = [
    f"https://deb.debian.org/debian/pool/main/f/fluid-soundfont/{NAME}",
    f"https://snapshot.debian.org/archive/debian/20260601T000000Z/pool/main/f/fluid-soundfont/{NAME}",
]
PACKAGE = "0042d8d58b2b44851fe77bcfaee98bf2e714e234328696d631718bb442d681fb"
ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "sounds.sf2"
# Written beside the result: what it was made from, so that it is made again only when that changes.
FROM_WHAT = ROOT / "assets" / "sounds.from"


def digest(b):
    return hashlib.sha256(b).hexdigest()


def package():
    if len(sys.argv) > 1:
        return pathlib.Path(sys.argv[1]).read_bytes()
    for url in FROM:
        try:
            print("Fetching", url)
            with urllib.request.urlopen(url, timeout=60) as r:
                b = r.read()
            if digest(b) == PACKAGE:
                return b
            print("Not the expected file")
        except OSError as e:
            print(e)
    sys.exit("The sounds could not be fetched.")


def member(deb, start):
    """One file of an ar archive, which is what a Debian package is."""
    at = 8
    while at < len(deb):
        name, size = deb[at : at + 16].decode().strip(), int(deb[at + 48 : at + 58])
        if name.startswith(start):
            return deb[at + 60 : at + 60 + size]
        at += 60 + size + (size & 1)
    sys.exit("This is not the expected package.")


made_from = digest(b"".join((ROOT / "tools" / n).read_bytes() for n in ("sounds.py", "orchestra.txt", "orchestra.rs")))
if OUT.exists() and FROM_WHAT.exists() and FROM_WHAT.read_text() == made_from:
    sys.exit(0)
if not get_orchestra.main():
    sys.exit("The recordings could not be fetched.")
general = get_orchestra.OUT / "general.sf2"
deb = package()
if digest(deb) != PACKAGE:
    sys.exit("This is not the expected package.")
with tarfile.open(fileobj=io.BytesIO(member(deb, "data.tar"))) as t:
    whole = general.with_suffix(".all")
    whole.write_bytes(t.extractfile("./usr/share/sounds/sf2/FluidR3_GM.sf2").read())
sounds.main(str(whole), str(general))
whole.unlink()
part = OUT.with_suffix(".part")
subprocess.run(
    ["cargo", "run", "--release", "--locked", "-p", "descant-studio", "--no-default-features", "--example", "orchestra", "--"]
    + [str(get_orchestra.OUT), str(general), str(part)],
    cwd=ROOT,
    check=True,
)
part.replace(OUT)
FROM_WHAT.write_text(made_from)
