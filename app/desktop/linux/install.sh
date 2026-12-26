#!/bin/sh
# Installs Descant for you alone, with no administrator rights: the program in ~/.local/opt/descant and an entry in
# the application menu. Run it again to update. To remove it: ./install.sh remove. Your songs are never touched.
set -eu
data=${XDG_DATA_HOME:-$HOME/.local/share}
to=$HOME/.local/opt/descant
menu=$data/applications/descant.desktop
kind=$data/mime/packages/descant.xml
refresh() {
    update-desktop-database "$data/applications" 2>/dev/null || true
    update-mime-database "$data/mime" 2>/dev/null || true
}
if [ "${1:-}" = remove ]; then
    rm -rf "$to"
    rm -f "$menu" "$kind"
    refresh
    echo "Descant is removed. Your songs are still where they were."
    exit
fi
from=$(cd "$(dirname "$0")" && pwd)
[ -x "$from/bin/Descant" ] || { echo "Run this from the folder it came in."; exit 1; }
if [ "$from" != "$to" ]; then
    rm -rf "$to.new"
    mkdir -p "$(dirname "$to")"
    cp -R "$from" "$to.new"
    rm -rf "$to"
    mv "$to.new" "$to"
fi
mkdir -p "$data/applications" "$data/mime/packages"
cat > "$menu" <<END
[Desktop Entry]
Type=Application
Name=Descant
Comment=Write music
Exec="$to/bin/Descant" %f
Icon=$to/lib/Descant.png
Categories=AudioVideo;Audio;Music;
MimeType=application/x-descant;application/vnd.recordare.musicxml+xml;application/vnd.recordare.musicxml;
StartupWMClass=descant-MainKt
END
cat > "$kind" <<END
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-descant"><comment>Descant song</comment><glob pattern="*.descant"/></mime-type>
</mime-info>
END
refresh
echo "Descant is in your application menu. It starts with: $to/bin/Descant"
