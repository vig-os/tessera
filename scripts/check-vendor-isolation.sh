#!/usr/bin/env bash
# ADR-0057 Phase 1: normal lean dependency graphs must not require libhdf5.
set -euo pipefail
workspace=${TESSERA_WORKSPACE:-"$(dirname "$0")/../tessera"}
cd "$workspace"
for package in tessera-cli tessera-ingest tessera-core tessera-io tessera-py tessera-wasm; do
  graph=$(cargo tree --locked --offline -e normal -p "$package" --no-default-features --prefix none)
  if [[ "$graph" =~ (^|$'\n')hdf5[^[:space:]]*[[:space:]]v ]]; then
    echo "$package: lean normal dependency graph contains HDF5" >&2
    echo "$graph" >&2
    exit 1
  fi
done
