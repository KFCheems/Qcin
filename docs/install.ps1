$ErrorActionPreference = "Stop"

$Repo = "KFCheems/Qcin"
$Asset = "qcin-windows-x86_64.zip"
$InstallDir = if ($env:QCIN_INSTALL_DIR) { $env:QCIN_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\Qcin" }
$BaseUrl = "https://github.com/$Repo/releases/latest/download"

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("qcin-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $Asset
    Write-Host "Downloading $Asset from $Repo..."
    Invoke-WebRequest -Uri "$BaseUrl/$Asset" -OutFile $ZipPath

    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item -Path (Join-Path $TmpDir "qcin.exe") -Destination (Join-Path $InstallDir "qcin.exe") -Force

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $Entries = if ($UserPath) { $UserPath.Split(';', [System.StringSplitOptions]::RemoveEmptyEntries) } else { @() }
    if ($Entries -notcontains $InstallDir) {
        $NewPath = if ($UserPath) { "$UserPath;$InstallDir" } else { $InstallDir }
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        $env:Path = "$env:Path;$InstallDir"
        Write-Host "Added $InstallDir to User PATH."
    }

    Write-Host "Installed Qcin to $InstallDir\qcin.exe"
    & (Join-Path $InstallDir "qcin.exe") --version
} finally {
    Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
