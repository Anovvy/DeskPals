<#
.SYNOPSIS
Installs or upgrades DeskPals on Windows 10/11 (x64).

.DESCRIPTION
Downloads the latest (or specified) Windows x64 release archive from GitHub Releases,
verifies its SHA-256 checksum against SHA256SUMS.txt, extracts binaries and assets
to %LOCALAPPDATA%\Programs\DeskPals, and adds the install folder to the User PATH.

.EXAMPLE
irm https://raw.githubusercontent.com/Anovvy/DeskPals/main/install.ps1 | iex
#>
param(
    [string]$Version = "",
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\DeskPals"),
    [string]$LocalZip = "",
    [string]$ChecksumFile = "",
    [switch]$SkipChecksum,
    [switch]$SkipPathUpdate
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
    # Older .NET runtimes fall back gracefully if already restricted to TLS 1.2+.
}

$RepoOwner = "Anovvy"
$RepoName = "DeskPals"

function Write-Info([string]$Message) {
    Write-Host "[DeskPals] $Message" -ForegroundColor Cyan
}

function Stop-RunningEngine {
    $procs = Get-Process -Name "deskpals-engine" -ErrorAction SilentlyContinue
    if ($procs) {
        Write-Info "Stopping running deskpals-engine process..."
        $procs | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 350
    }
}

