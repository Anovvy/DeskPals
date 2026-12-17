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

function Remove-FromUserPathValue([string]$CurrentPath, [string]$Directory) {
    $normalized = $Directory.TrimEnd("\")
    $escapedDir = [regex]::Escape($normalized)
    $gluedPattern = "(?i)$escapedDir\\?(?=$|[A-Za-z]:\\|\\\\)"
    $cleanSegments = New-Object System.Collections.Generic.List[string]

    if (-not [string]::IsNullOrWhiteSpace($CurrentPath)) {
        foreach ($rawSeg in @($CurrentPath -split ";")) {
            if ([string]::IsNullOrWhiteSpace($rawSeg)) {
                continue
            }

            $trimmedSeg = $rawSeg.Trim()
            if ($trimmedSeg.TrimEnd("\").Equals($normalized, [System.StringComparison]::OrdinalIgnoreCase)) {
                continue
            } elseif ($trimmedSeg -match $gluedPattern) {
                $parts = [regex]::Split($trimmedSeg, $gluedPattern)
                foreach ($part in @($parts)) {
                    if (-not [string]::IsNullOrWhiteSpace($part)) {
                        $cleanSegments.Add($part.Trim())
                    }
                }
            } else {
                $cleanSegments.Add($trimmedSeg)
            }
        }
    }

    return ($cleanSegments.ToArray() -join ";")
}

if (-not $SkipPathUpdate) {
    $normalized = $InstallDir.TrimEnd("\")
    $currentUserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not [string]::IsNullOrWhiteSpace($currentUserPath)) {
        $updated = Remove-FromUserPathValue -CurrentPath $currentUserPath -Directory $normalized
        if ($updated -ne $currentUserPath) {
            [Environment]::SetEnvironmentVariable("Path", $updated, "User")
            Write-Info "Removed '$normalized' from User PATH."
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
