#!/usr/bin/env bash
# Multi-host allocator evidence (Linux twin of
# scripts/multi-host-allocator-test.ps1): the HTTP counter allocator
# (server container with the durable FileStore on a shared volume) and
# two independent client containers on an isolated network. Clients are
# SIGKILLed mid-stream and restarted; the server is killed and restarted
# against the same store volume. Asserts global uniqueness of every ID
# emitted across all segments and hosts.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
WORK="$(mktemp -d)"
NET="genoid-mh-net"
VOL="genoid-mh-store"
IMG="genoid-alloc:test"
RESULT="results/multi-host-allocator-linux.json"
NAMES="alloc-server client-a1 client-a2 client-b1 client-b2 client-c1"

ENGINE="${ENGINE:-}"
if [ -z "$ENGINE" ]; then
  if command -v podman >/dev/null 2>&1; then ENGINE=podman;
  elif command -v docker >/dev/null 2>&1; then ENGINE=docker;
  else echo "neither podman nor docker found" >&2; exit 1; fi
fi

mkdir -p results
TOTAL=0; UNIQUE=0; DUPS=0; BAD=0; PASS=false
SEGMENTS=(); KILLS=()

cleanup() {
  for n in $NAMES; do "$ENGINE" rm -f "$n" >/dev/null 2>&1 || true; done
  "$ENGINE" network rm "$NET" >/dev/null 2>&1 || true
  "$ENGINE" volume rm "$VOL" >/dev/null 2>&1 || true
  rm -rf "$WORK"
}
trap cleanup EXIT

step() { echo "==> $*"; }

wait_lines() {
  local file="$1" at_least="$2" tries=0 n=0
  while [ $tries -lt 900 ]; do
    if [ -f "$file" ]; then
      n="$(wc -l < "$file" | tr -d ' ')"
      [ "$n" -ge "$at_least" ] && { echo "$n"; return 0; }
    fi
    tries=$((tries+1)); sleep 0.2
  done
  echo "$n"; return 1
}

start_server() {
  "$ENGINE" run -d --name alloc-server --network "$NET" \
    -v "${VOL}:/store" "$IMG" alloc_server /store/alloc.bin 0.0.0.0:8787 >/dev/null
  local i
  for i in $(seq 1 60); do
    if "$ENGINE" logs alloc-server 2>&1 | grep -q listening; then return 0; fi
    sleep 0.5
  done
  return 1
}

CLIENT_PID=""
start_client() {
  local name="$1" node="$2" count="$3" out="$4"
  "$ENGINE" run --rm --name "$name" --network "$NET" "$IMG" \
    alloc_client "http://alloc-server:8787" "$node" "$count" \
    > "$out" 2> "$out.err" &
  CLIENT_PID=$!
}

kill_container() {
  local name="$1" i left
  "$ENGINE" kill "$name" >/dev/null 2>&1 || true
  KILLS+=("SIGKILL $name")
  for i in $(seq 1 30); do
    left="$("$ENGINE" ps -q --filter "name=$name" 2>/dev/null || true)"
    [ -z "$left" ] && break
    sleep 0.333
  done
  "$ENGINE" rm -f "$name" >/dev/null 2>&1 || true
}

seg() { SEGMENTS+=("$1|$2|$3|$4"); }

lines_of() { wc -l < "$1" | tr -d ' '; }

step "engine=$ENGINE cleanup stale"
for n in $NAMES; do "$ENGINE" rm -f "$n" >/dev/null 2>&1 || true; done
"$ENGINE" network rm "$NET" >/dev/null 2>&1 || true
"$ENGINE" volume rm "$VOL" >/dev/null 2>&1 || true

step "build image"
"$ENGINE" build -t "$IMG" -f scripts/multi-host/Containerfile . > "$WORK/build.log" 2>&1 \
  || { tail -20 "$WORK/build.log"; echo "image build failed" >&2; exit 1; }

step "network + store volume + server"
"$ENGINE" network create "$NET" >/dev/null
"$ENGINE" volume create "$VOL" >/dev/null
start_server || { echo "server did not come up" >&2; exit 1; }
step "  server up"

A1="$WORK/a1.txt"; A2="$WORK/a2.txt"; B1="$WORK/b1.txt"; B2="$WORK/b2.txt"; C1="$WORK/c1.txt"

