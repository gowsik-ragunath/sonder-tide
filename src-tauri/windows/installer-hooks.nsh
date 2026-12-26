; Download FFmpeg and local transcription tools into the user's app data while
; installing, so Windows users do not need to install or configure tools.
!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Downloading FFmpeg and transcription tools..."
  nsExec::ExecToLog "$\"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe$\" -NoProfile -ExecutionPolicy Bypass -Command $\"$$ErrorActionPreference = 'Stop'; [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; $$dir = Join-Path $$env:APPDATA 'com.sondertide.app'; New-Item -ItemType Directory -Force -Path $$dir | Out-Null; $$log = Join-Path $$dir 'install-tools.log'; try { $$curl = Join-Path $$env:SystemRoot 'System32\curl.exe'; if (-not (Test-Path $$curl)) { throw 'curl.exe not found' }; $$zip = Join-Path $$env:TEMP 'SonderTide-windows-tools-x86_64.zip'; $$sha = Join-Path $$env:TEMP 'SonderTide-windows-tools-x86_64.zip.sha256'; & $$curl -fL --retry 3 --connect-timeout 20 -o $$zip 'https://github.com/gowsik-ragunath/sonder-tide/releases/latest/download/SonderTide-windows-tools-x86_64.zip'; if ($$LASTEXITCODE -ne 0) { throw 'tool bundle download failed' }; & $$curl -fL --retry 3 --connect-timeout 20 -o $$sha 'https://github.com/gowsik-ragunath/sonder-tide/releases/latest/download/SonderTide-windows-tools-x86_64.zip.sha256'; if ($$LASTEXITCODE -ne 0) { throw 'checksum download failed' }; $$expected = (Get-Content $$sha -Raw).Trim(); $$actual = (Get-FileHash $$zip -Algorithm SHA256).Hash.ToLower(); if ($$actual -ne $$expected.ToLower()) { throw 'tool bundle checksum mismatch' }; Expand-Archive -Path $$zip -DestinationPath $$dir -Force; Remove-Item $$zip, $$sha -Force; Set-Content -Path $$log -Value 'ok' } catch { Set-Content -Path $$log -Value $$_.Exception.Message; throw }$\""
  Pop $0
  StrCmp $0 "0" sonder_tools_ok
    MessageBox MB_ICONEXCLAMATION "Sonder Tide was installed, but FFmpeg and transcription tools could not be downloaded. See $APPDATA\com.sondertide.app\install-tools.log and run the installer again with internet access."
  sonder_tools_ok:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend
