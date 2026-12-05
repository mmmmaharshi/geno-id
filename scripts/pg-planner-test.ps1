# Live PostgreSQL planner test: expression indexes and expression statistics.
# Starts a throwaway PostgreSQL 18 cluster, loads a non-partitioned dbkey
# table, ANALYZEs it, and asserts the planner uses the generated expression
# index with accurate selectivity (no sequential scan).
param([int]$Rows = 50000)
$ErrorActionPreference = "Stop"
$pgbin = "C:\Program Files\PostgreSQL\18\bin"
$root = Join-Path $env:TEMP "genoid-pg-planner"
$data = Join-Path $root "data"
$logLines = @()

function Step([string]$text) {
    $script:logLines += $text
    Write-Output $text
}

if (Test-Path $root) { Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Path $root -Force | Out-Null

Step "==> generate $Rows fixtures"
& cargo run -q -p genoid-export -- --pg-ddl=dbkey --pg-table=events --pg-fixture=$Rows --pg-out="$root/planner.sql"
if ($LASTEXITCODE -ne 0) { throw "fixture generation failed" }

$port = 55432
if (Get-NetTCPConnection -LocalPort $port -ErrorAction SilentlyContinue) { $port = 55433 }

Step "==> initdb $port"
& "$pgbin\initdb.exe" -D $data -A trust -U postgres --encoding=UTF8 --locale=C *> $null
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
    $out = & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_plan -t -A -v ON_ERROR_STOP=1 -c $sql 2>$null
    if ($LASTEXITCODE -ne 0) { throw "psql failed: $sql" }
    return $out
}

try {
    & "$pgbin\createdb.exe" -h 127.0.0.1 -p $port -U postgres genoid_plan
    if ($LASTEXITCODE -ne 0) { throw "createdb failed" }

    Step "==> apply planner DDL + fixture"
    & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_plan -v ON_ERROR_STOP=1 -f "$root/planner.sql" *> $null
    if ($LASTEXITCODE -ne 0) { throw "planner.sql failed" }

    $count = [int](Q "SELECT count(*) FROM events;")
    Step "  rows: $count"
    if ($count -ne $Rows) { throw "expected $Rows rows, got $count" }

    Q "ANALYZE events;" *> $null

    $idx = [int](Q "SELECT count(*) FROM pg_indexes WHERE tablename = 'events' AND indexname = 'events_shard_idx';")
    Step "  shard index present: $idx"
    if ($idx -ne 1) { throw "events_shard_idx missing" }

    $stats = [int](Q "SELECT count(*) FROM pg_statistic_ext WHERE stxrelid = 'events'::regclass;")
    Step "  expression statistics objects: $stats"
    if ($stats -lt 1) { throw "expression statistics missing" }

    $actual = [int](Q "SELECT count(*) FROM events WHERE genoid.dbkey_shard(id) = 3;")
    $plan = (Q "EXPLAIN (ANALYZE, COSTS OFF) SELECT * FROM events WHERE genoid.dbkey_shard(id) = 3;") -join [Environment]::NewLine
    Step "==> EXPLAIN"
    Step $plan
    if ($plan -match "Seq Scan") { throw "planner chose a sequential scan" }
    if ($plan -notmatch "events_shard_idx") { throw "plan does not use events_shard_idx" }
    if ($plan -notmatch "Index") { throw "plan is not an index scan" }

    $est = $null
    if ($plan -match "rows=(\d+)") { $est = [int]$matches[1] }
    Step "  estimated rows: $est, actual: $actual"
    if ($null -ne $est -and $actual -gt 0) {
        $ratio = [Math]::Abs($est - $actual) / $actual
        Step ("  selectivity error: {0:P1}" -f $ratio)
        if ($ratio -gt 0.5) { throw "selectivity estimate off by more than 50%" }
    }

    Step "PG PLANNER TEST PASS (port $port, $Rows rows, index + statistics)"
    $logLines | Set-Content -Path "results/pg-planner-test.txt" -Encoding utf8
}
catch {
    $logLines += "PG PLANNER TEST FAIL: $_"
    $logLines | Set-Content -Path "results/pg-planner-test.txt" -Encoding utf8
    throw
}
finally {
    try { & taskkill /PID $pg.Id /T /F *> $null } catch { }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}