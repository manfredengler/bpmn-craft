#!/usr/bin/env bash
# Checks bpmn-craft against a real n8n running in Docker on this machine:
#   1. every example goes to n8n, is imported by n8n itself, exported again and read back:
#      the diagram must come back identical;
#   2. every example with a manual trigger runs in n8n without errors;
#   3. every workflow in an optional folder (e.g. n8n's public templates) goes through a
#      .bpmn file and back, is imported by n8n and exported: nodes, parameters, credentials
#      and connections must be the ones n8n gives for the original workflow.
#
#   scripts/n8n-check.sh [folder-of-n8n-workflows]
#
# Needs: docker, python3, cargo. Starts the container `bpmn-craft-n8n` (image $N8N_IMAGE,
# default n8nio/n8n:latest) if it is not running, and leaves it running.
set -euo pipefail
cd "$(dirname "$0")/.."
NAME=bpmn-craft-n8n
IMAGE=${N8N_IMAGE:-n8nio/n8n:latest}
corpus=${1:-}

cargo build -q -p bpmn-craft
craft=target/debug/bpmn-craft
work=target/n8n-check; rm -rf "$work"; mkdir -p "$work/in" "$work/out"

if ! docker ps --format '{{.Names}}' | grep -qx "$NAME"; then
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  docker run -d --name "$NAME" -p 127.0.0.1:5678:5678 -e N8N_DIAGNOSTICS_ENABLED=false -e N8N_PERSONALIZATION_ENABLED=false "$IMAGE" >/dev/null
  sleep 15
fi
echo "n8n $(docker exec "$NAME" n8n --version)"
n8n() { docker exec -e N8N_RUNNERS_BROKER_PORT=5690 "$NAME" n8n "$@" 2>/dev/null; }

# A stable workflow id per file, so importing again replaces instead of piling up.
with_id() { python3 -I -c '
import json, sys, hashlib
w = json.load(open(sys.argv[1]))
w["id"] = "bc" + hashlib.sha1(sys.argv[2].encode()).hexdigest()[:14]
json.dump(w, open(sys.argv[3], "w"), ensure_ascii=False)
print(w["id"])' "$@"; }

roundtrip() { # <workflow.json> <key> -> prints the id; n8n's export lands in $work/out/<id>.json
  local id; id=$(with_id "$1" "$2" "$work/in/$2.json")
  docker cp -q "$work/in/$2.json" "$NAME:/tmp/$2.json"
  n8n import:workflow --input="/tmp/$2.json" >/dev/null
  n8n export:workflow --id="$id" --output="/tmp/$id.json" >/dev/null
  docker cp -q "$NAME:/tmp/$id.json" "$work/out/$id.json"
  echo "$id"
}

fail=0
echo; echo "== Ejemplos: bpmn-craft → n8n → bpmn-craft"
for f in examples/*.bpmn; do
  b=$(basename "$f" .bpmn)
  $craft convert "$f" "$work/$b.n8n.json" >/dev/null
  id=$(roundtrip "$work/$b.n8n.json" "ex-$b")
  # n8n exports a list with one workflow.
  python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1])); json.dump(v[0] if isinstance(v,list) else v, open(sys.argv[2],"w"), ensure_ascii=False)' "$work/out/$id.json" "$work/$b.back.n8n.json"
  $craft convert "$work/$b.n8n.json" "$work/$b.sent.json" >/dev/null
  $craft convert "$work/$b.back.n8n.json" "$work/$b.back.json" >/dev/null
  if cmp -s "$work/$b.sent.json" "$work/$b.back.json"; then same="igual"; else same="DISTINTO"; fail=1; fi
  run=$( (n8n execute --id="$id" --rawOutput || true) | python3 -I -c '
import json, sys
t = sys.stdin.read(); i = t.find("{")
if i < 0: print("no se ejecuta (sin disparador manual)"); sys.exit()
r = json.loads(t[i:])["data"]["resultData"]
errs = [k for k, v in r["runData"].items() for x in v if x.get("error")]
print("se ejecuta: %d nodos%s" % (len(r["runData"]), ", errores en %s" % errs if errs or r.get("error") else ", sin errores"))')
  printf '  %-14s %-9s %s\n' "$b" "$same" "$run"
  case "$run" in *errores\ en*) fail=1;; esac
done

if [ -n "$corpus" ]; then
  echo; echo "== Flujos de $corpus: n8n → .bpmn → n8n → importado y exportado por n8n"
  total=0; ok=0
  for f in "$corpus"/*.json; do
    b=$(basename "$f" .json); total=$((total+1))
    cp "$f" "$work/$b.n8n.json"
    $craft convert "$work/$b.n8n.json" "$work/$b.bpmn" >/dev/null
    $craft convert "$work/$b.bpmn" "$work/$b.again.n8n.json" >/dev/null
    id=$(roundtrip "$work/$b.again.n8n.json" "t-$b")
    # What n8n itself makes of the original (it updates old credential forms, for one).
    base=$(roundtrip "$f" "o-$b")
    if python3 -I -c '
import json, sys
def shape(path):
    v = json.load(open(path)); v = v[0] if isinstance(v, list) else v
    nodes = {}
    for n in v["nodes"]:
        o = {k: x for k, x in n.items() if k not in ("notes", "id", "name", "webhookId")}
        nodes[n["name"]] = o
    links = set()
    for src, c in (v.get("connections") or {}).items():
        for typ, outs in c.items():
            for k, out in enumerate(outs or []):
                for l in out or []:
                    links.add((src, typ, k, l["node"], l.get("index", 0)))
    return nodes, links
a, b = shape(sys.argv[1]), shape(sys.argv[2])
if a != b:
    lost = sorted(a[1] - b[1])[:3]; extra = sorted(b[1] - a[1])[:3]
    diff = [k for k in a[0] if a[0][k] != b[0].get(k)][:3]
    print("   ", sys.argv[3], "nodos", diff, "enlaces perdidos", lost, "sobrantes", extra); sys.exit(1)
' "$work/out/$base.json" "$work/out/$id.json" "$b"; then ok=$((ok+1)); else fail=1; fi
  done
  echo "  $ok de $total iguales después de pasar por bpmn-craft y por n8n"
fi
exit $fail
