#!/usr/bin/env bash
# Offline hermetic tests for scripts/persona-fetch.sh and scripts/persona-evidence.py.
# Works under bash 5 and macOS /bin/bash 3.2; makes 0 network calls.
set -u

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$ROOT" || exit 1

TMP="$(mktemp -d "${TMPDIR:-/tmp}/persona-ev-test.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

STUB_BIN="$TMP/bin"
mkdir -p "$STUB_BIN"

CURL_MARKER="$TMP/curl-was-called"
cat > "$STUB_BIN/curl" <<EOF
#!/usr/bin/env bash
set -u
printf 'called\n' > "$CURL_MARKER"
out=""
prev=""
url=""
for arg in "\$@"; do
  if [ "\$prev" = "-o" ]; then
    out="\$arg"
  fi
  prev="\$arg"
  url="\$arg"
done
if [ "\$url" = "https://example.invalid/fail-connect" ]; then
  printf 'curl: (7) Failed to connect to example.invalid port 443\n' >&2
  printf '000\thttps://example.invalid/fail-connect\t\t0'
  exit 7
fi
if [ "\$url" = "https://example.invalid/partial-18" ]; then
  if [ -n "\$out" ]; then
    printf '<html><body>Truncated' > "\$out"
  fi
  printf 'curl: (18) transfer closed with outstanding read data remaining\n' >&2
  printf '200\thttps://example.invalid/partial-18\ttext/html\t21'
  exit 18
fi
if [ -n "\$out" ]; then
  printf '<html><body>Fetched fixture page</body></html>\n' > "\$out"
fi
printf '200\thttps://example.invalid/fetched.html\ttext/html\t45'
exit 0
EOF
chmod +x "$STUB_BIN/curl"
export PATH="$STUB_BIN:$PATH"

fail=0
pass() { echo "  PASS: $1"; }
fail_() { echo "  FAIL: $1"; fail=1; }

FETCH_DIR="$TMP/fetch"
SLUG="fixture-expert"
TEST_DATE="2026-01-15"
OTHER_DATE="2026-01-14"
mkdir -p "$FETCH_DIR/$SLUG"

cat > "$FETCH_DIR/$SLUG/page1.html" <<'EOF'
<!doctype html>
<html>
<head><style>.hidden { display: none; }</style></head>
<body>
<script>var secret_in_script = "Hidden script only text";</script>
<p>Distributed caching cuts tail latency.</p>
<p>uppercase protocol standard</p>
<p>It&#8217;s a rock&ndash;solid protocol&#8230;</p>
<blockquote>"Zero-copy serialization keeps memory bounded."</blockquote>
</body>
</html>
EOF

cat > "$FETCH_DIR/$SLUG/page2.html" <<'EOF'
<!doctype html>
<html>
<body>
<p>Main article body.</p>
<script type="application/json">{"quote": "Only inside embedded page state."}</script>
</body>
</html>
EOF

cat > "$FETCH_DIR/$SLUG/feed.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><item><title><![CDATA[RSS feed claim verified.]]></title></item></channel></rss>
EOF

printf '%%PDF-1.4\n%%fake pdf fixture\n' > "$FETCH_DIR/$SLUG/doc.pdf"

cat > "$FETCH_DIR/manifest.tsv" <<EOF
${TEST_DATE}T10:00:00Z	${SLUG}	page1.html	https://example.invalid/page1	200	https://example.invalid/page1	text/html	200
${TEST_DATE}T10:01:00Z	${SLUG}	page2.html	https://example.invalid/page2	200	https://example.invalid/page2	text/html	150
${TEST_DATE}T10:02:00Z	${SLUG}	feed.xml	https://example.invalid/feed.xml	200	https://example.invalid/feed.xml	application/xml	120
${TEST_DATE}T10:03:00Z	${SLUG}	doc.pdf	https://example.invalid/doc.pdf	200	https://example.invalid/doc.pdf	application/pdf	30
${OTHER_DATE}T09:00:00Z	${SLUG}	old.html	https://example.invalid/old	200	https://example.invalid/old	text/html	80
${TEST_DATE}T10:04:00Z	${SLUG}	missing.html	https://example.invalid/err404	404	https://example.invalid/err404	text/html	0
EOF

