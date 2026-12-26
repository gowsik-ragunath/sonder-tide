# Build the Windows x64 helper-tool bundle used by the NSIS installer.
param(
  [string]$OutDir = (Join-Path (Split-Path -Parent $PSScriptRoot) "dist-release")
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

  $model = Join-Path $cacheDir "ggml-base-q5_1.bin"
  Get-Checked $ModelUrl $model "ggml-base-q5_1.bin"
  if ((Get-FileHash $model -Algorithm SHA256).Hash.ToLower() -ne $ModelSha) {
    throw "model checksum mismatch"
  }
  Copy-Item $model (Join-Path $stage "models\ggml-base-q5_1.bin") -Force

  $zipPath = Join-Path $OutDir "SonderTide-windows-tools-x86_64.zip"
  if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
  Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zipPath -CompressionLevel Optimal
  $hash = (Get-FileHash $zipPath -Algorithm SHA256).Hash.ToLower()
  Set-Content -Path "$zipPath.sha256" -Value $hash -NoNewline -Encoding ascii
  Write-Host "Created $zipPath ($([math]::Round((Get-Item $zipPath).Length / 1MB, 1)) MB)"
} finally {
  Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
