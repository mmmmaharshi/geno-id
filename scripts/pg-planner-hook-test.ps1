# Live PostgreSQL planner-hook test: genoid.bits prefix predicates are
# rewritten to primary-key ranges by the native planner hook.
# Starts a throwaway PostgreSQL 18 cluster with a plain PK table (no
# expression indexes), loads 50k fixture rows, and asserts:
#   rewrite off -> Seq Scan; rewrite on -> PK Index Scan; counts equal.
param([int]$Rows = 50000)
$ErrorActionPreference = "Stop"
$pgbin = "C:\Program Files\PostgreSQL\18\bin"
$root = Join-Path $env:TEMP ("genoid-pg-hook-" + $PID)
$data = Join-Path $root "data"
$logLines = @()

function Step([string]$text) {
    $script:logLines += $text
    Write-Output $text
}

if (Test-Path $root) { Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Path $root -Force | Out-Null

Step "==> generate $Rows fixtures"
& cargo run -q -p genoid-export -- --pg-ddl=dbkey --pg-table=events --pg-fixture=$Rows --pg-out="$root/hook.sql"
if ($LASTEXITCODE -ne 0) { throw "fixture generation failed" }

Step "==> build native accelerator"
$nativeDir = Join-Path $root "native"
& powershell -NoProfile -ExecutionPolicy Bypass -File native/build.ps1 -OutDir $nativeDir *> $null
if ($LASTEXITCODE -ne 0) { throw "native build failed" }
$dllPath = ((Join-Path $nativeDir "genoid_native.dll") -replace '\\', '/')

$port = 55434 + ($PID % 400)
if (Get-NetTCPConnection -LocalPort $port -ErrorAction SilentlyContinue) { $port += 401 }

Step "==> initdb $port"
$ErrorActionPreference = 'Continue'
& "$pgbin\initdb.exe" -D $data -A trust -U postgres --encoding=UTF8 --locale=C *> $null
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE -ne 0) { throw "initdb failed" }

Step "==> postgres start"
$pgArgs = '-D "' + $data + '" -p ' + $port + ' -c listen_addresses=127.0.0.1 -c client_min_messages=warning'
$pg = Start-Process -FilePath "$pgbin\postgres.exe" -ArgumentList $pgArgs -WindowStyle Hidden -PassThru -RedirectStandardOutput "$root\stdout.log" -RedirectStandardError "$root\stderr.log"
$ready = $false
for ($i = 0; $i -lt 120; $i++) {
    & "$pgbin\pg_isready.exe" -h 127.0.0.1 -p $port -U postgres *> $null
    if ($LASTEXITCODE -eq 0) { $ready = $true; break }
    Start-Sleep -Milliseconds 250
}
if (-not $ready) { throw "server did not become ready" }

function Q([string]$sql) {
    $ErrorActionPreference = 'Continue'
    $out = & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_hook -t -A -v ON_ERROR_STOP=1 -c $sql 2>$null
    if ($LASTEXITCODE -ne 0) { throw "psql failed: $sql" }
    return $out
}

function Session([string]$sqlInside) {
    $f = Join-Path $root "session.sql"
    $sqlInside | Set-Content -Path $f -Encoding utf8
    $ErrorActionPreference = 'Continue'
    $out = & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_hook -t -A -v ON_ERROR_STOP=1 -f $f 2>$null
    if ($LASTEXITCODE -ne 0) { throw "session failed" }
    return ($out -join [Environment]::NewLine)
}