step "clients A+B streaming (segment 1)"
start_client client-a1 node-a 100000 "$A1"; PA1=$CLIENT_PID
start_client client-b1 node-b 100000 "$B1"; PB1=$CLIENT_PID

NA=$(wait_lines "$A1" 4000) || { echo "client A stalled at $NA" >&2; exit 1; }
step "  A emitted $NA ids; SIGKILL client-a1"
kill_container client-a1
wait "$PA1" 2>/dev/null || true
seg client-a1 node-a "$NA" "killed mid-stream"

start_client client-a2 node-a 8000 "$A2"; PA2=$CLIENT_PID
step "  A restarted (segment 2, same node id)"

NB=$(wait_lines "$B1" 6000) || { echo "client B stalled at $NB" >&2; exit 1; }
step "  B emitted $NB ids; SIGKILL client-b1"
kill_container client-b1
wait "$PB1" 2>/dev/null || true
seg client-b1 node-b "$NB" "killed mid-stream"

start_client client-b2 node-b 8000 "$B2"; PB2=$CLIENT_PID
step "  B restarted (segment 2, same node id)"

wait "$PA2" || { echo "client A segment 2 failed" >&2; exit 1; }
wait "$PB2" || { echo "client B segment 2 failed" >&2; exit 1; }
seg client-a2 node-a "$(lines_of "$A2")" "completed"
seg client-b2 node-b "$(lines_of "$B2")" "completed"
step "  A+B segment 2 completed"

step "SIGKILL server, restart against same store volume"
kill_container alloc-server
start_server || { echo "server restart failed" >&2; exit 1; }
KILLS+=("SIGKILL alloc-server (restarted on same volume)")

start_client client-c1 node-c 4000 "$C1"; PC1=$CLIENT_PID
wait "$PC1" || { echo "client C failed" >&2; exit 1; }
seg client-c1 node-c "$(lines_of "$C1")" "completed after server restart"
step "  C completed after server crash+restart"

step "verify global uniqueness + v8 format"
ALL="$WORK/all.txt"
cat "$A1" "$A2" "$B1" "$B2" "$C1" | tr -d '\r' | sed 's/^ *//;s/ *$//' | grep -v '^$' > "$ALL" || true
TOTAL="$(wc -l < "$ALL" | tr -d ' ')"
UNIQUE="$(sort -u "$ALL" | wc -l | tr -d ' ')"
DUPS="$(sort "$ALL" | uniq -d | wc -l | tr -d ' ')"
BAD="$(grep -cvE '^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$' "$ALL" || true)"
if [ "$DUPS" -eq 0 ] && [ "$BAD" -eq 0 ] && [ "$TOTAL" -gt 20000 ]; then PASS=true; fi
step "  total=$TOTAL unique=$UNIQUE duplicates=$DUPS bad_format=$BAD pass=$PASS"

{
  echo "{"
  echo "  \"test\": \"multi-host allocator chaos ($ENGINE containers, linux)\","
  echo "  \"image\": \"$IMG\","
  echo "  \"network\": \"$NET\","
  echo "  \"store\": \"volume $VOL (server container only; clients reach it via HTTP)\","
  echo "  \"segments\": ["
  for i in "${!SEGMENTS[@]}"; do
    IFS='|' read -r host node lines outcome <<< "${SEGMENTS[$i]}"
    comma=","; [ $i -eq $((${#SEGMENTS[@]}-1)) ] && comma=""
    echo "    {\"host\": \"$host\", \"node\": \"$node\", \"lines\": $lines, \"outcome\": \"$outcome\"}$comma"
  done
  echo "  ],"
  echo "  \"kills\": ["
  for i in "${!KILLS[@]}"; do
    comma=","; [ $i -eq $((${#KILLS[@]}-1)) ] && comma=""
    echo "    \"${KILLS[$i]}\"$comma"
  done
  echo "  ],"
  echo "  \"total_ids\": $TOTAL,"
  echo "  \"unique_ids\": $UNIQUE,"
  echo "  \"duplicates\": $DUPS,"
  echo "  \"all_v8\": $([ "$BAD" -eq 0 ] && echo true || echo false),"
  echo "  \"pass\": $PASS"
  echo "}"
} > "$RESULT"

if [ "$PASS" = true ]; then
  echo "MULTI-HOST ALLOCATOR TEST (Linux) PASS"
else
  echo "MULTI-HOST ALLOCATOR TEST (Linux) FAIL" >&2
  exit 1
fi