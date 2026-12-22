#!/bin/sh
# Собрать мост relab-bridge для Linux (x86_64) в src-tauri/resources/relab-bridge.
# Его кладёт в пакет .deb бандлер Tauri (tauri.linux.conf.json, bundle.resources).
#
# Запуск: npm run bridge:build:linux (на Linux или в CI на ubuntu-раннере).
set -eu
cd "$(dirname "$0")/.."

cargo build --release --manifest-path bridge/Cargo.toml
out=src-tauri/resources/relab-bridge
rm -f "$out"
cp bridge/target/release/relab-bridge "$out"
chmod 755 "$out"
"$out" --version
