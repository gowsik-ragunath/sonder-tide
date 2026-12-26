# Install a pinned whisper.cpp CLI and multilingual base model into .tools\.
# Windows x64 is supported with a prebuilt archive and sha256 verification.
$ErrorActionPreference = "Stop"

$WhisperRelease = "b5907"
$WhisperBinUrl = "https://github.com/ggml-org/whisper.cpp/releases/download/$WhisperRelease/whisper-bin-x64.zip"
$WhisperBinSha = "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b"
$ModelName = "ggml-base-q5_1.bin"
$ModelUrl = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/$ModelName"
$ModelSha = "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898"

$Root = Split-Path -Parent $PSScriptRoot
$ToolsDir = Join-Path $Root ".tools"
$WhisperDir = Join-Path $ToolsDir "whisper"
$BinDir = Join-Path $WhisperDir "bin"
$ModelDir = Join-Path $ToolsDir "models"
$ModelPath = Join-Path $ModelDir $ModelName
$BinPath = Join-Path $BinDir "whisper-cli.exe"

function Get-Sha256([string]$Path) {
  return (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLower()
}

function Save-Checked([string]$Url, [string]$Destination, [string]$Expected, [string]$Label) {
  $tmp = "$Destination.download"
  Write-Host "  downloading $Label..."
  Invoke-WebRequest -Uri $Url -OutFile $tmp -UseBasicParsing
  $actual = Get-Sha256 $tmp
  if ($actual -ne $Expected) {
    Remove-Item -Force $tmp -ErrorAction SilentlyContinue
    throw "Checksum mismatch for $Label. Expected $Expected, got $actual."
  }
  Move-Item -Force $tmp $Destination
}

Write-Host "Setting up whisper.cpp for Sonder Tide"
New-Item -ItemType Directory -Force -Path $ModelDir | Out-Null

if ((Test-Path $ModelPath) -and ((Get-Sha256 $ModelPath) -eq $ModelSha)) {
  Write-Host "  model $ModelName already installed"
} else {
  Save-Checked $ModelUrl $ModelPath $ModelSha "$ModelName (about 57 MB)"
}

if (Test-Path $BinPath) {
  Write-Host "  whisper-cli already installed at $BinPath"
} elseif ([Environment]::Is64BitOperatingSystem -and $env:PROCESSOR_ARCHITECTURE -eq "AMD64") {
  $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("sonder-whisper-" + [Guid]::NewGuid().ToString("N"))
  New-Item -ItemType Directory -Force -Path $tmp | Out-Null
  try {
    $archive = Join-Path $tmp "whisper-bin.zip"
    Save-Checked $WhisperBinUrl $archive $WhisperBinSha "whisper.cpp $WhisperRelease (Windows x64, about 9 MB)"
    Expand-Archive -Path $archive -DestinationPath (Join-Path $tmp "unpacked") -Force
    $releaseDir = Get-ChildItem -Path (Join-Path $tmp "unpacked") -Directory -Recurse |
      Where-Object { $_.Name -eq "Release" } | Select-Object -First 1
    if (-not $releaseDir) { throw "The whisper.cpp archive did not contain a Release folder." }
    if (Test-Path $BinDir) { Remove-Item -Recurse -Force $BinDir }
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    Copy-Item -Path (Join-Path $releaseDir.FullName "*") -Destination $BinDir -Recurse -Force
    Write-Host "  installed whisper-cli into $BinDir"
  } finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
  }
} else {
  Write-Warning "No prebuilt whisper.cpp binary is bundled for this architecture."
  Write-Host "Build whisper.cpp with CMake and copy whisper-cli.exe plus its DLLs into $BinDir."
}

$AppDataDir = if ($env:SONDER_APP_DATA_DIR) { $env:SONDER_APP_DATA_DIR } else { Join-Path $env:APPDATA "com.sondertide.app" }
if ((Test-Path $BinPath) -and (Test-Path $ModelPath)) {
  $ToolsWhisper = Join-Path $AppDataDir "tools\whisper"
  $AppModels = Join-Path $AppDataDir "models"
  New-Item -ItemType Directory -Force -Path $ToolsWhisper | Out-Null
  New-Item -ItemType Directory -Force -Path $AppModels | Out-Null
  Copy-Item -Path (Join-Path $BinDir "*") -Destination $ToolsWhisper -Recurse -Force
  Copy-Item -Path $ModelPath -Destination (Join-Path $AppModels $ModelName) -Force
  Write-Host "  copied tools into $AppDataDir"
}

Write-Host ""
Write-Host "Done. Restart Sonder Tide to pick up transcription."
Write-Host "Model: $ModelPath"
