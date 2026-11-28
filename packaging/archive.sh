#!/bin/sh
# Package an already built executable. Call from the repository root.
set -eu
platform=$1
binary=$2
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
dir="$stage/files"
mkdir -p "$dir" target/dist
install -m 755 "$binary" "$dir/termigate-td"
cp LICENSE "$dir/"
out="$(pwd)/target/dist/Termigate-TD-$platform"
case "$platform" in
    macOS)
        install -m 755 "packaging/Play Termigate TD.command" "$dir/"
        cp packaging/macOS.txt "$dir/START HERE.txt"
        (cd "$dir" && zip -X -q "$stage/game.zip" 'Play Termigate TD.command' termigate-td LICENSE 'START HERE.txt')
        mv "$stage/game.zip" "$out.zip"
        ;;
    linux-x86_64|linux-arm64)
        cp packaging/Linux.txt "$dir/START HERE.txt"
        tar --owner=0 --group=0 --numeric-owner -C "$dir" -czf "$stage/game.tar.gz" termigate-td LICENSE 'START HERE.txt'
        mv "$stage/game.tar.gz" "$out.tar.gz"
        ;;
    *) exit 2 ;;
esac
