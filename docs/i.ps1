$ErrorActionPreference = "Stop"

$Repo = "KFCheems/Qcin"
$Asset = "qcin-windows-x86_64.zip"
$ExistingCmd = Get-Command qcin -ErrorAction SilentlyContinue
if ($env:QCIN_INSTALL_DIR) {
    $InstallDir = $env:QCIN_INSTALL_DIR
} elseif ($ExistingCmd -and $ExistingCmd.Source) {
    $InstallDir = Split-Path -Parent $ExistingCmd.Source
} else {
    $InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Qcin"
}

$TargetExe = Join-Path $InstallDir "qcin.exe"
$LatestTag = ""
try {
    $Rel = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "Accept" = "application/vnd.github+json" } -TimeoutSec 10
    if ($Rel -and $Rel.tag_name) { $LatestTag = [string]$Rel.tag_name }
} catch {}

if ($env:QCIN_FORCE -ne "1" -and $LatestTag -and (Test-Path $TargetExe)) {
    try {
        $CurRaw = (& $TargetExe --version 2>$null | Out-String).Trim()
        $CurVer = ($CurRaw -split '\s+')[-1]
        $LatestVer = $LatestTag.TrimStart('v', 'V')
        if ($CurVer -and $CurVer -eq $LatestVer) {
            Write-Host "Qcin is already up to date ($LatestTag) at $TargetExe"
            return
        }
    } catch {}
}

$BaseUrl = "https://github.com/$Repo/releases/latest/download"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("qcin-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $Asset
    Write-Host "Installing Qcin $(if ($LatestTag) { $LatestTag } else { 'latest' }) ($Asset)..."
    Invoke-WebRequest -Uri "$BaseUrl/$Asset" -OutFile $ZipPath

    try {
        $SumsPath = Join-Path $TmpDir "SHA256SUMS.txt"
        Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath -ErrorAction Stop
        $Line = Get-Content $SumsPath | Where-Object { $_ -match "\s+\*?$([regex]::Escape($Asset))$" } | Select-Object -First 1
        if ($Line) {
            $Expected = ($Line.Trim() -split '\s+')[0].ToLower()
            $Actual = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLower()
            if ($Actual -ne $Expected) {
                throw "SHA-256 mismatch for $Asset (expected $Expected, got $Actual)"
            }
            Write-Host "SHA-256 verified ($($Actual.Substring(0, 12))...)"
        }
    } catch {
        if ($_.Exception.Message -like "SHA-256 mismatch*") { throw }
    }

    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

    $NewExe = Join-Path $TmpDir "qcin.exe"
    $OldExe = "$TargetExe.old"
    if (Test-Path $OldExe) { Remove-Item $OldExe -Force -ErrorAction SilentlyContinue }
    if (Test-Path $TargetExe) {
        Move-Item -Path $TargetExe -Destination $OldExe -Force
    }
    Copy-Item -Path $NewExe -Destination $TargetExe -Force
    Remove-Item -Path $OldExe -Force -ErrorAction SilentlyContinue

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $Entries = if ($UserPath) { $UserPath.Split(';', [System.StringSplitOptions]::RemoveEmptyEntries) } else { @() }
    if ($Entries -notcontains $InstallDir) {
        $NewPath = if ($UserPath) { "$UserPath;$InstallDir" } else { $InstallDir }
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        $env:Path = "$env:Path;$InstallDir"
        Write-Host "Added $InstallDir to User PATH."
    }

    Write-Host "Installed Qcin to $TargetExe"
    & $TargetExe --version
    Write-Host "Tip: run 'qcin up' anytime to auto-update."
} finally {
    Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