# 1. evidence: clean OK + OK-CASE + RSS -> exit 0
cat > "$FETCH_DIR/$SLUG/claims.tsv" <<'EOF'
c1	Exact match	https://example.invalid/page1	Distributed caching cuts tail latency.
c2	Case fold match	https://example.invalid/page1	UPPERCASE PROTOCOL STANDARD
c3	Smart punctuation	https://example.invalid/page1	It's a rock-solid protocol…
c4	XML CDATA match	https://example.invalid/feed.xml	RSS feed claim verified.
EOF
out=$(python3 scripts/persona-evidence.py evidence "$FETCH_DIR" "$SLUG" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "c2 OK-CASE" && printf '%s\n' "$out" | grep -q "4 claims, 0 missing"; then
  pass "evidence OK, OK-CASE, smart punctuation, and XML CDATA -> rc=0"
else
  fail_ "evidence clean case failed (rc=$rc): $out"
fi

# 2. evidence: MISSING + NOT-FETCHED-200 (wrong date & non-200) -> exit 1
cat > "$FETCH_DIR/$SLUG/claims.tsv" <<'EOF'
c1	Missing text	https://example.invalid/page1	Text absent from page
c2	Script-only text ignored	https://example.invalid/page1	Hidden script only text
c3	Wrong date manifest row	https://example.invalid/old	Anything
c4	Non-200 manifest row	https://example.invalid/err404	Anything
EOF
out=$(python3 scripts/persona-evidence.py evidence "$FETCH_DIR" "$SLUG" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] \
   && printf '%s\n' "$out" | grep -q "c1 MISSING" \
   && printf '%s\n' "$out" | grep -q "c2 MISSING" \
   && printf '%s\n' "$out" | grep -q "c3 NOT-FETCHED-200" \
   && printf '%s\n' "$out" | grep -q "c4 NOT-FETCHED-200"; then
  pass "evidence MISSING + NOT-FETCHED-200 (wrong date + non-200) -> rc!=0"
else
  fail_ "evidence failure cases failed (rc=$rc): $out"
fi

# 3. evidence PDF with PDFKit disabled -> PDF-TEXT-UNAVAILABLE + non-zero exit
cat > "$FETCH_DIR/$SLUG/claims.tsv" <<'EOF'
c1	PDF claim	https://example.invalid/doc.pdf	Some PDF phrase
EOF
out=$(PERSONA_EVIDENCE_NO_PDFKIT=1 python3 scripts/persona-evidence.py evidence "$FETCH_DIR" "$SLUG" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q "PDF-TEXT-UNAVAILABLE"; then
  pass "evidence PDF without PDFKit -> PDF-TEXT-UNAVAILABLE and rc!=0"
else
  fail_ "evidence PDF unavailable case failed (rc=$rc): $out"
fi

# 4. quotes: OK (including page JSON text in script tag) -> exit 0
cat > "$TMP/persona-quotes-ok.md" <<'EOF'
---
slug: fixture-expert
---
> "Zero-copy serialization keeps memory bounded." [Source](https://example.invalid/page1)

> "Only inside embedded page state." [JSON](https://example.invalid/page2)
EOF
out=$(python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-ok.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "misses: 0"; then
  pass "quotes OK (HTML + embedded script JSON) -> rc=0, misses: 0"
else
  fail_ "quotes OK failed (rc=$rc): $out"
fi

# 4b. quotes C1: curly-quoted span on page -> OK (rc=0); curly-quoted span absent -> MISS (rc!=0)
cat > "$TMP/persona-quotes-curly-ok.md" <<'EOF'
---
slug: fixture-expert
---
> “Zero-copy serialization keeps memory bounded.” [Source](https://example.invalid/page1)
EOF
out=$(python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-curly-ok.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "OK   Zero-copy" && printf '%s\n' "$out" | grep -q "misses: 0"; then
  pass "quotes curly OK -> rc=0, misses: 0"
else
  fail_ "quotes curly OK failed (rc=$rc): $out"
fi

cat > "$TMP/persona-quotes-curly-miss.md" <<'EOF'
---
slug: fixture-expert
---
> “Curly quote not present on page.” [Source](https://example.invalid/page1)
EOF
out=$(python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-curly-miss.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q "MISS Curly quote" && printf '%s\n' "$out" | grep -q "misses: 1"; then
  pass "quotes curly MISS -> rc!=0, misses: 1"
else
  fail_ "quotes curly MISS failed (rc=$rc): $out"
fi

# 4c. quotes F1: RSS/Atom CDATA title unwraps in quotes mode just like evidence mode -> OK (rc=0)
cat > "$TMP/persona-quotes-cdata.md" <<'EOF'
---
slug: fixture-expert
---
> "RSS feed claim verified." [Feed](https://example.invalid/feed.xml)
EOF
out=$(python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-cdata.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "OK   RSS feed claim verified." && printf '%s\n' "$out" | grep -q "misses: 0"; then
  pass "quotes XML CDATA unwraps and gives OK -> rc=0, misses: 0"
else
  fail_ "quotes XML CDATA failed (rc=$rc): $out"
fi

# 5. quotes: MISS + wrong-date refusal -> exit 1
cat > "$TMP/persona-quotes-miss.md" <<'EOF'
---
slug: fixture-expert
---
> "Quote not present on page." [Source](https://example.invalid/page1)
EOF
out=$(python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-miss.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q "MISS" && printf '%s\n' "$out" | grep -q "misses: 1"; then
  pass "quotes MISS -> rc!=0, misses: 1"
else
  fail_ "quotes MISS failed (rc=$rc): $out"
fi

out=$(python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-ok.md" --date "$OTHER_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q "misses: 2"; then
  pass "quotes wrong date refuses stale 200 rows -> rc!=0"
else
  fail_ "quotes wrong-date refusal failed (rc=$rc): $out"
fi

# 6. quotes PDF with PDFKit disabled -> PDF-TEXT-UNAVAILABLE + non-zero exit
cat > "$TMP/persona-quotes-pdf.md" <<'EOF'
---
slug: fixture-expert
---
> "Quoted from PDF." [PDF](https://example.invalid/doc.pdf)
EOF
out=$(PERSONA_EVIDENCE_NO_PDFKIT=1 python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-pdf.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q "PDF-TEXT-UNAVAILABLE"; then
  pass "quotes PDF without PDFKit -> PDF-TEXT-UNAVAILABLE and rc!=0"
else
  fail_ "quotes PDF unavailable failed (rc=$rc): $out"
fi

# 6b. quotes F4: PDF-less page plus readable page without quote -> MISS (not PDF-TEXT-UNAVAILABLE)
cat > "$TMP/persona-quotes-pdf-and-readable.md" <<'EOF'
---
slug: fixture-expert
---
> "Missing from readable page too." [PDF](https://example.invalid/doc.pdf) [HTML](https://example.invalid/page1)
EOF
out=$(PERSONA_EVIDENCE_NO_PDFKIT=1 python3 scripts/persona-evidence.py quotes "$FETCH_DIR" "$SLUG" "$TMP/persona-quotes-pdf-and-readable.md" --date "$TEST_DATE" 2>/dev/null)
rc=$?
if [ "$rc" -ne 0 ] \
   && printf '%s\n' "$out" | grep -q "^MISS Missing from readable page too." \
   && ! printf '%s\n' "$out" | grep -q "^PDF-TEXT-UNAVAILABLE " \
   && printf '%s\n' "$out" | grep -q "^misses: 1$"; then
  pass "quotes PDF-less plus readable page without quote -> MISS (not PDF-TEXT-UNAVAILABLE) and rc!=0"
else
  fail_ "quotes F4 mixed PDF + readable MISS failed (rc=$rc): $out"
fi

# 7. urls: OK on TEST_DATE, refusal on OTHER_DATE and non-200
cat > "$TMP/persona-urls-ok.md" <<'EOF'
---
slug: fixture-expert
---
Sources: https://example.invalid/page1, https://example.invalid/page2.
EOF
out=$(python3 scripts/persona-evidence.py urls "$FETCH_DIR" "$SLUG" "$TMP/persona-urls-ok.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "2 urls, 2 fetched 200 today, 0 not"; then
  pass "urls OK -> 2 of 2 fetched 200 today, rc=0"
else
  fail_ "urls OK failed (rc=$rc): $out"
fi

out=$(python3 scripts/persona-evidence.py urls "$FETCH_DIR" "$SLUG" "$TMP/persona-urls-ok.md" --date "$OTHER_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q "NOT-200-TODAY"; then
  pass "urls wrong date refuses -> NOT-200-TODAY and rc!=0"
else
  fail_ "urls wrong date failed (rc=$rc): $out"
fi

cat > "$TMP/persona-urls-404.md" <<'EOF'
---
slug: fixture-expert
---
Source: https://example.invalid/err404
EOF
out=$(python3 scripts/persona-evidence.py urls "$FETCH_DIR" "$SLUG" "$TMP/persona-urls-404.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q "NOT-200-TODAY 404"; then
  pass "urls non-200 (404) refuses -> rc!=0"
else
  fail_ "urls non-200 failed (rc=$rc): $out"
fi

# 7b. urls C2: http:// link is listed and fails as NOT-200-TODAY -> rc!=0
cat > "$TMP/persona-urls-http.md" <<'EOF'
---
slug: fixture-expert
---
Sources: https://example.invalid/page1, http://example.invalid/insecure
EOF
out=$(python3 scripts/persona-evidence.py urls "$FETCH_DIR" "$SLUG" "$TMP/persona-urls-http.md" --date "$TEST_DATE" 2>&1)
rc=$?
if [ "$rc" -ne 0 ] \
   && printf '%s\n' "$out" | grep -q "NOT-200-TODAY None http://example.invalid/insecure" \
   && printf '%s\n' "$out" | grep -q "2 urls, 1 fetched 200 today, 1 not"; then
  pass "urls http:// link listed and refused as NOT-200-TODAY -> rc!=0"
else
  fail_ "urls http:// link failed (rc=$rc): $out"
fi

# 8. persona-fetch.sh: bad slug, bad filename, non-https refused BEFORE curl
for bad_case in \
  "../evil|p1.html|https://example.invalid/a" \
  "a/b|p1.html|https://example.invalid/a" \
  "..|p1.html|https://example.invalid/a" \
  "valid-slug|../p1.html|https://example.invalid/a" \
  "valid-slug|sub/p1.html|https://example.invalid/a" \
  "valid-slug|p1.html|http://example.invalid/a"
do
  IFS='|' read -r bslug bfile burl <<EOF
$bad_case
EOF
  rm -f "$CURL_MARKER"
  out=$(bash scripts/persona-fetch.sh "$FETCH_DIR" "$bslug" "$bfile" "$burl" 2>&1)
  rc=$?
  if [ "$rc" -ne 0 ] && [ ! -e "$CURL_MARKER" ]; then
    pass "persona-fetch.sh refused ($bslug, $bfile, $burl) before curl"
  else
    fail_ "persona-fetch.sh did not refuse before curl ($bslug, $bfile, $burl) rc=$rc: $out"
  fi
done

# 9. persona-fetch.sh: valid call writes file + appends manifest via stubbed curl
rm -f "$CURL_MARKER"
out=$(bash scripts/persona-fetch.sh "$FETCH_DIR" "$SLUG" "fetched.html" "https://example.invalid/fetched.html" 2>&1)
rc=$?
if [ "$rc" -eq 0 ] \
   && [ -f "$CURL_MARKER" ] \
   && [ -f "$FETCH_DIR/$SLUG/fetched.html" ] \
   && grep -q "https://example.invalid/fetched.html" "$FETCH_DIR/manifest.tsv"; then
  pass "persona-fetch.sh valid call saves file and appends manifest row"
else
  fail_ "persona-fetch.sh valid call failed (rc=$rc): $out"
fi

# 10. persona-fetch.sh F2: failed fetch keeps curl stderr out of manifest status column
rm -f "$CURL_MARKER"
out=$(bash scripts/persona-fetch.sh "$FETCH_DIR" "$SLUG" "fail.html" "https://example.invalid/fail-connect" 2>&1)
rc=$?
fail_row=$(grep "https://example.invalid/fail-connect" "$FETCH_DIR/manifest.tsv" | tail -n 1)
fail_status=$(printf '%s\n' "$fail_row" | awk -F '\t' '{print $5}')
if [ "$rc" -ne 0 ] \
   && [ -n "$fail_row" ] \
   && [ "$fail_status" = "000" ] \
   && ! printf '%s\n' "$fail_row" | grep -q "curl:"; then
  pass "persona-fetch.sh failed fetch keeps curl stderr out of manifest status column (status=000)"
else
  fail_ "persona-fetch.sh failed fetch leaked stderr or wrong status (rc=$rc, status=$fail_status, row=$fail_row)"
fi

# 11. persona-fetch.sh F3: curl rc!=0 after 200 header writes FETCH-INCOMPLETE(<rc>), and urls counts it as not 200
rm -f "$CURL_MARKER"
out=$(bash scripts/persona-fetch.sh "$FETCH_DIR" "$SLUG" "partial.html" "https://example.invalid/partial-18" 2>&1)
rc=$?
partial_row=$(grep "https://example.invalid/partial-18" "$FETCH_DIR/manifest.tsv" | tail -n 1)
partial_status=$(printf '%s\n' "$partial_row" | awk -F '\t' '{print $5}')
partial_eff=$(printf '%s\n' "$partial_row" | awk -F '\t' '{print $6}')
partial_ct=$(printf '%s\n' "$partial_row" | awk -F '\t' '{print $7}')
partial_sz=$(printf '%s\n' "$partial_row" | awk -F '\t' '{print $8}')
TODAY_UTC=$(date -u +%F)
cat > "$TMP/persona-urls-partial.md" <<'EOF'
---
slug: fixture-expert
---
Source: https://example.invalid/partial-18
EOF
urls_out=$(python3 scripts/persona-evidence.py urls "$FETCH_DIR" "$SLUG" "$TMP/persona-urls-partial.md" --date "$TODAY_UTC" 2>&1)
urls_rc=$?
if [ "$rc" -eq 18 ] \
   && [ "$partial_status" = "FETCH-INCOMPLETE(18)" ] \
   && [ "$partial_eff" = "https://example.invalid/partial-18" ] \
   && [ "$partial_ct" = "text/html" ] \
   && [ "$partial_sz" = "21" ] \
   && [ "$urls_rc" -ne 0 ] \
   && printf '%s\n' "$urls_out" | grep -q "NOT-200-TODAY FETCH-INCOMPLETE(18) https://example.invalid/partial-18" \
   && printf '%s\n' "$urls_out" | grep -q "1 urls, 0 fetched 200 today, 1 not"; then
  pass "persona-fetch.sh partial 200 with curl rc=18 writes FETCH-INCOMPLETE(18) and urls counts as not 200"
else
  fail_ "persona-fetch.sh F3 partial 200 failed (rc=$rc, status=$partial_status, eff=$partial_eff, ct=$partial_ct, sz=$partial_sz, urls_rc=$urls_rc, urls_out=$urls_out)"
fi

if [ "$fail" -eq 0 ]; then
  echo "check-persona-evidence: all passed"
else
  echo "check-persona-evidence: FAILED"
fi
exit "$fail"
