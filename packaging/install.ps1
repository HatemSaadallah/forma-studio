param(
  [string]$Version = "latest",
  [string]$Repo = "HatemSaadallah/forma-studio",
  [string]$LocalBinDir = "",
  [string]$InstallRoot = "$env:LOCALAPPDATA\FormaStudio",
  [switch]$NoShortcut
)

$ErrorActionPreference = "Stop"
$BinDir = Join-Path $InstallRoot "bin"
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

if ($LocalBinDir -ne "") {
  Write-Host "Installing Forma Studio from local build: $LocalBinDir" -ForegroundColor Cyan
  foreach ($exe in @("forma-studio.exe", "forma.exe", "forma-mcp.exe")) {
    $src = Join-Path $LocalBinDir $exe
    if (Test-Path $src) {
      Copy-Item $src (Join-Path $BinDir $exe) -Force
      Write-Host "  + $exe"
    }
  }
} else {
  if ($Version -eq "latest") {
    $rel = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest"
    $Tag = $rel.tag_name
    $Ver = $Tag.TrimStart("v")
  } else {
    $Ver = $Version.TrimStart("v")
    $Tag = "v$Ver"
  }
  $ZipUrl = "https://github.com/$Repo/releases/download/$Tag/forma-studio-$Ver-windows-x86_64.zip"
  $Tmp = Join-Path $env:TEMP "forma-studio-install-$PID"
  New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
  $ZipPath = Join-Path $Tmp "pkg.zip"
  Write-Host "Downloading $ZipUrl..." -ForegroundColor Cyan
  Invoke-WebRequest -Uri $ZipUrl -OutFile $ZipPath
  Expand-Archive -Path $ZipPath -DestinationPath $Tmp -Force
  foreach ($exe in @("forma-studio.exe", "forma.exe", "forma-mcp.exe")) {
    $src = Join-Path $Tmp $exe
    if (Test-Path $src) {
      Copy-Item $src (Join-Path $BinDir $exe) -Force
    }
  }
  Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}

# Add %LOCALAPPDATA%\FormaStudio\bin to per-user PATH idempotently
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
    $sc.WorkingDirectory = (Join-Path $env:USERPROFILE "Documents")
    $sc.Description = "Forma Studio — Agent-Native 3D Video & CAD Studio"
    $sc.Save()
  }
  Write-Host "Created Start Menu & Desktop shortcuts for Forma Studio." -ForegroundColor Green
}

Write-Host "`nForma Studio installed successfully!" -ForegroundColor Green
Write-Host "Open a new terminal and run: forma-studio preview" -ForegroundColor Cyan