try {
    & "$pgbin\createdb.exe" -h 127.0.0.1 -p $port -U postgres genoid_hook
    if ($LASTEXITCODE -ne 0) { throw "createdb failed" }

    Step "==> apply DDL + fixture, flatten to PK table"
    & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_hook -v ON_ERROR_STOP=1 -f "$root/hook.sql" *> $null
    if ($LASTEXITCODE -ne 0) { throw "hook.sql failed" }
    Q "CREATE TABLE events_flat (id uuid PRIMARY KEY, payload bytea);" *> $null
    Q "DROP TABLE events;" *> $null
    Q "INSERT INTO events_flat SELECT (lpad(to_hex(1700000000000 + i), 12, '0') || '8' || lpad(to_hex(i & 4095), 3, '0') || '8' || lpad(to_hex((i * 2654435761) % 1152921504606846976), 15, '0'))::uuid, NULL FROM generate_series(0, $Rows - 1) AS i;" *> $null
    Q "ANALYZE events_flat;" *> $null

    $count = [int](Q "SELECT count(*) FROM events_flat;")
    Step "  rows: $count"
    if ($count -ne $Rows) { throw "expected $Rows rows, got $count" }

    $ts = Q "SELECT genoid.bits(id, 0, 48) FROM events_flat ORDER BY id LIMIT 1;"
    $expected = [int64](Q "SELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) = $ts;")
    Step "  timestamp prefix: $ts, matching rows: $expected"

    $plain = (Q "EXPLAIN (COSTS OFF) SELECT * FROM events_flat WHERE genoid.bits(id, 0, 48) = $ts;") -join [Environment]::NewLine
    Step "==> EXPLAIN without extension (expect Seq Scan)"
    Step $plain
    if ($plain -notmatch "Seq Scan") { throw "expected Seq Scan without the hook" }

    $off = Session "LOAD '$dllPath';`nSET genoid.enable_planner_rewrite = off;`nEXPLAIN (COSTS OFF) SELECT * FROM events_flat WHERE genoid.bits(id, 0, 48) = $ts;"
    Step "==> EXPLAIN rewrite off (expect Seq Scan)"
    Step $off
    if ($off -notmatch "Seq Scan") { throw "expected Seq Scan with rewrite off" }

    $on = Session "LOAD '$dllPath';`nEXPLAIN (ANALYZE, COSTS OFF) SELECT * FROM events_flat WHERE genoid.bits(id, 0, 48) = $ts;"
    Step "==> EXPLAIN rewrite on (expect PK Index Scan)"
    Step $on
    if ($on -notmatch "Index Scan") { throw "expected Index Scan with rewrite on" }
    if ($on -notmatch "_pkey") { throw "expected primary-key index" }
    if ($on -notmatch "id >=") { throw "expected PK range lower bound" }
    if ($on -notmatch "id <") { throw "expected PK range upper bound" }

    $gotOn = [int64](((Session "LOAD '$dllPath';`nSELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) = $ts;") -split "`n") | Select-Object -Last 1)
    Step "  count rewrite on: $gotOn (expected $expected)"
    if ($gotOn -ne $expected) { throw "rewrite changed the result set" }

    $rangeExpected = [int64](Q "SELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) >= $ts;")
    $rangeOn = [int64](((Session "LOAD '$dllPath';`nSELECT count(*) FROM events_flat WHERE genoid.bits(id, 0, 48) >= $ts;") -split "`n") | Select-Object -Last 1)
    Step "  range count rewrite on: $rangeOn (expected $rangeExpected)"
    if ($rangeOn -ne $rangeExpected) { throw "range rewrite changed the result set" }

    Step "PG PLANNER HOOK TEST PASS (port $port, $Rows rows, bits prefix -> PK range)"
    $logLines | Set-Content -Path "results/pg-planner-hook-test.txt" -Encoding utf8
}
catch {
    $logLines += "PG PLANNER HOOK TEST FAIL: $_"
    $srv = Get-Content (Join-Path $root "stderr.log") -ErrorAction SilentlyContinue | Select-Object -Last 400
    if ($srv) { $logLines += "--- server log tail ---"; $logLines += $srv }
    $logLines | Set-Content -Path "results/pg-planner-hook-test.txt" -Encoding utf8
    throw
}
finally {
    try { & taskkill /PID $pg.Id /T /F *> $null } catch { }
    try {
        $owner = (Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction Stop | Select-Object -First 1).OwningProcess
        if ($owner) { & taskkill /PID $owner /T /F *> $null }
    } catch { }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}