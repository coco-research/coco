#!/usr/bin/env bash
# Fetch a single HTTPS source for a persona evidence directory and log to manifest.tsv.
# Usage: scripts/persona-fetch.sh <dir> <slug> <file> <url>
set -u

usage_err() {
  printf '%s\n' "$1" >&2
  exit 2
}

is_plain_name() {
  local val="$1"
  case "$val" in
    ""|.|..|*/*) return 1 ;;
  esac
  case "$val" in
    *[!A-Za-z0-9._-]*) return 1 ;;
  esac
  return 0
}

if [ "$#" -ne 4 ]; then
  usage_err "usage: persona-fetch.sh <dir> <slug> <file> <url>"
fi

base="$1"
slug="$2"
file="$3"
url="$4"

if [ -z "$base" ]; then
  usage_err "error: directory must be non-empty"
fi
if ! is_plain_name "$slug"; then
  usage_err "error: invalid slug (must be a plain name)"
fi
if ! is_plain_name "$file"; then
  usage_err "error: invalid filename (must be a plain name)"
fi
case "$url" in
  https://?*) ;;
  *) usage_err "error: url must start with https://" ;;
esac

dir="$base/$slug"
mkdir -p -- "$dir" || exit 1
out="$dir/$file"

raw_res=$(curl -sS -L --max-redirs 5 --proto '=https' --proto-redir '=https' \
  --connect-timeout 10 --speed-time 10 --speed-limit 1 --max-time 60 \
  -o "$out" -w '%{http_code}\t%{url_effective}\t%{content_type}\t%{size_download}' \
  -- "$url" 2>>"$base/fetch.stderr")
curl_rc=$?
res=$(printf '%s' "$raw_res" | tr '\n' ' ')
if [ "$curl_rc" -ne 0 ]; then
  tab=$(printf '\t')
  status="${res%%"$tab"*}"
  if [ "$status" = "200" ]; then
    if [ "$status" = "$res" ]; then
      res="FETCH-INCOMPLETE($curl_rc)"
    else
      res="FETCH-INCOMPLETE($curl_rc)${tab}${res#*"$tab"}"
    fi
  fi
fi

printf '%s\t%s\t%s\t%s\t%s\n' "$(date -u +%FT%TZ)" "$slug" "$file" "$url" "$res" >> "$base/manifest.tsv"
printf '%s\t%s\n' "$file" "$res"
exit "$curl_rc"
