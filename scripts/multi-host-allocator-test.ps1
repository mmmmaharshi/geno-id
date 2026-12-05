# Multi-host allocator evidence: the HTTP counter allocator (server
# container with the durable FileStore on a shared volume) and two
# independent client containers on an isolated network. Clients are
# SIGKILLed mid-stream and restarted; the server is killed and restarted
# against the same store volume. Asserts global uniqueness of every ID
# emitted across all segments and hosts.
$ErrorActionPreference = "Stop"
$work = Join-Path $env:TEMP ("genoid-mh-" + $PID)
New-Item -ItemType Directory -Path $work -Force | Out-Null
$network = "genoid-mh-net"
$volume = "genoid-mh-store"
$image = "genoid-alloc:test"
$names = @("alloc-server", "client-a1", "client-a2", "client-b1", "client-b2", "client-c1")
$result = [ordered]@{
    test        = "multi-host allocator chaos (podman containers)"
    image       = $image
    network     = $network
    store       = "volume $volume (server container only; clients reach it via HTTP)"
    segments    = @()
    kills       = @()
    total_ids   = 0
    unique_ids  = 0
    duplicates  = 0
    all_v8      = $false
    pass        = $false
}
$ErrorActionPreference = 'Continue'
function Run-C([string[]]$a) { & podman @a 2>&1 }
$ErrorActionPreference = 'Stop'

function Step([string]$text) { Write-Output $text }

function Wait-Lines([string]$path, [int]$atLeast, [int]$timeoutSec = 180) {
    $deadline = (Get-Date).AddSeconds($timeoutSec)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path $path) {
            $n = (Get-Content $path -ErrorAction SilentlyContinue | Measure-Object -Line).Lines
            if ($n -ge $atLeast) { return $n }
        }
        Start-Sleep -Milliseconds 200
    }
    return 0
}

function Start-ScanClient([string]$name, [string]$node, [int]$count, [string]$out) {
    $err = "$out.err"
    $p = Start-Process podman -ArgumentList @(
        "run", "--rm", "--name", $name, "--network", $network, $image,
        "alloc_client", "http://alloc-server:8787", $node, "$count"
    ) -RedirectStandardOutput $out -RedirectStandardError $err -PassThru
    return $p
}

function Kill-Container([string]$name) {
    Run-C @("kill", $name) | Out-Null
    $ErrorActionPreference = 'Continue'
    $result.kills += "SIGKILL $name"
    $ErrorActionPreference = 'Stop'
    for ($i = 0; $i -lt 30; $i++) {
        $left = (& podman ps -q --filter "name=$name" 2>$null)
        if (-not $left) { break }
        Start-Sleep -Milliseconds 333
    }
    $ErrorActionPreference = 'Continue'
    Run-C @("rm", "-f", $name) | Out-Null
    $ErrorActionPreference = 'Stop'
}

function Start-Server {
    Run-C @("run", "-d", "--name", "alloc-server", "--network", $network,
             "-v", "${volume}:/store", $image,
             "alloc_server", "/store/alloc.bin", "0.0.0.0:8787") | Out-Null
    for ($i = 0; $i -lt 60; $i++) {
        $ErrorActionPreference = 'Continue'
        $logs = (& podman logs alloc-server 2>&1)
        $ErrorActionPreference = 'Stop'
        $logs = ($logs) -join "\n" -join "`n"
        if ($logs -match "listening") { return }
        Start-Sleep -Milliseconds 500
    }
    throw "allocator server did not come up"
}

