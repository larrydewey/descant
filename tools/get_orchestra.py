"""Fetches the recordings listed in tools/orchestra.txt into target/orchestra.

    python3 tools/get_orchestra.py

About 1.4 GB, needed once; tools/get_sounds.py runs this. Each file is checked against its git blob name.
"""
import concurrent.futures
import hashlib
import pathlib
import sys
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "orchestra"
FROM = {
    "V": "https://raw.githubusercontent.com/sgossner/VSCO-2-CE/6dd651d55dde97fd4028699be9d4481f26917891/",
    "L": "https://raw.githubusercontent.com/sgossner/VCSL/7f9e4b50cf48d03092cbcb8091c77bc67cd81409/",
}


def blob(b):
    return hashlib.sha1(b"blob %d\0" % len(b) + b).hexdigest()


def fetch(want):
    lib, sha, path = want
    to = OUT / (sha + ".wav")
    if to.exists() and blob(to.read_bytes()) == sha:
        return True
    for _ in range(4):
        try:
            with urllib.request.urlopen(FROM[lib] + urllib.parse.quote(path), timeout=60) as r:
                b = r.read()
            if blob(b) == sha:
                part = to.with_suffix(".part")
                part.write_bytes(b)
                part.rename(to)
                return True
        except OSError as e:
            print(e, file=sys.stderr)
    print("Could not fetch", path, file=sys.stderr)
    return False


def main():
    rows = [r.split("\t") for r in (ROOT / "tools" / "orchestra.txt").read_text().splitlines() if not r.startswith("#")]
    OUT.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        done = list(pool.map(fetch, sorted({(r[4], r[5], r[9]) for r in rows if len(r) > 9})))
    print(sum(done), "of", len(done), "recordings")
    return all(done)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
