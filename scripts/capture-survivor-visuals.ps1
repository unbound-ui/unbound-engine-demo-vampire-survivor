#Requires -Version 5.1
<#
.SYNOPSIS
    Control-plane and MCP driven visual capture driver for survivor-demo.
    Launches survivor-demo.exe with --enable-debug-capabilities and --control-plane-http,
    discovers its InstanceManifest, validates GET /commands and POST /mcp, drives scene transitions
    via POST /ext (input.inject) and captures screenshots via GET /screenshot without relying on
    focus stealing, Win32 PrintWindow, or SendKeys, then exits cleanly via app.graceful_exit.
#>
[CmdletBinding()]
param(
    [string]$AppBin = $env:VISUAL_APP_BIN,
    [string]$OutputDir = $env:VISUAL_OUTPUT_DIR,
    [string]$BoardId = $env:VISUAL_BOARD_ID,
    [string]$BoardName = $env:VISUAL_BOARD_NAME,
    [int]$StartupTimeoutMs = 35000,
    [int]$SettleMs = 1500
)

$ErrorActionPreference = "Stop"

if (-not [string]::IsNullOrWhiteSpace($AppBin)) {
    if (Test-Path $AppBin -PathType Container) {
        $candidate = Join-Path $AppBin "game\survivor-demo.exe"
        if (Test-Path $candidate) { $AppBin = $candidate }
        else {
            $candidate2 = Join-Path $AppBin "survivor-demo.exe"
            if (Test-Path $candidate2) { $AppBin = $candidate2 }
        }
    } elseif ((Split-Path -Leaf $AppBin) -ieq "unbound-launcher.exe") {
        $siblingGame = Join-Path (Split-Path -Parent $AppBin) "game\survivor-demo.exe"
        if (Test-Path $siblingGame) { $AppBin = $siblingGame }
    }
}

