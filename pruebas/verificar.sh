#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."

estado=0
cargo test --manifest-path herramientas/Cargo.toml --locked --workspace || estado=1
cargo test --manifest-path instalador/Cargo.toml --locked --workspace --features gui || estado=1
cargo test --manifest-path oficina/Cargo.toml --locked --workspace || estado=1
exit "$estado"
