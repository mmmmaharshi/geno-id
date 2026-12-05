# Build native/genoid_native.dll with MSVC against the installed PostgreSQL.
param([string]$OutDir = "")
$ErrorActionPreference = "Stop"

$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrEmpty($OutDir)) {
    $OutDir = Join-Path $env:TEMP "genoid-native"
}
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$outDll = Join-Path $OutDir "genoid_native.dll"

$pgBin = "C:\Program Files\PostgreSQL\18\bin"
$pgConfig = Join-Path $pgBin "pg_config.exe"
$incServer = & $pgConfig --includedir-server
$incRoot = & $pgConfig --includedir
$libDir = & $pgConfig --libdir

$vswhere = "C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe"
$vsPath = $null
if (Test-Path $vswhere) {
    $vsPath = & $vswhere -latest -products * -property installationPath
}
if ([string]::IsNullOrEmpty($vsPath)) {
    $vsPath = "C:\Program Files\Microsoft Visual Studio\2022\Community"
}
$vsDevCmd = Join-Path $vsPath "Common7\Tools\VsDevCmd.bat"
$src = Join-Path $repo "native\genoid_native.c"
$shim = Join-Path $repo "native\win32-shim"

$fso = New-Object -ComObject Scripting.FileSystemObject
function ShortFile([string]$p) { return $fso.GetFile($p).ShortPath }
$vsShort = ShortFile $vsDevCmd
$srcShort = ShortFile $src

$bat = Join-Path $OutDir "build.bat"
$lines = @(
    "@echo off",
    "call $vsShort -arch=x64 -host_arch=x64 >nul",
    "cl /nologo /LD /O2 /I$shim /I$incServer/port/win32_msvc /I$incServer /I$incRoot $srcShort /Fe:$outDll /Fo:$OutDir\genoid_native.obj /link /LIBPATH:$libDir postgres.lib"
)
$lines | Set-Content -Path $bat -Encoding ascii
& $bat
if ($LASTEXITCODE -ne 0) { throw "native build failed" }
Write-Output "wrote $outDll"
