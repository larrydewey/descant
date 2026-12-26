"""Fetches FluidR3 GM from Debian and makes assets/sounds.sf2, the instruments Descant plays.

    python3 tools/get_sounds.py

A download of 120 MB, needed once. Give a path to use a package you already have.
"""
import hashlib
import io
import pathlib
import sys
import tarfile
import tempfile
import urllib.request

import sounds

NAME = "fluid-soundfont-gm_3.1-5.2_all.deb"
FROM = [
    f"https://deb.debian.org/debian/pool/main/f/fluid-soundfont/{NAME}",
    f"https://snapshot.debian.org/archive/debian/20260601T000000Z/pool/main/f/fluid-soundfont/{NAME}",
]
PACKAGE = "0042d8d58b2b44851fe77bcfaee98bf2e714e234328696d631718bb442d681fb"
RESULT = "f7c6c129cb58d9bd216ce232629ef3e6c09b3e87c27daeb371b3b67a62bb4050"
OUT = pathlib.Path(__file__).resolve().parent.parent / "assets" / "sounds.sf2"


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


if OUT.exists() and digest(OUT.read_bytes()) == RESULT:
    sys.exit(0)
deb = package()
if digest(deb) != PACKAGE:
    sys.exit("This is not the expected package.")
with tarfile.open(fileobj=io.BytesIO(member(deb, "data.tar"))) as t:
    big = t.extractfile("./usr/share/sounds/sf2/FluidR3_GM.sf2").read()
with tempfile.TemporaryDirectory() as d:
    src = pathlib.Path(d) / "all.sf2"
    src.write_bytes(big)
    sounds.main(str(src), str(OUT))
if digest(OUT.read_bytes()) != RESULT:
    OUT.unlink()
    sys.exit("The result is not what it should be.")
