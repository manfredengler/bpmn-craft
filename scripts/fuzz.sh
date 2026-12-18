#!/usr/bin/env bash
# Fuzzing of the readers (optional, not in CI). Starts from the examples, so the fuzzer mutates
# real files instead of random bytes. Needs nightly and cargo-fuzz:
#   rustup toolchain install nightly --profile minimal && cargo install cargo-fuzz
# Usage: scripts/fuzz.sh [bpmn|mermaid|excalidraw|n8n|all] [seconds per reader, default 300]
set -euo pipefail
cd "$(dirname "$0")/../fuzz"
targets=${1:-all}
secs=${2:-300}
[ "$targets" = all ] && targets="bpmn mermaid excalidraw n8n"
for t in $targets; do
  case $t in mermaid) ext=mmd ;; n8n) ext=n8n.json ;; *) ext=$t ;; esac
  mkdir -p "corpus/$t"
  cp ../examples/*."$ext" "corpus/$t/"
  echo "== $t ($secs s)"
  cargo +nightly fuzz run "$t" --release -- -max_total_time="$secs" -max_len=65536 || failed="$failed $t"
done
if [ -n "${failed:-}" ]; then
  echo "Fallas en:$failed. El caso queda en fuzz/artifacts/<lector>/; se repite con:"
  echo "  cargo +nightly fuzz run <lector> fuzz/artifacts/<lector>/<archivo>"
  exit 1
fi
echo "Sin fallas."
