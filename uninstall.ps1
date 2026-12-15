<#
.SYNOPSIS
Uninstalls DeskPals from Windows.

.DESCRIPTION
Stops any running deskpals-engine process, removes the DeskPals installation folder,
cleans up the User PATH entry, and optionally removes %APPDATA%\DeskPals profile data.

.EXAMPLE
.\uninstall.ps1
#>
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\DeskPals"),
    [switch]$RemoveProfile,
    [switch]$SkipPathUpdate
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Write-Info([string]$Message) {
    Write-Host "[DeskPals] $Message" -ForegroundColor Cyan
}

$procs = Get-Process -Name "deskpals-engine" -ErrorAction SilentlyContinue
if ($procs) {
    Write-Info "Stopping running deskpals-engine process..."
    $procs | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 350
}

if (Test-Path -LiteralPath $InstallDir) {
    Remove-Item -LiteralPath $InstallDir -Recurse -Force
    Write-Info "Removed installation directory '$InstallDir'."
} else {
    Write-Info "Installation directory '$InstallDir' not found; skipping."
}

if (-not $SkipPathUpdate) {
    $normalized = $InstallDir.TrimEnd("\")
    $currentUserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not [string]::IsNullOrWhiteSpace($currentUserPath)) {
        $filtered = $currentUserPath -split ";" | Where-Object {
            (-not [string]::IsNullOrWhiteSpace($_)) -and
            (-not $_.TrimEnd("\").Equals($normalized, [System.StringComparison]::OrdinalIgnoreCase))
        }
        $updated = $filtered -join ";"
        if ($updated -ne $currentUserPath) {
            [Environment]::SetEnvironmentVariable("Path", $updated, "User")
            Write-Info "Removed '$InstallDir' from User PATH."
        }
    }
}

$profileDir = Join-Path $env:APPDATA "DeskPals"
if ($RemoveProfile) {
    if (Test-Path -LiteralPath $profileDir) {
        Remove-Item -LiteralPath $profileDir -Recurse -Force
        Write-Info "Removed saved profile data at '$profileDir'."
    }
} else {
    Write-Info "User profile at '$profileDir' preserved (pass -RemoveProfile to delete it)."
}

Write-Host "DeskPals uninstalled." -ForegroundColor Green
