#!/usr/bin/env bash
# Live PostgreSQL planner-hook test (Linux): genoid.bits prefix predicates
# are rewritten to primary-key ranges by the native planner hook.
# Starts a throwaway PostgreSQL cluster, loads generated rows into a plain
# PK table (no expression indexes), builds the extension with make, and
# asserts: rewrite off -> Seq Scan; rewrite on -> PK Index Scan; counts equal.
set -euo pipefail

ROWS="${1:-50000}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RESULT="$ROOT/results/pg-planner-hook-test-linux.txt"
TMP="$(mktemp -d)"
DATA="$TMP/data"
PORT=$((55434 + RANDOM % 400))
[ -S "$TMP/.s.PGSQL.$PORT" ] && PORT=$((PORT + 401))

PGBIN="$(pg_config --bindir 2>/dev/null || true)"
if [ -z "$PGBIN" ] || [ ! -x "$PGBIN/psql" ]; then
  PGBIN="$(dirname "$(find /usr/lib/postgresql -name psql -type f 2>/dev/null | sort -V | tail -1)")"
fi
SO="$ROOT/native/genoid_native.so"

mkdir -p "$ROOT/results"
: > "$RESULT"
log() { echo "$*" | tee -a "$RESULT"; }
fail() { log "PG PLANNER HOOK TEST (Linux) FAIL: $*"; cleanup; exit 1; }

AS_PG=""
if [ "$(id -u)" = "0" ]; then
  chown -R postgres "$TMP" 2>/dev/null || true
  AS_PG="su postgres -c"
fi
run_pg() { if [ -n "$AS_PG" ]; then su postgres -c "$1"; else eval "$1"; fi; }

cleanup() {
  run_pg "\"$PGBIN/pg_ctl\" -D \"$DATA\" -m fast stop" >/dev/null 2>&1 || true
  if [ -f "$DATA/postmaster.pid" ]; then
    kill "$(head -1 "$DATA/postmaster.pid")" >/dev/null 2>&1 || true
  fi
  rm -rf "$TMP"
}
trap cleanup EXIT

log "==> rows=$ROWS pgbin=$PGBIN port=$PORT"

log "==> build native accelerator (make -C native)"
make -C "$ROOT/native" with_llvm=no -j2 >>"$RESULT" 2>&1 || fail "make failed (see log)"
[ -f "$SO" ] || fail "genoid_native.so missing after make"
log "  built $SO"

log "==> initdb"
run_pg "\"$PGBIN/initdb\" -D \"$DATA\" -A trust -U postgres --encoding=UTF8 --locale=C" >>"$RESULT" 2>&1 \
  || fail "initdb failed (see log)"

log "==> postgres start"
run_pg "\"$PGBIN/pg_ctl\" -D \"$DATA\" -o \"-p $PORT -k $TMP -c listen_addresses=127.0.0.1 -c client_min_messages=warning\" -l \"$TMP/pg.log\" start" >>"$RESULT" 2>&1 \
  || fail "postgres start failed (see log)"
for _ in $(seq 1 80); do
  "$PGBIN/pg_isready" -h 127.0.0.1 -p "$PORT" -U postgres >/dev/null 2>&1 && break
  sleep 0.25
done
"$PGBIN/pg_isready" -h 127.0.0.1 -p "$PORT" -U postgres >/dev/null 2>&1 || fail "server did not become ready"

PSQL=("$PGBIN/psql" -h 127.0.0.1 -p "$PORT" -U postgres -d genoid_hook -t -A -v ON_ERROR_STOP=1)
Q() { "${PSQL[@]}" -c "$1"; }
SESSION() {
  local f="$TMP/session.sql"
  printf '%s\n' "$1" > "$f"
  "${PSQL[@]}" -f "$f"
}

"$PGBIN/createdb" -h 127.0.0.1 -p "$PORT" -U postgres genoid_hook || fail "createdb failed"

log "==> apply schema + generated rows"
awk '/^CREATE TABLE events \(/{exit} {print}' "$ROOT/results/pg-extension.sql" > "$TMP/schema.sql"
grep -q "CREATE SCHEMA" "$TMP/schema.sql" || fail "schema excerpt missing CREATE SCHEMA"
"${PSQL[@]}" -f "$TMP/schema.sql" >>"$RESULT" 2>&1 || fail "schema apply failed (see log)"
Q "CREATE TABLE events_flat (id uuid PRIMARY KEY, payload bytea);" >/dev/null
Q "INSERT INTO events_flat SELECT (lpad(to_hex(1700000000000 + i), 12, '0') || '8' || lpad(to_hex(i & 4095), 3, '0') || '8' || lpad(to_hex((i * 2654435761) % 1152921504606846976), 15, '0'))::uuid, NULL FROM generate_series(0, $ROWS - 1) AS i;" >/dev/null \
  || fail "row generation failed"
Q "ANALYZE events_flat;" >/dev/null

COUNT="$(Q "SELECT count(*) FROM events_flat;")"
log "  rows: $COUNT"
[ "$COUNT" = "$ROWS" ] || fail "expected $ROWS rows, got $COUNT"

TS="$(Q "SELECT genoid.bits(id, 0, 48) FROM events_flat ORDER BY id LIMIT 1;")"
EXPECTED="$(Q "SELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) = $TS;")"
log "  timestamp prefix: $TS, matching rows: $EXPECTED"

PLAIN="$(Q "EXPLAIN (COSTS OFF) SELECT * FROM events_flat WHERE genoid.bits(id, 0, 48) = $TS;")"
log "==> EXPLAIN without extension (expect Seq Scan)"
log "$PLAIN"
case "$PLAIN" in *"Seq Scan"*) ;; *) fail "expected Seq Scan without the hook";; esac

OFF="$(SESSION "LOAD '$SO';
SET genoid.enable_planner_rewrite = off;
EXPLAIN (COSTS OFF) SELECT * FROM events_flat WHERE genoid.bits(id, 0, 48) = $TS;")"
log "==> EXPLAIN rewrite off (expect Seq Scan)"
log "$OFF"
case "$OFF" in *"Seq Scan"*) ;; *) fail "expected Seq Scan with rewrite off";; esac

ON="$(SESSION "LOAD '$SO';
EXPLAIN (ANALYZE, COSTS OFF) SELECT * FROM events_flat WHERE genoid.bits(id, 0, 48) = $TS;")"
log "==> EXPLAIN rewrite on (expect PK Index Scan)"
log "$ON"
case "$ON" in *"Index Scan"*) ;; *) fail "expected Index Scan with rewrite on";; esac
case "$ON" in *"_pkey"*) ;; *) fail "expected primary-key index";; esac
case "$ON" in *"id >="*) ;; *) fail "expected PK range lower bound";; esac
case "$ON" in *"id <"*) ;; *) fail "expected PK range upper bound";; esac

GOT="$(SESSION "LOAD '$SO';
SELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) = $TS;" | tail -1)"
log "  count rewrite on: $GOT (expected $EXPECTED)"
[ "$GOT" = "$EXPECTED" ] || fail "rewrite changed the result set"

RANGE_EXPECTED="$(Q "SELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) >= $TS;")"
RANGE_ON="$(SESSION "LOAD '$SO';
SELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) >= $TS;" | tail -1)"
log "  range count rewrite on: $RANGE_ON (expected $RANGE_EXPECTED)"
[ "$RANGE_ON" = "$RANGE_EXPECTED" ] || fail "range rewrite changed the result set"

log "PG PLANNER HOOK TEST (Linux) PASS (port $PORT, $ROWS rows, bits prefix -> PK range)"