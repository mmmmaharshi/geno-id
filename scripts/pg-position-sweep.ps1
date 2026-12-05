# PostgreSQL position sweep: shard-first vs shard at bit 52 vs shard at bit 56.
# Starts a throwaway PostgreSQL 18 cluster, loads three seeded tables, measures
# point lookups and range scans, fits the position coefficients, and writes
# results/cost-model-pg.json.
param([int]$Rows = 100000)
$ErrorActionPreference = "Stop"
$repo = (Get-Location).Path
$pgbin = "C:\Program Files\PostgreSQL\18\bin"
$root = Join-Path $env:TEMP "genoid-pg-sweep"
$data = Join-Path $root "data"
$sweep = Join-Path $root "sweep"
$logLines = @()

function Step([string]$text) {
    $script:logLines += $text
    Write-Output $text
}

if (Test-Path $root) { Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Path $root -Force | Out-Null

Step "==> generate $Rows fixtures"
& cargo run -q -p genoid-export -- --pg-sweep-dir=$sweep --rows=$Rows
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
    $out = & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_sweep -t -A -v ON_ERROR_STOP=1 -c $sql 2>$null
    if ($LASTEXITCODE -ne 0) { throw "psql failed: $sql" }
    return $out
}

function ExplainMs([string]$sql) {
    $out = Q "EXPLAIN (ANALYZE, FORMAT JSON) $sql"
    $obj = ($out -join [Environment]::NewLine) | ConvertFrom-Json
    return [double]$obj[0].Plan.'Actual Total Time'
}

try {
    & "$pgbin\createdb.exe" -h 127.0.0.1 -p $port -U postgres genoid_sweep
    if ($LASTEXITCODE -ne 0) { throw "createdb failed" }

    Step "==> apply sweep schema"
    & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_sweep -v ON_ERROR_STOP=1 -f "$sweep\sweep.sql" *> $null
    if ($LASTEXITCODE -ne 0) { throw "sweep.sql failed" }

    $arms = [ordered]@{}
    $names = @("shard_first", "shard_52", "shard_56")
    $starts = @{ "shard_first" = 0; "shard_52" = 52; "shard_56" = 56 }

    foreach ($name in $names) {
        $csv = "$sweep/$name.csv"
        Step "==> load $name"
        $t0 = Get-Date
        & "$pgbin\psql.exe" -h 127.0.0.1 -p $port -U postgres -d genoid_sweep -v ON_ERROR_STOP=1 -c "\copy sweep_$name(id) FROM '$csv' WITH (FORMAT csv)" *> $null
        if ($LASTEXITCODE -ne 0) { throw "copy $name failed" }
        $insertSeconds = ((Get-Date) - $t0).TotalSeconds
        $insertRowsPerSec = $Rows / $insertSeconds
        Q "ANALYZE sweep_$name;" *> $null

        Q "DROP TABLE IF EXISTS sample_ids; CREATE TABLE sample_ids AS SELECT id FROM sweep_$name ORDER BY random() LIMIT 1000; ANALYZE sample_ids;" *> $null
        $pointTotal = ExplainMs "SELECT count(*) FROM sample_ids s JOIN sweep_$name t ON t.id = s.id;"
        $pointUs = $pointTotal

        Q "DROP TABLE IF EXISTS sample_shards; CREATE TABLE sample_shards (v int); INSERT INTO sample_shards VALUES (0),(1),(2),(3),(4);" *> $null
        if ($name -eq "shard_first") {
            $rangeSql = "SELECT count(*) FROM sample_shards s, LATERAL (SELECT 1 FROM sweep_$name t WHERE t.id >= genoid.prefix_uuid(s.v) AND t.id < genoid.prefix_uuid(s.v + 1)) q;"
        } else {
            $start = $starts[$name]
            $rangeSql = "SELECT count(*) FROM sample_shards s WHERE EXISTS (SELECT 1 FROM sweep_$name t WHERE genoid.bits(t.id, $start, 8) = s.v);"
        }
        $rangeTotal = ExplainMs $rangeSql
        $rangeMs = $rangeTotal / 5.0

        $arms[$name] = [ordered]@{
            pointUs = $pointUs
            rangeMs = $rangeMs
            insertRowsPerSec = $insertRowsPerSec
            shardStart = $starts[$name]
        }
        Step ("  {0}: point {1:N2} us, range {2:N2} ms, insert {3:N0} rows/s" -f $name, $pointUs, $rangeMs, $insertRowsPerSec)
    }

    $first = $arms["shard_first"]
    $a52 = $arms["shard_52"]
    $a56 = $arms["shard_56"]
    $fit = [ordered]@{
        pointPrefixUs = $first.pointUs
        pointAt52Us = $a52.pointUs
        pointSlopeUsPerBit = [Math]::Max(0.0, ($a56.pointUs - $a52.pointUs) / 4.0)
        rangePrefixMs = $first.rangeMs
        rangeAt52Ms = $a52.rangeMs
        rangeSlopeMsPerBit = [Math]::Max(0.0, ($a56.rangeMs - $a52.rangeMs) / 4.0)
    }
    $report = [ordered]@{
        engine = "PostgreSQL 18.6"
        rows = $Rows
        source = "scripts/pg-position-sweep.ps1"
        arms = $arms
        fit = $fit
    }
    $json = $report | ConvertTo-Json -Depth 8
    [IO.File]::WriteAllText((Join-Path $repo "results/cost-model-pg.json"), $json)
    Step ("==> fit: point {0:N2} us -> {1:N2} us (+{2:N2}/bit), range {3:N2} ms -> {4:N2} ms (+{5:N2}/bit)" -f $fit.pointPrefixUs, $fit.pointAt52Us, $fit.pointSlopeUsPerBit, $fit.rangePrefixMs, $fit.rangeAt52Ms, $fit.rangeSlopeMsPerBit)
    Step "PG POSITION SWEEP PASS"
    $logLines | Set-Content -Path "results/pg-position-sweep.txt" -Encoding utf8
}
catch {
    $logLines += "PG POSITION SWEEP FAIL: $_"
    $logLines | Set-Content -Path "results/pg-position-sweep.txt" -Encoding utf8
    throw
}
finally {
    try { & taskkill /PID $pg.Id /T /F *> $null } catch { }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
