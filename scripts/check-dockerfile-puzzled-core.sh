#!/usr/bin/env bash
# Regression: api image must COPY workspace library crates (puzzled-core + puzzled-capabilities).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DF="$ROOT/crates/puzzled-server/Dockerfile"
grep -q 'COPY crates/puzzled-core' "$DF"
grep -q 'puzzled-core/src' "$DF"
grep -q 'COPY crates/puzzled-capabilities' "$DF"
grep -q 'puzzled-capabilities/src' "$DF"
echo "PASS: Dockerfile copies puzzled-core and puzzled-capabilities sources"
