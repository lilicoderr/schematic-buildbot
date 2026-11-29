# Start the team coordinator and N bots on the practice server (127.0.0.1:25569 only).
# Usage: .\scripts\team.ps1 -Names Alice,Bob,Carol [-CoordPort 40100] [-Minutes 30]
#          [-Want oak_log=16] [-GatherArea 0,0,60,60] [-Plan blueprint.schem] [-Build 0,64,0] [-Gather 0,64,0]
# Stop everything with Ctrl+C or by closing the window. Never uses ports 25565 / 25575.
param(
    [Parameter(Mandatory = $true)][string[]]$Names,
    [int]$CoordPort = 40100,
    [int]$Minutes = 30,
    [string[]]$Want = @(),
    [string]$GatherArea = "",
    [string]$Plan = "",
    [string]$Build = "",
    [string]$Gather = "0,64,0"
)
$ErrorActionPreference = "Stop"
if ($CoordPort -in 25565, 25575) { throw "port $CoordPort belongs to the game server" }
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
cargo build -p mc-bot --release --examples
$bin = Join-Path $root "target\release\examples"

$coordArgs = @("$CoordPort", "--gather", "$Gather`:logs")
if ($Build) { $coordArgs += @("--build", "$Build`:house") }
foreach ($w in $Want) { $coordArgs += @("--need", $w) }
$procs = @()
$procs += Start-Process "$bin\team_coordinator.exe" -ArgumentList $coordArgs -PassThru -NoNewWindow
Start-Sleep -Seconds 1
$id = 0
foreach ($n in $Names) {
    $id++
    $a = @("127.0.0.1:25569", "$CoordPort", $n, "--id", "$id", "--minutes", "$Minutes")
    foreach ($w in $Want) { $a += @("--want", $w) }
    if ($GatherArea) { $a += @("--gather-area", $GatherArea) }
    if ($Plan) { $a += @("--plan", $Plan) }
    $p = Start-Process "$bin\team_bot.exe" -ArgumentList $a -PassThru -NoNewWindow
    try { $p.PriorityClass = "BelowNormal" } catch {}
    $procs += $p
    Start-Sleep -Milliseconds 500
}
try { Wait-Process -Id ($procs | ForEach-Object Id) } finally {
    $procs | Where-Object { -not $_.HasExited } | Stop-Process -Force
}
