#!/usr/bin/env bash
# Keep the crate version and AUR metadata in sync. `Cargo.toml` is the only
# place a release version is edited by hand; Cargo and this script derive the
# rest from it.
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "$*" >&2; exit 1; }
help() {
    cat <<'EOF'
Usage: scripts/version.sh COMMAND

  current              Print the Cargo package version.
  bump MAJOR.MINOR.PATCH
                       Update Cargo.toml and the matching Cargo.lock entry.
  sync-aur TAG         Download the tag archive, then update PKGBUILD and .SRCINFO.
EOF
}
usage() { echo "Usage: scripts/version.sh current|bump MAJOR.MINOR.PATCH|sync-aur TAG" >&2; exit 1; }
[[ ${1:-} == --help || ${1:-} == -h ]] && { help; exit 0; }

current_version() {
    cargo metadata --format-version 1 --locked --no-deps |
        jq -er '.packages[] | select(.name == "termigate-td") | .version'
}

bump() {
    local new=$1 old
    [[ $new =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
        die "Version must look like MAJOR.MINOR.PATCH."
    old=$(current_version)
    [[ $new != "$old" ]] || die "Version $new is already current."

    python3 - "$new" <<'PY'
from pathlib import Path
import re, sys

new = sys.argv[1]
manifest = Path("Cargo.toml")
text = manifest.read_text()
section = re.search(r"(?ms)^\[package\]\n(.*?)(?=^\[|\Z)", text)
if not section:
    sys.exit("Cargo.toml has no [package] section")
body, count = re.subn(
    r'(?m)^version\s*=\s*"[^"]*"\s*$', f'version = "{new}"', section.group(1), count=1
)
if count != 1:
    sys.exit("Could not locate the package version in Cargo.toml")
manifest.write_text(text[: section.start(1)] + body + text[section.end(1) :])

lock = Path("Cargo.lock")
text = lock.read_text()
text, count = re.subn(
    r'(?m)^(\[\[package\]\]\nname = "termigate-td"\nversion = ")[^"]+(")',
    lambda match: match[1] + new + match[2],
    text,
    count=1,
)
if count != 1:
    sys.exit("Could not locate the termigate-td entry in Cargo.lock")
lock.write_text(text)
PY

    # Fail before the release commit if the edited lockfile does not match.
    cargo metadata --format-version 1 --locked --no-deps >/dev/null
    printf 'Version %s -> %s\n' "$old" "$new"
}

sync_aur() {
    local tag=$1 version current url tmp sum
    [[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*))?$ ]] ||
        die "Tag must look like vMAJOR.MINOR or vMAJOR.MINOR.PATCH."
    version="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.${BASH_REMATCH[4]:-0}"
    current=$(current_version)
    [[ $version == "$current" ]] ||
        die "Tag $tag maps to $version but Cargo.toml is $current. Bump the version first."
    command -v makepkg >/dev/null ||
        die "makepkg is required to regenerate packaging/aur/.SRCINFO."

    url="https://github.com/Sanekek/Termigate_TD/archive/refs/tags/$tag.tar.gz"
    tmp=$(mktemp)
    if ! curl --fail --silent --show-error --location "$url" --output "$tmp"; then
        rm -f "$tmp"
        die "Could not download $url"
    fi
    [[ -s $tmp ]] || { rm -f "$tmp"; die "Downloaded archive is empty: $url"; }
    if command -v sha256sum >/dev/null; then
        sum=$(sha256sum "$tmp" | cut -d' ' -f1)
    else
        sum=$(shasum -a 256 "$tmp" | cut -d' ' -f1)
    fi
    rm -f "$tmp"

    python3 - "$tag" "$version" "$sum" <<'PY'
from pathlib import Path
import re, sys

tag, version, checksum = sys.argv[1:]
path = Path("packaging/aur/PKGBUILD")
text = path.read_text()


def replace(pattern: str, replacement: str) -> None:
    global text
    text, count = re.subn(pattern, replacement, text, count=1, flags=re.M)
    if count != 1:
        sys.exit(f"Could not update {pattern!r} in {path}")


replace(r"^pkgver=.*$", f"pkgver={version}")
replace(r"^pkgrel=.*$", "pkgrel=1")
replace(r"^_tag=.*$", f"_tag={tag}")
replace(r"^sha256sums=\(.*\)$", f"sha256sums=('{checksum}')")
path.write_text(text)
PY

    (cd packaging/aur && makepkg --printsrcinfo > .SRCINFO)
    printf 'AUR metadata synced to %s (%s)\n' "$tag" "$version"
}

[[ $# -ge 1 ]] || usage
case "$1" in
    current)
        [[ $# -eq 1 ]] || usage
        current_version
        ;;
    bump)
        [[ $# -eq 2 ]] || usage
        bump "$2"
        ;;
    sync-aur)
        [[ $# -eq 2 ]] || usage
        sync_aur "$2"
        ;;
    *) usage ;;
esac