if ([string]::IsNullOrWhiteSpace($AppBin) -or -not (Test-Path $AppBin)) {
    throw "VISUAL_APP_BIN is missing or does not exist: '$AppBin'"
}
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = ".visual-capture-out"
}
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$RuntimeDir = Join-Path ([System.IO.Path]::GetTempPath()) ("survivor-ctl-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $RuntimeDir | Out-Null

function Invoke-ControlPlaneJson {
    param(
        [string]$BaseUrl,
        [string]$Token,
        [string]$Method,
        [string]$Path,
        [object]$Body = $null
    )
    $headers = @{}
    if (-not [string]::IsNullOrWhiteSpace($Token)) {
        $headers["Authorization"] = "Bearer $Token"
    }
    $uri = "$BaseUrl$Path"
    if ($null -ne $Body) {
        $json = $Body | ConvertTo-Json -Depth 8 -Compress
        return Invoke-RestMethod -Uri $uri -Method $Method -Headers $headers -ContentType "application/json" -Body $json -TimeoutSec 15
    }
    return Invoke-RestMethod -Uri $uri -Method $Method -Headers $headers -TimeoutSec 15
}

function Save-ControlPlaneScreenshot {
    param(
        [string]$BaseUrl,
        [string]$Token,
        [string]$OutPath
    )
    $resp = Invoke-ControlPlaneJson -BaseUrl $BaseUrl -Token $Token -Method "GET" -Path "/screenshot"
    if ([string]::IsNullOrWhiteSpace($resp.base64)) {
        throw "GET /screenshot returned empty base64 payload"
    }
    $bytes = [System.Convert]::FromBase64String($resp.base64)
    [System.IO.File]::WriteAllBytes($OutPath, $bytes)
    return $bytes.Length
}

$Issues = New-Object System.Collections.Generic.List[string]
$Media = New-Object System.Collections.Generic.List[object]
$Steps = New-Object System.Collections.Generic.List[object]

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $AppBin
$psi.Arguments = "--enable-debug-capabilities --control-plane-http"
$psi.WorkingDirectory = Split-Path -Parent $AppBin
$psi.UseShellExecute = $false
$psi.EnvironmentVariables["UNBOUND_RUNTIME_DIR"] = $RuntimeDir
$proc = [System.Diagnostics.Process]::Start($psi)

$baseUrl = $null
$token = $null

try {
    $manifestPath = Join-Path (Join-Path $RuntimeDir "instances") ("survivor-demo-" + $proc.Id + ".json")
    $deadline = (Get-Date).AddMilliseconds($StartupTimeoutMs)
    $manifest = $null
    while ((Get-Date) -lt $deadline) {
        if ($proc.HasExited) {
            throw "survivor-demo exited prematurely with code $($proc.ExitCode)"
        }
        if (Test-Path $manifestPath) {
            try {
                $manifest = Get-Content -Raw -Path $manifestPath | ConvertFrom-Json
                if (-not [string]::IsNullOrWhiteSpace($manifest.addr)) {
                    break
                }
            } catch {}
        }
        Start-Sleep -Milliseconds 200
    }
    if ($null -eq $manifest -or [string]::IsNullOrWhiteSpace($manifest.addr)) {
        throw "Timed out waiting for survivor-demo control-plane manifest at $manifestPath"
    }

    $baseUrl = "http://$($manifest.addr)"
    $token = $manifest.token

    $commandsResp = Invoke-ControlPlaneJson -BaseUrl $baseUrl -Token $token -Method "GET" -Path "/commands"
    $commandEntries = if ($commandsResp -is [System.Array]) {
        $commandsResp
    } elseif ($null -ne $commandsResp.commands) {
        @($commandsResp.commands)
    } else {
        @($commandsResp)
    }
    $commandNames = @($commandEntries | ForEach-Object { $_.name })
    foreach ($requiredCmd in @("app.version", "app.health", "app.capabilities", "app.graceful_exit", "input.inject", "world.state")) {
        if ($commandNames -notcontains $requiredCmd) {
            throw "Required control-plane capability missing from GET /commands: $requiredCmd"
        }
    }

    $mcpHealth = Invoke-ControlPlaneJson -BaseUrl $baseUrl -Token $token -Method "POST" -Path "/mcp" -Body @{
        jsonrpc = "2.0"
        id      = 1
        method  = "tools/call"
        params  = @{
            name      = "app_health"
            arguments = @{}
        }
    }
    if ($null -ne $mcpHealth.error) {
        throw "POST /mcp app_health failed: $($mcpHealth.error.message)"
    }

    Start-Sleep -Milliseconds $SettleMs

    $scenePlan = @(
        @{ name = "title-menu--default"; action = $null },
        @{ name = "combat-hud--default"; action = "start_game" },
        @{ name = "pause-overlay--default"; action = "pause_game" }
    )

    foreach ($scene in $scenePlan) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $stepName = $scene.name
        $outPath = Join-Path $OutputDir "$stepName.png"
        $status = "ok"
        $errMsg = $null
        try {
            if ($null -ne $scene.action) {
                $null = Invoke-ControlPlaneJson -BaseUrl $baseUrl -Token $token -Method "POST" -Path "/ext" -Body @{
                    method = "input.inject"
                    params = @{ action = $scene.action }
                }
                Start-Sleep -Milliseconds $SettleMs
            }
            $sizeBytes = Save-ControlPlaneScreenshot -BaseUrl $baseUrl -Token $token -OutPath $outPath
            if ($sizeBytes -lt 256) {
                $Issues.Add("suspicious-small-frame:$stepName")
            }
            $fi = Get-Item $outPath
            $Media.Add([ordered]@{
                kind       = "image"
                name       = $stepName
                file       = $fi.Name
                size_bytes = [int64]$fi.Length
            })
        } catch {
            $status = "error"
            $errMsg = $_.Exception.Message
            $Issues.Add("step-failed:${stepName}:$errMsg")
        }
        $Steps.Add([ordered]@{
            kind        = "state"
            name        = $stepName
            status      = $status
            error       = $errMsg
            duration_ms = [int64]$sw.ElapsedMilliseconds
            actions     = @()
        })
    }

    if (-not [string]::IsNullOrWhiteSpace($baseUrl)) {
        try {
            $null = Invoke-ControlPlaneJson -BaseUrl $baseUrl -Token $token -Method "POST" -Path "/ext" -Body @{
                method = "app.graceful_exit"
                params = @{}
            }
            $proc.WaitForExit(10000) | Out-Null
        } catch {
            $Issues.Add("graceful-exit-warning:$($_.Exception.Message)")
        }
    }
} finally {
    if ($null -ne $proc -and -not $proc.HasExited) {
        try { $proc.Kill(); $proc.WaitForExit(5000) | Out-Null } catch {}
    }
    if ($null -ne $proc) { $proc.Dispose() }
    if (Test-Path $RuntimeDir) {
        try { Remove-Item -Recurse -Force -Path $RuntimeDir } catch {}
    }
}

$Report = [ordered]@{
    schema_version  = 1
    platform        = "windows"
    board_id        = if ($BoardId) { $BoardId } else { "survivor-demo" }
    board_name      = if ($BoardName) { $BoardName } else { "Survivor Demo" }
    app_bin         = $AppBin
    control_backend = "unbound-control-plane-ipc-mcp"
    dry_run         = $false
    status          = if ($Issues.Count -gt 0) { "warning" } else { "ok" }
    issues          = $Issues
    media           = $Media
    steps           = $Steps
    generated_at    = (Get-Date).ToUniversalTime().ToString("o")
}

$Utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[System.IO.File]::WriteAllText((Join-Path $OutputDir "capture-report.json"), ($Report | ConvertTo-Json -Depth 6), $Utf8NoBom)

if ($Media.Count -eq 0) {
    throw "No screenshots were captured."
}