try {
    Step "==> cleanup stale containers/network/volume"
    $ErrorActionPreference = 'Continue'
    foreach ($n in $names) { Run-C @("rm", "-f", $n) | Out-Null }
    Run-C @("network", "rm", $network) | Out-Null
    Run-C @("volume", "rm", $volume) | Out-Null
    $ErrorActionPreference = 'Stop'

    Step "==> build image"
    & podman build -t $image -f scripts/multi-host/Containerfile . 2>&1 | Select-Object -Last 3
    if ($LASTEXITCODE -ne 0) { throw "image build failed" }

    Step "==> network + store volume + server"
    Run-C @("network", "create", $network) | Out-Null
    Run-C @("volume", "create", $volume) | Out-Null
    Start-Server
    Step "  server up"

    $a1 = Join-Path $work "a1.txt"; $a2 = Join-Path $work "a2.txt"
    $b1 = Join-Path $work "b1.txt"; $b2 = Join-Path $work "b2.txt"
    $c1 = Join-Path $work "c1.txt"

    Step "==> clients A+B streaming (segment 1)"
    $pa1 = Start-ScanClient "client-a1" "node-a" 100000 $a1
    $pb1 = Start-ScanClient "client-b1" "node-b" 100000 $b1

    $na = Wait-Lines $a1 4000
    if ($na -lt 4000) { throw "client A stalled at $na lines" }
    Step "  A emitted $na ids; SIGKILL client-a1"
    Kill-Container "client-a1"
    $result.segments += [ordered]@{ host = "client-a1"; node = "node-a"; lines = $na; outcome = "killed mid-stream" }

    $pa2 = Start-ScanClient "client-a2" "node-a" 8000 $a2
    Step "  A restarted (segment 2, same node id)"

    $nb = Wait-Lines $b1 6000
    if ($nb -lt 6000) { throw "client B stalled at $nb lines" }
    Step "  B emitted $nb ids; SIGKILL client-b1"
    Kill-Container "client-b1"
    $result.segments += [ordered]@{ host = "client-b1"; node = "node-b"; lines = $nb; outcome = "killed mid-stream" }

    $pb2 = Start-ScanClient "client-b2" "node-b" 8000 $b2
    Step "  B restarted (segment 2, same node id)"

    if (-not $pa2.WaitForExit(180000)) { throw "client A segment 2 did not finish" }
    if (-not $pb2.WaitForExit(180000)) { throw "client B segment 2 did not finish" }
    $result.segments += [ordered]@{ host = "client-a2"; node = "node-a"; lines = (Get-Content $a2 | Measure-Object -Line).Lines; outcome = "completed" }
    $result.segments += [ordered]@{ host = "client-b2"; node = "node-b"; lines = (Get-Content $b2 | Measure-Object -Line).Lines; outcome = "completed" }
    Step "  A+B segment 2 completed"

    Step "==> SIGKILL server, restart against same store volume"
    Kill-Container "alloc-server"
    Start-Server
    $result.kills += "SIGKILL alloc-server (restarted on same volume)"

    $pc1 = Start-ScanClient "client-c1" "node-c" 4000 $c1
    if (-not $pc1.WaitForExit(180000)) { throw "client C did not finish" }
    $result.segments += [ordered]@{ host = "client-c1"; node = "node-c"; lines = (Get-Content $c1 | Measure-Object -Line).Lines; outcome = "completed after server restart" }
    Step "  C completed after server crash+restart"

    Step "==> verify global uniqueness + v8 format"
    $seen = [System.Collections.Generic.HashSet[string]]::new()
    $dups = 0; $total = 0; $badFormat = 0
    $v8re = '^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
    foreach ($f in @($a1, $a2, $b1, $b2, $c1)) {
        foreach ($line in (Get-Content $f)) {
            $id = $line.Trim().ToLowerInvariant()
            if (-not $id) { continue }
            $total++
            if ($id -notmatch $v8re) { $badFormat++ }
            if (-not $seen.Add($id)) { $dups++ }
        }
    }
    $result.total_ids = $total
    $result.unique_ids = $seen.Count
    $result.duplicates = $dups
    $result.all_v8 = ($badFormat -eq 0)
    $result.pass = ($dups -eq 0 -and $badFormat -eq 0 -and $total -gt 20000)
    Step "  total=$total unique=$($seen.Count) duplicates=$dups bad_format=$badFormat pass=$($result.pass)"
    if (-not $result.pass) { throw "verification failed" }

    Step "MULTI-HOST ALLOCATOR TEST PASS"
}
catch {
    $result.error = "$_"
    Step "MULTI-HOST ALLOCATOR TEST FAIL: $_"
    $result | ConvertTo-Json | Set-Content results/multi-host-allocator.json -Encoding utf8
    throw
}
finally {
    foreach ($n in $names) { & podman rm -f $n *> $null }
    & podman network rm $network *> $null
    & podman volume rm $volume *> $null
    if ($result.pass) {
        $result | ConvertTo-Json | Set-Content results/multi-host-allocator.json -Encoding utf8
    }
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}