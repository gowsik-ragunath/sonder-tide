; Download FFmpeg, whisper.cpp, and the model into the user's app data while
; installing, so Windows users do not need to install or configure tools.
!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Downloading FFmpeg, whisper.cpp, and the transcription model..."
  nsExec::ExecToLog "$\"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe$\" -NoProfile -ExecutionPolicy Bypass -Command $\"$$ErrorActionPreference = 'Stop'; [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; $$dir = Join-Path $$env:APPDATA 'com.sondertide.app'; New-Item -ItemType Directory -Force -Path $$dir | Out-Null; $$zip = Join-Path $$env:TEMP 'SonderTide-windows-tools-x86_64.zip'; $$sha = Join-Path $$env:TEMP 'SonderTide-windows-tools-x86_64.zip.sha256'; Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/gowsik-ragunath/sonder-tide/releases/latest/download/SonderTide-windows-tools-x86_64.zip' -OutFile $$zip; Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/gowsik-ragunath/sonder-tide/releases/latest/download/SonderTide-windows-tools-x86_64.zip.sha256' -OutFile $$sha; $$expected = (Get-Content $$sha -Raw).Trim(); $$actual = (Get-FileHash $$zip -Algorithm SHA256).Hash.ToLower(); if ($$actual -ne $$expected.ToLower()) { throw 'Sonder Tide tool bundle checksum mismatch' }; Expand-Archive -Path $$zip -DestinationPath $$dir -Force; Remove-Item $$zip, $$sha -Force$\""
  Pop $0
  StrCmp $0 "0" sonder_tools_ok
    MessageBox MB_ICONEXCLAMATION "Sonder Tide was installed, but FFmpeg and whisper.cpp could not be downloaded. Check your internet connection and run the installer again."
  sonder_tools_ok:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend
