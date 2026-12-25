#!/usr/bin/env bash
# Install the i686 musl compiler after checking the entire download.
set -euo pipefail

url=${STIPPLEFS_I686_URL:-https://toolchains.bootlin.com/downloads/releases/toolchains/x86-i686/tarballs/x86-i686--musl--stable-2024.05-1.tar.xz}
digest=${STIPPLEFS_I686_SHA256:-f16c0f2cff527bdf9753135d5e22dfe81390f3646c34d05d951d23f76fbe06e9}
dest=${1:-"$HOME/i686-toolchain"}

scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT

(
    cd "$scratch"
    curl --fail --silent --show-error --location --retry 3 --output compiler.tar.xz "$url"
    printf '%s  compiler.tar.xz\n' "$digest" | sha256sum --check --strict -
)
mkdir -p "$dest"
tar -xJf "$scratch/compiler.tar.xz" -C "$dest" --strip-components=1
