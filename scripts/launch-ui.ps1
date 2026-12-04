<#
.SYNOPSIS
  Launch Forma Studio UI, HyperFrames Web Studio UI, or the Landing Page locally.

.EXAMPLES
  .\scripts\launch-ui.ps1                        # Launch Forma Studio UI (60s Arabic 3D Short)
  .\scripts\launch-ui.ps1 -Scene character       # Launch Forma-Bot 3D Character Short
  .\scripts\launch-ui.ps1 -Scene cad             # Launch Vacuum-Tube DAC Parametric CAD Studio
  .\scripts\launch-ui.ps1 -Scene .\my-short      # Scaffold (if new) & launch custom project folder
  .\scripts\launch-ui.ps1 -Mode hyperframes      # Launch official HyperFrames Studio UI (Node 22+)
  .\scripts\launch-ui.ps1 -Mode site             # Serve the product landing page (site/index.html)
#>
param(
  [ValidateSet("studio", "hyperframes", "site")]
  [string]$Mode = "studio",

  [string]$Scene = "arabic",
  [int]$Port = 4173,
  [string]$HostAddr = "127.0.0.1",
  [switch]$Rebuild,
  [switch]$NoOpen
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $RepoRoot

function Resolve-FormaStudioBin {
  $ReleaseBin = Join-Path $RepoRoot "target\release\forma-studio.exe"
  if ($Rebuild) {
    Write-Host "[build] Compiling forma-studio (--release)..." -ForegroundColor Cyan
    cargo build --release -p forma-studio
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    return $ReleaseBin
  }
  if (Test-Path $ReleaseBin) {
    return $ReleaseBin
  }
  $Installed = Get-Command "forma-studio" -ErrorAction SilentlyContinue
  if ($Installed) {
    return $Installed.Source
  }
  Write-Host "[build] forma-studio binary not found yet; building release binary..." -ForegroundColor Cyan
  cargo build --release -p forma-studio
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  return $ReleaseBin
}

if ($Mode -eq "site") {
  $SiteDir = Join-Path $RepoRoot "site"
  $Url = "http://${HostAddr}:${Port}"
  Write-Host "==========================================================" -ForegroundColor Cyan
  Write-Host "  Forma Studio — Landing Page Server" -ForegroundColor Green
  Write-Host "  Directory : $SiteDir"
  Write-Host "  URL       : $Url"
  Write-Host "==========================================================" -ForegroundColor Cyan
  $Py = Get-Command "python" -ErrorAction SilentlyContinue
  if ($Py) {
    if (-not $NoOpen) { Start-Process $Url }
    & $Py.Source -m http.server $Port --bind $HostAddr --directory $SiteDir
  } else {
    Start-Process (Join-Path $SiteDir "index.html")
  }
  exit 0
}

if ($Mode -eq "hyperframes") {
  $HfDir = Join-Path $RepoRoot "hyperframes\examples\forma-3d-short"
  Write-Host "==========================================================" -ForegroundColor Cyan
  Write-Host "  HyperFrames Web Studio UI (Forma 3D x Three.js PBR)" -ForegroundColor Green
  Write-Host "  Project : $HfDir"
  Write-Host "  Port    : $Port"
  Write-Host "==========================================================" -ForegroundColor Cyan
  $ArgsList = @("-y", "hyperframes", "preview", $HfDir, "--port", "$Port")
  if ($NoOpen) { $ArgsList += "--no-open" }
  & npx @ArgsList
  exit $LASTEXITCODE
}

# Default: Mode == "studio" (Native Pure-Rust Forma Studio UI)
$Bin = Resolve-FormaStudioBin

switch ($Scene.ToLower()) {
  "arabic"    { $ProjectDir = Join-Path $RepoRoot "examples\arabic-news-short" }
  "character" { $ProjectDir = Join-Path $RepoRoot "examples\character-short" }
  "short"     { $ProjectDir = Join-Path $RepoRoot "examples\character-short" }
  "cad"       { $ProjectDir = Join-Path $RepoRoot "examples\tube-dac-cad" }
  "new"       {
    $ProjectDir = Join-Path $RepoRoot "my-3d-short"
    if (-not (Test-Path (Join-Path $ProjectDir "forma.json"))) {
      & $Bin init $ProjectDir --template short
    }
  }
  default     {
    if ([System.IO.Path]::IsPathRooted($Scene)) { $ProjectDir = $Scene }
    else { $ProjectDir = Join-Path $RepoRoot $Scene }
  }
}

$Url = "http://${HostAddr}:${Port}"
Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host "  Forma Studio — Pure-Rust 3D Video & CAD UI" -ForegroundColor Green
Write-Host "  Binary    : $Bin"
Write-Host "  Workspace : $ProjectDir"
Write-Host "  URL       : $Url"
Write-Host "  Press Ctrl+C to stop the server." -ForegroundColor DarkGray
Write-Host "==========================================================" -ForegroundColor Cyan

$StudioArgs = @("preview", $ProjectDir, "--host", $HostAddr, "--port", "$Port")
if ($NoOpen) { $StudioArgs += "--no-open" }
& $Bin @StudioArgs
exit $LASTEXITCODE
