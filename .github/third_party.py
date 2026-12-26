"""Collects the license texts of everything built into the program."""
import json
import pathlib
import subprocess
import sys

SKIA = """Copyright (c) 2011 Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
following conditions are met:

  * Redistributions of source code must retain the above copyright notice, this list of conditions and the following
    disclaimer.
  * Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the
    following disclaimer in the documentation and/or other materials provided with the distribution.
  * Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote
    products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
"""

meta = json.loads(
    subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"], encoding="utf-8"
    )
)
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if p["source"] is None:
        continue
    print("=" * 78)
    print(f"{p['name']} {p['version']}: {p['license'] or 'see below'}")
    print(p["repository"] or "")
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
            print(f"\n--- {f.name}\n{f.read_text('utf-8', 'replace').strip()}\n")

if "--app" in sys.argv:
    apache = next(
        f
        for p in meta["packages"]
        for f in pathlib.Path(p["manifest_path"]).parent.glob("LICENSE-APACHE*")
        if "END OF TERMS" in f.read_text("utf-8", "replace")
    )
    print("=" * 78)
    print("The app also contains, under the Apache License 2.0 that follows:\n")
    print("  Kotlin, kotlinx.coroutines and kotlinx.serialization (c) JetBrains s.r.o. and contributors")
    print("  Compose Multiplatform and Skiko (c) JetBrains s.r.o. and contributors")
    print("  Jetpack Compose, AndroidX and Material (c) The Android Open Source Project\n")
    print(apache.read_text("utf-8").strip())
    print("\n" + "=" * 78)
    print("Skia, under the BSD 3-Clause License:\n")
    print(SKIA)
    print("=" * 78)
    print("The instruments of the orchestra are recordings from VSCO 2 Community Edition and the Versilian Community")
    print("Sample Library, by Versilian Studios, which gave them to everyone (CC0 1.0).")
    print("FluidR3 GM sounds, under the MIT License: see FLUIDR3-LICENSE.txt.")
    print("The computer app carries the Eclipse Temurin Java runtime; its licenses are in runtime/legal.")
