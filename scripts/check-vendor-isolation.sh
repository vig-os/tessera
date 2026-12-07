#!/usr/bin/env bash
# ADR-0057 Phase 1: default and lean builds, including tests, must not require vendor decoders.
set -euo pipefail
workspace=${TESSERA_WORKSPACE:-"$(dirname "$0")/../tessera"}
cd "$workspace"
for configuration in default lean; do
  flags=()
  if [[ "$configuration" == lean ]]; then flags+=(--no-default-features); fi
  for package in tessera-cli tessera-ingest tessera-core tessera-io tessera-py tessera-wasm; do
    # Include dev/build edges too: a lean test build must not acquire native vendor libraries.
    graph=$(cargo tree --locked --offline -e normal,build,dev -p "$package" "${flags[@]}" --prefix none)
    if [[ "$graph" =~ (^|$'\n')(hdf5|dicom)[^[:space:]]*[[:space:]]v ]]; then
      echo "$package: $configuration dependency graph contains a vendor decoder" >&2
      echo "$graph" >&2
      exit 1
    fi
  done
done
