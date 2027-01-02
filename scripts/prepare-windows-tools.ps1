# Build the Windows x64 helper-tool bundle used by the NSIS installer.
param(
  [string]$OutDir = (Join-Path (Split-Path -Parent $PSScriptRoot) "dist-release"),
  [string]$StageDir = ""
)
$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$FfmpegUrl = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/ffmpeg-n9.1-latest-win64-gpl-9.1.zip"
$WhisperUrl = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip"
$WhisperSha = "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b"
$ModelUrl = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin"
$ModelSha = "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$cacheDir = if ($env:SONDER_TOOLS_CACHE) { $env:SONDER_TOOLS_CACHE } else { Join-Path $env:LOCALAPPDATA "sonder-tide-tools" }
New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
$cachedZip = Join-Path $cacheDir "SonderTide-windows-tools-x86_64.zip"
$cachedHash = "$cachedZip.sha256"
if (Test-Path $cachedZip) {
  Write-Host "Using cached Windows tool bundle"
  Copy-Item $cachedZip (Join-Path $OutDir "SonderTide-windows-tools-x86_64.zip") -Force
  Copy-Item $cachedHash (Join-Path $OutDir "SonderTide-windows-tools-x86_64.zip.sha256") -Force
  if ($StageDir) {
    if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
    Expand-Archive -Path $cachedZip -DestinationPath $StageDir -Force
  }
  return
}
$work = Join-Path ([IO.Path]::GetTempPath()) ("sonder-win-tools-" + [Guid]::NewGuid().ToString("N"))
$stage = Join-Path $work "stage"
New-Item -ItemType Directory -Force -Path (Join-Path $stage "tools\whisper"), (Join-Path $stage "models"), (Join-Path $stage "licenses") | Out-Null

function Get-Checked([string]$Url, [string]$Dest, [string]$Label) {
  if (Test-Path $Dest) {
    Write-Host "Using cached $Label"
    return
  }
  Write-Host "Downloading $Label..."
  Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $Dest
}

try {
  $ffZip = Join-Path $cacheDir "ffmpeg-n9.1-win64-gpl.zip"
  Get-Checked $FfmpegUrl $ffZip "FFmpeg Windows build"
  $ffDir = Join-Path $work "ffmpeg"
  Expand-Archive -Path $ffZip -DestinationPath $ffDir -Force
  $root = Get-ChildItem $ffDir -Directory | Select-Object -First 1
  if (-not $root) { throw "FFmpeg archive did not contain a folder" }
  Copy-Item (Join-Path $root.FullName "bin\ffmpeg.exe") (Join-Path $stage "tools\ffmpeg.exe") -Force
  Copy-Item (Join-Path $root.FullName "bin\ffprobe.exe") (Join-Path $stage "tools\ffprobe.exe") -Force
  $ffLicense = Join-Path $root.FullName "LICENSE.txt"
  if (Test-Path $ffLicense) { Copy-Item $ffLicense (Join-Path $stage "licenses\FFmpeg-LICENSE.txt") -Force }

  $whZip = Join-Path $cacheDir "whisper-b5907-x64.zip"
  Get-Checked $WhisperUrl $whZip "whisper.cpp"
  if ((Get-FileHash $whZip -Algorithm SHA256).Hash.ToLower() -ne $WhisperSha) {
    throw "whisper.cpp checksum mismatch"
  }
  $whDir = Join-Path $work "whisper"
  Expand-Archive -Path $whZip -DestinationPath $whDir -Force
  $releaseDir = Get-ChildItem $whDir -Directory -Recurse | Where-Object { $_.Name -eq "Release" } | Select-Object -First 1
  if (-not $releaseDir) { throw "whisper archive did not contain a Release folder" }
  Copy-Item (Join-Path $releaseDir.FullName "*") (Join-Path $stage "tools\whisper") -Recurse -Force
  foreach ($vcDll in @("msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "vcomp140.dll")) {
    $vcSrc = Join-Path $env:SystemRoot "System32\$vcDll"
    if (Test-Path $vcSrc) {
      Copy-Item $vcSrc (Join-Path $stage "tools\whisper\$vcDll") -Force
    } else {
      throw "Required Visual C++ runtime DLL not found: $vcSrc"
    }
  }

  $model = Join-Path $cacheDir "ggml-base-q5_1.bin"
  Get-Checked $ModelUrl $model "ggml-base-q5_1.bin"
  if ((Get-FileHash $model -Algorithm SHA256).Hash.ToLower() -ne $ModelSha) {
    throw "model checksum mismatch"
  }
  Copy-Item $model (Join-Path $stage "models\ggml-base-q5_1.bin") -Force

  if (Test-Path $cachedZip) { Remove-Item $cachedZip -Force }
  Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $cachedZip -CompressionLevel Optimal
  $hash = (Get-FileHash $cachedZip -Algorithm SHA256).Hash.ToLower()
  Set-Content -Path $cachedHash -Value $hash -NoNewline -Encoding ascii
  Copy-Item $cachedZip (Join-Path $OutDir "SonderTide-windows-tools-x86_64.zip") -Force
  Copy-Item $cachedHash (Join-Path $OutDir "SonderTide-windows-tools-x86_64.zip.sha256") -Force
  if ($StageDir) {
    if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
    Expand-Archive -Path $cachedZip -DestinationPath $StageDir -Force
  }
  Write-Host "Created $cachedZip ($([math]::Round((Get-Item $cachedZip).Length / 1MB, 1)) MB)"
} finally {
  Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
