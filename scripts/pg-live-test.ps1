# Live PostgreSQL test for the SQL-only GenoID extension.
# Starts a throwaway server under %TEMP%, applies results/pg-extension.sql,
# asserts extraction, partition pruning, and row counts, then stops it.
param([switch]$Native)
$ErrorActionPreference = "Stop"
$pgbin = "C:\Program Files\PostgreSQL\18\bin"
$root = Join-Path $env:TEMP "genoid-pg-live"
$data = Join-Path $root "data"
$logLines = @()

function Step([string]$text) {
    $script:logLines += $text
    Write-Output $text
}

if (Test-Path $root) { Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Path $root | Out-Null

$port = 55432
if (Get-NetTCPConnection -LocalPort $port -ErrorAction SilentlyContinue) { $port = 55433 }

Step "==> initdb $port"
& "$pgbin\initdb.exe" -D $data -A trust -U postgres --encoding=UTF8 --locale=C *> $null
if ($LASTEXITCODE -ne 0) { throw "initdb failed" }

Step "==> postgres start"
$pgArgs = '-D "' + $data + '" -p ' + $port + ' -c listen_addresses=127.0.0.1'
$pg = Start-Process -FilePath "$pgbin\postgres.exe" -ArgumentList $pgArgs -WindowStyle Hidden -PassThru -RedirectStandardOutput "$root\stdout.log" -RedirectStandardError "$root\stderr.log"

$ready = $false
for ($i = 0; $i -lt 120; $i++) {
    & "$pgbin\pg_isready.exe" -h 127.0.0.1 -p $port -U postgres *> $null
    if ($LASTEXITCODE -eq 0) { $ready = $true; break }
    Start-Sleep -Milliseconds 250
}
if (-not $ready) { throw "server did not become ready" }

function Q([string]$sql) {
    $out = & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_test -t -A -v ON_ERROR_STOP=1 -c $sql
    if ($LASTEXITCODE -ne 0) { throw "psql failed: $sql" }
    return $out
}

try {
    & "$pgbin\createdb.exe" -h 127.0.0.1 -p $port -U postgres genoid_test
    if ($LASTEXITCODE -ne 0) { throw "createdb failed" }

    Step "==> apply results/pg-extension.sql"
    & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_test -v ON_ERROR_STOP=1 -f "results/pg-extension.sql" *> $null
    if ($LASTEXITCODE -ne 0) { throw "extension SQL failed" }

    if ($Native) {
        Step "==> build and load native accelerator"
        $nativeDir = Join-Path $root "native"
        & powershell -NoProfile -ExecutionPolicy Bypass -File native/build.ps1 -OutDir $nativeDir *> $null
        if ($LASTEXITCODE -ne 0) { throw "native build failed" }
        & cargo run -q -p genoid-export -- --pg-native-out="$root/native.sql" *> $null
        if ($LASTEXITCODE -ne 0) { throw "native sql generation failed" }
        $libPath = ($nativeDir -replace '\\', '/')
        $alter = "ALTER DATABASE genoid_test SET dynamic_library_path = '" + $libPath + ';$libdir' + "';"
        & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_test -v ON_ERROR_STOP=1 -c $alter *> $null
        if ($LASTEXITCODE -ne 0) { throw "alter database failed" }
        & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_test -v ON_ERROR_STOP=1 -f "$root/native.sql" *> $null
        if ($LASTEXITCODE -ne 0) { throw "native sql failed" }
    }

    $count = [int](Q "SELECT count(*) FROM events;")
    Step "  rows: $count"
    if ($count -ne 200) { throw "expected 200 rows, got $count" }

    $v8 = ([string](Q "SELECT genoid.is_v8(id) FROM events LIMIT 1;")).Trim()
    Step "  is_v8: $v8"
    if ($v8 -ne "t") { throw "is_v8 failed: $v8" }

    $shard = [int](Q "SELECT genoid.dbkey_shard(id)::int FROM events LIMIT 1;")
    Step "  shard: $shard"
    if ($shard -lt 1 -or $shard -gt 5) { throw "shard out of range: $shard" }

    $p3 = [int](Q "SELECT count(*) FROM events_p3;")
    $f3 = [int](Q "SELECT count(*) FROM events WHERE genoid.dbkey_shard(id) = 3;")
    Step "  shard=3 partition=$p3 filter=$f3"
    if ($p3 -ne $f3) { throw "partition/filter mismatch" }

    $sum = 0
    foreach ($p in 1..5) {
        $n = [int](Q "SELECT count(*) FROM events_p$p;")
        $sum += $n
        Step "  events_p$p rows: $n"
    }
    if ($sum -ne 200) { throw "partition sum $sum" }

    $plan = (Q "EXPLAIN (COSTS OFF) SELECT * FROM events WHERE genoid.dbkey_shard(id) = 3;") -join [Environment]::NewLine
    Step "==> EXPLAIN"
    Step $plan
    if ($plan -notmatch "events_p3") { throw "plan does not name events_p3" }
    if ($plan -match "events_p1|events_p2|events_p4|events_p5") {
        throw "plan scans other partitions"
    }

    Step "PG LIVE TEST PASS (port $port, 200 rows, 5 partitions, pruning)"
    $logLines | Set-Content -Path "results/pg-live-test.txt" -Encoding utf8
}
catch {
    $logLines += "PG LIVE TEST FAIL: $_"
    $logLines | Set-Content -Path "results/pg-live-test.txt" -Encoding utf8
    throw
}
finally {
    & taskkill /PID $pg.Id /T /F *> $null
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
