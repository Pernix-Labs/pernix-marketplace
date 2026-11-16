#!/bin/sh
# Reference estimator for agy transcript_full.jsonl (POSIX sh + jq). Usage: sh estimate.sh <transcript_full.jsonl>
# Prints {checkpoints, sinceBytes, prTokens, tailBytes, estReported, estBytes}:
#   sinceBytes  = bytes after the last CHECKPOINT line (whole file if none)
#   prTokens    = input_tokens + cache_read_tokens + output_tokens of the last PLANNER_RESPONSE after it (null if none)
#   tailBytes   = bytes after that PLANNER_RESPONSE line
#   estReported = prTokens + tailBytes/4 (agy >= 1.4.10 trigger shape), else sinceBytes/4
#   estBytes    = sinceBytes/4 (agy <= 1.4.9 trigger shape, minus system prompt + tool declarations)
# Line-oriented: agy writes one compact JSON object per line with "type" after "source".
t=$1
ck=$(grep -n ',"type":"CHECKPOINT",' "$t" | tail -n 1 | cut -d: -f1)
ck=${ck:-0}
nck=$(grep -c ',"type":"CHECKPOINT",' "$t")
tail -n +"$((ck + 1))" "$t" > "${TMPDIR:-/tmp}/est.$$"
since=$(wc -c < "${TMPDIR:-/tmp}/est.$$" | tr -d ' ')
pr=$(grep -n ',"type":"PLANNER_RESPONSE",' "${TMPDIR:-/tmp}/est.$$" | tail -n 1)
if [ -n "$pr" ]; then
  prl=${pr%%:*}
  prt=$(printf '%s' "${pr#*:}" | jq '(.input_tokens // 0) + (.cache_read_tokens // 0) + (.output_tokens // 0)')
  tailb=$(tail -n +"$((prl + 1))" "${TMPDIR:-/tmp}/est.$$" | wc -c | tr -d ' ')
else
  prt=null; tailb=$since
fi
rm -f "${TMPDIR:-/tmp}/est.$$"
jq -nc --argjson n "$nck" --argjson s "$since" --argjson p "$prt" --argjson tb "$tailb" \
  '{checkpoints: $n, sinceBytes: $s, prTokens: $p, tailBytes: $tb,
    estReported: (if $p == null then ($s / 4 | floor) else $p + ($tb / 4 | floor) end), estBytes: ($s / 4 | floor)}'
