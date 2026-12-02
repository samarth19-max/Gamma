#!/usr/bin/env bash
# GammaLocal smoke test — requires the server running (default: http://127.0.0.1:8787).
# Exercises CRUD, exports, imports, share/analytics, search and SSRF blocking.
set -euo pipefail

BASE="${1:-${GAMMA_URL:-http://127.0.0.1:8787}}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

pass=0
fail=0
check() {
  local name="$1" expected="$2" actual="$3"
  if [[ "$expected" == "$actual" ]]; then
    printf 'PASS %s\n' "$name"
    pass=$((pass + 1))
  else
    printf 'FAIL %s (expected %s, got %s)\n' "$name" "$expected" "$actual"
    fail=$((fail + 1))
  fi
}

json_get() {
  python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"
}

code=$(curl -s -o "$TMP/index.html" -w '%{http_code}' "$BASE/")
check "index serves" 200 "$code"
grep -q "GammaLocal" "$TMP/index.html"
check "index content" 0 "$?"

code=$(curl -s -o "$TMP/status.json" -w '%{http_code}' "$BASE/api/ai/status")
check "AI status endpoint" 200 "$code"
ready=$(json_get 'd["llm_ready"]' < "$TMP/status.json")
check "local LLM ready" True "$ready"

code=$(curl -s -o "$TMP/doc.json" -w '%{http_code}' -X POST "$BASE/api/docs" \
  -H 'Content-Type: application/json' \
  -d '{"kind":"presentation","title":"Smoke Deck","theme":"midnight"}')
check "create doc" 200 "$code"
doc_id=$(json_get 'd["id"]' < "$TMP/doc.json")

cat > "$TMP/patch.json" <<'JSON'
{"data":{"subtitle":"Smoke test","visual_style":"illustration","cards":[
  {"id":"c1","layout":"cover","blocks":[
    {"type":"heading","text":"Smoke Deck","level":1},
    {"type":"paragraph","md":"Testing all features locally"}
  ],"notes":""}
]},"title":"Smoke Deck"}
JSON
code=$(curl -s -o /dev/null -w '%{http_code}' -X PATCH "$BASE/api/docs/$doc_id" \
  -H 'Content-Type: application/json' -d @"$TMP/patch.json")
check "update doc" 200 "$code"

for fmt in pptx docx pdf md json html; do
  code=$(curl -s -o "$TMP/out.$fmt" -w '%{http_code}' "$BASE/api/docs/$doc_id/export/$fmt")
  check "export $fmt" 200 "$code"
done

printf '# Imported\n\n## First\n\n- Alpha\n- Beta\n' > "$TMP/sample.md"
for f in sample.md out.pptx out.docx out.pdf; do
  code=$(curl -s -o "$TMP/imp-$f.json" -w '%{http_code}' -F "file=@$TMP/$f" "$BASE/api/import")
  check "import $f" 200 "$code"
done

code=$(curl -s -o "$TMP/share.json" -w '%{http_code}' -X POST "$BASE/api/docs/$doc_id/share" \
  -H 'Content-Type: application/json' -d '{"enabled":true}')
check "enable sharing" 200 "$code"
slug=$(json_get 'd["slug"]' < "$TMP/share.json")
code=$(curl -s -o "$TMP/page.html" -w '%{http_code}' "$BASE/s/$slug")
check "share page" 200 "$code"
grep -q "Smoke Deck" "$TMP/page.html"
check "share content" 0 "$?"
curl -s -X POST "$BASE/s/$slug/view" > /dev/null
code=$(curl -s -o "$TMP/analytics.json" -w '%{http_code}' "$BASE/api/docs/$doc_id/analytics")
check "analytics endpoint" 200 "$code"

for url in "http://127.0.0.1:8801/" "http://localhost/" "file:///etc/passwd"; do
  code=$(curl -s -o /dev/null -w '%{http_code}' -X POST "$BASE/api/import/url" \
    -H 'Content-Type: application/json' -d "{\"url\":\"$url\"}")
  if [[ "$code" == "400" || "$code" == "403" ]]; then
    check "SSRF blocked $url" ok ok
  else
    check "SSRF blocked $url" blocked "$code"
  fi
done

printf '\nResult: %d passed, %d failed\n' "$pass" "$fail"
[[ "$fail" -eq 0 ]]