function Merge-UserPath([string]$CurrentPath, [string]$Directory) {
    $normalized = $Directory.TrimEnd("\")
    $escapedDir = [regex]::Escape($normalized)
    $gluedPattern = "(?i)$escapedDir\\?(?=$|[A-Za-z]:\\|\\\\)"
    $cleanSegments = New-Object System.Collections.Generic.List[string]
    $alreadyPresent = $false
    $repaired = $false

    if (-not [string]::IsNullOrWhiteSpace($CurrentPath)) {
        foreach ($rawSeg in @($CurrentPath -split ";")) {
            if ([string]::IsNullOrWhiteSpace($rawSeg)) {
                continue
            }

            $trimmedSeg = $rawSeg.Trim()
            if ($trimmedSeg.TrimEnd("\").Equals($normalized, [System.StringComparison]::OrdinalIgnoreCase)) {
                if (-not $alreadyPresent) {
                    $cleanSegments.Add($normalized)
                    $alreadyPresent = $true
                } else {
                    $repaired = $true
                }
            } elseif ($trimmedSeg -match $gluedPattern) {
                $repaired = $true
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

    if (-not $alreadyPresent) {
        $cleanSegments.Add($normalized)
    }

    $updated = $cleanSegments.ToArray() -join ";"
    return [PSCustomObject]@{
        Path     = $updated
        Changed  = ($updated -ne $CurrentPath)
        Repaired = $repaired
        Added    = (-not $alreadyPresent)
    }
}

function Add-ToUserPath([string]$Directory) {
    $normalized = $Directory.TrimEnd("\")
    $currentUserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($null -eq $currentUserPath) {
        $currentUserPath = ""
    }

    $result = Merge-UserPath -CurrentPath $currentUserPath -Directory $normalized
    if ($result.Changed) {
        [Environment]::SetEnvironmentVariable("Path", $result.Path, "User")
        if ($result.Repaired) {
            Write-Info "Repaired malformed User PATH entry and registered '$normalized'."
        } else {
            Write-Info "Added '$normalized' to your User PATH."
        }
    }

    $sessionSegments = @($env:PATH -split ";" | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    $inSession = $false
    foreach ($seg in $sessionSegments) {
        if ($seg.Trim().TrimEnd("\").Equals($normalized, [System.StringComparison]::OrdinalIgnoreCase)) {
            $inSession = $true
            break
        }
    }
    if (-not $inSession) {
        $env:PATH = "$normalized;$env:PATH"
    }
}

$tempRoot = Join-Path ([IO.Path]::GetTempPath()) ("deskpals-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null

try {
    $zipPath = ""
    $zipName = ""
    $sumsPath = ""

    if (-not [string]::IsNullOrWhiteSpace($LocalZip)) {
        if (-not (Test-Path -LiteralPath $LocalZip -PathType Leaf)) {
            throw "Local zip archive not found: $LocalZip"
        }
        $zipPath = (Resolve-Path -LiteralPath $LocalZip).Path
        $zipName = [IO.Path]::GetFileName($zipPath)
        if (-not [string]::IsNullOrWhiteSpace($ChecksumFile)) {
            if (-not (Test-Path -LiteralPath $ChecksumFile -PathType Leaf)) {
                throw "Checksum file not found: $ChecksumFile"
            }
            $sumsPath = (Resolve-Path -LiteralPath $ChecksumFile).Path
        }
    } else {
        $headers = @{ "User-Agent" = "DeskPals-Installer/1.0" }
        $releaseTag = $Version.Trim()
        if ([string]::IsNullOrWhiteSpace($releaseTag)) {
            Write-Info "Checking latest DeskPals release on GitHub..."
            $apiUrl = "https://api.github.com/repos/$RepoOwner/$RepoName/releases/latest"
            $release = Invoke-RestMethod -Uri $apiUrl -Headers $headers -UseBasicParsing
            $releaseTag = $release.tag_name
        } elseif (-not $releaseTag.StartsWith("v")) {
            $releaseTag = "v$releaseTag"
        }

        if ([string]::IsNullOrWhiteSpace($releaseTag)) {
            throw "Could not determine release tag from GitHub Releases."
        }

        $zipName = "DeskPals-$releaseTag-windows-x64.zip"
        $baseDownload = "https://github.com/$RepoOwner/$RepoName/releases/download/$releaseTag"
        $zipPath = Join-Path $tempRoot $zipName
        $sumsPath = Join-Path $tempRoot "SHA256SUMS.txt"

        Write-Info "Downloading $zipName ($releaseTag)..."
        Invoke-WebRequest -Uri "$baseDownload/$zipName" -OutFile $zipPath -Headers $headers -UseBasicParsing

        if (-not $SkipChecksum) {
            Write-Info "Downloading SHA256SUMS.txt..."
            Invoke-WebRequest -Uri "$baseDownload/SHA256SUMS.txt" -OutFile $sumsPath -Headers $headers -UseBasicParsing
        }
    }

    if (-not $SkipChecksum) {
        if ([string]::IsNullOrWhiteSpace($sumsPath) -or -not (Test-Path -LiteralPath $sumsPath -PathType Leaf)) {
            throw "SHA256SUMS.txt is required unless -SkipChecksum is specified."
        }

        $expectedHash = $null
        foreach ($line in (Get-Content -LiteralPath $sumsPath)) {
            if ($line -match "^\s*([0-9a-fA-F]{64})\s+\*?(.+?)\s*$") {
                $candidateHash = $Matches[1].ToLowerInvariant()
                $candidateFile = [IO.Path]::GetFileName($Matches[2].Trim())
                if ($candidateFile -eq $zipName) {
                    $expectedHash = $candidateHash
                    break
                }
            }
        }

        if ([string]::IsNullOrWhiteSpace($expectedHash)) {
            throw "Could not find checksum entry for '$zipName' in SHA256SUMS.txt."
        }

        $actualHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actualHash -ne $expectedHash) {
            throw "SHA-256 mismatch for $zipName! Expected $expectedHash, got $actualHash."
        }
        Write-Info "SHA-256 checksum verified ($actualHash)."
    }

    Stop-RunningEngine

    if (Test-Path -LiteralPath $InstallDir) {
        Write-Info "Updating existing installation at '$InstallDir'..."
        Remove-Item -LiteralPath $InstallDir -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

    Write-Info "Extracting DeskPals to '$InstallDir'..."
    Expand-Archive -LiteralPath $zipPath -DestinationPath $InstallDir -Force

    $cliExe = Join-Path $InstallDir "deskpals.exe"
    $engineExe = Join-Path $InstallDir "deskpals-engine.exe"
    if (-not (Test-Path -LiteralPath $cliExe) -or -not (Test-Path -LiteralPath $engineExe)) {
        throw "Archive extraction completed, but expected DeskPals binaries were missing in '$InstallDir'."
    }

    if (-not $SkipPathUpdate) {
        Add-ToUserPath $InstallDir
    }

    Write-Host ""
    Write-Host "DeskPals installed successfully!" -ForegroundColor Green
    Write-Host "  Location : $InstallDir"
    Write-Host "  Commands : deskpals | deskpals roam | deskpals squad"
    Write-Host "  Note     : Open a new terminal tab if 'deskpals' is not recognized immediately."
} finally {
    if (Test-Path -LiteralPath $tempRoot) {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
