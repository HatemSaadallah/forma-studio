param(
  [string]$Version = "latest",
  [string]$Repo = "HatemSaadallah/forma-studio",
  [string]$LocalBinDir = "",
  [string]$InstallRoot = "$env:LOCALAPPDATA\FormaStudio",
  [switch]$NoShortcut
)

# Forma Studio installer for Windows (per-user, no admin rights needed).
#   irm https://hatemsaadallah.github.io/forma-studio/install.ps1 | iex
# Installs forma-studio.exe, forma.exe and forma-mcp.exe into
# %LOCALAPPDATA%\FormaStudio\bin, adds it to the user PATH, and creates
# Start Menu / Desktop shortcuts. Downloads are verified against SHA256SUMS.txt.

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$BinDir = Join-Path $InstallRoot "bin"
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
$Exes = @("forma-studio.exe", "forma.exe", "forma-mcp.exe")

function Install-Exe([string]$Src, [string]$Dst) {
  # A running exe cannot be overwritten but can be renamed; forma-studio
  # removes leftover *.old files on its next start.
  if (Test-Path $Dst) {
    $Old = "$Dst.old"
    if (Test-Path $Old) { Remove-Item $Old -Force -ErrorAction SilentlyContinue }
    if (Test-Path $Old) { $Old = "$Dst.$PID.old" }
    Move-Item $Dst $Old -Force
  }
  Copy-Item $Src $Dst -Force
}

if ($LocalBinDir -ne "") {
  Write-Host "Installing Forma Studio from local build: $LocalBinDir" -ForegroundColor Cyan
  foreach ($exe in $Exes) {
    $src = Join-Path $LocalBinDir $exe
    if (Test-Path $src) {
      Install-Exe $src (Join-Path $BinDir $exe)
      Write-Host "  + $exe"
    }
  }
} else {
  $Headers = @{ "User-Agent" = "forma-studio-installer" }
  if ($Version -eq "latest") {
    $rel = Invoke-RestMethod -Headers $Headers "https://api.github.com/repos/$Repo/releases/latest"
    $Tag = $rel.tag_name
  } else {
    $Tag = "studio-v" + ($Version -replace '^studio-v', '' -replace '^v', '')
  }
  $Ver = $Tag -replace '^studio-v', '' -replace '^v', ''
  $Asset = "forma-studio-$Ver-windows-x86_64.zip"
  $Base = "https://github.com/$Repo/releases/download/$Tag"
  $Tmp = Join-Path $env:TEMP "forma-studio-install-$PID"
  New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
  try {
    $ZipPath = Join-Path $Tmp $Asset
    $SumsPath = Join-Path $Tmp "SHA256SUMS.txt"
    Write-Host "Downloading Forma Studio $Ver ($Asset)..." -ForegroundColor Cyan
    Invoke-WebRequest -UseBasicParsing -Headers $Headers -Uri "$Base/$Asset" -OutFile $ZipPath
    Invoke-WebRequest -UseBasicParsing -Headers $Headers -Uri "$Base/SHA256SUMS.txt" -OutFile $SumsPath
    $Line = Get-Content $SumsPath | Where-Object { ($_ -split '\s+')[1] -replace '^\*', '' -eq $Asset } | Select-Object -First 1
    if (-not $Line) { throw "SHA256SUMS.txt has no entry for $Asset" }
    $Expected = ($Line -split '\s+')[0].ToLower()
    $Actual = (Get-FileHash -Algorithm SHA256 $ZipPath).Hash.ToLower()
    if ($Expected -ne $Actual) { throw "Checksum mismatch for ${Asset}: expected $Expected, got $Actual" }
    Write-Host "Checksum OK." -ForegroundColor Green
    $Unpacked = Join-Path $Tmp "unpacked"
    Expand-Archive -Path $ZipPath -DestinationPath $Unpacked -Force
    foreach ($exe in $Exes) {
      $src = Join-Path $Unpacked $exe
      if (Test-Path $src) {
        Install-Exe $src (Join-Path $BinDir $exe)
        Write-Host "  + $exe"
      }
    }
  } finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
  }
}

# Add %LOCALAPPDATA%\FormaStudio\bin to the per-user PATH idempotently
$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not $UserPath) { $UserPath = "" }
$Parts = $UserPath -split ";" | Where-Object { $_ -ne "" }
if ($Parts -notcontains $BinDir) {
  $NewPath = (($Parts + $BinDir) -join ";")
  [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
  Write-Host "Added $BinDir to User PATH." -ForegroundColor Green
}
if (($env:Path -split ";") -notcontains $BinDir) {
  $env:Path = "$BinDir;$env:Path"
}

if (-not $NoShortcut) {
  $StudioExe = Join-Path $BinDir "forma-studio.exe"
  $Wsh = New-Object -ComObject WScript.Shell
  $StartDir = Join-Path ([Environment]::GetFolderPath("Programs")) "Forma Studio"
  New-Item -ItemType Directory -Force -Path $StartDir | Out-Null
  foreach ($lnkPath in @(
    (Join-Path $StartDir "Forma Studio.lnk"),
    (Join-Path ([Environment]::GetFolderPath("Desktop")) "Forma Studio.lnk")
  )) {
    $sc = $Wsh.CreateShortcut($lnkPath)
    $sc.TargetPath = $StudioExe
    $sc.Arguments = "preview"
    $sc.WorkingDirectory = [Environment]::GetFolderPath("MyDocuments")
    $sc.Description = "Forma Studio - 3D video studio"
    $sc.Save()
  }
  Write-Host "Created Start Menu & Desktop shortcuts for Forma Studio." -ForegroundColor Green
}

$Installed = & (Join-Path $BinDir "forma-studio.exe") --version
Write-Host "`nInstalled $Installed into $BinDir" -ForegroundColor Green
Write-Host "Open a new terminal and run: forma-studio preview" -ForegroundColor Cyan
