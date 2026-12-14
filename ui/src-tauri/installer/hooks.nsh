; Avello Browser — NSIS Installer Hooks
; Automatically checks and installs missing system dependencies (Visual C++ 2015-2022 x64 Redistributable)
; WebView2 Runtime is also automatically checked and installed via Tauri's embedded bootstrapper.

!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Checking Windows dependencies for Avello..."
  SetRegView 64
  ReadRegDWORD $0 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ${If} $0 != 1
    DetailPrint "Visual C++ 2015-2022 Redistributable (x64) not found. Downloading..."
    ExecWait 'powershell.exe -WindowStyle Hidden -NoProfile -ExecutionPolicy Bypass -Command "try { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; $out = Join-Path $env:TEMP \"avello_vc_redist.x64.exe\"; Invoke-WebRequest -Uri \"https://aka.ms/vs/17/release/vc_redist.x64.exe\" -OutFile $out -UseBasicParsing; if (Test-Path $out) { Start-Process -FilePath $out -ArgumentList \"/install\",\"/quiet\",\"/norestart\" -Wait; Remove-Item $out -Force -ErrorAction SilentlyContinue } } catch { exit 0 }"' $1
    DetailPrint "Visual C++ Redistributable setup finished (code $1)."
  ${Else}
    DetailPrint "Visual C++ 2015-2022 Redistributable (x64) is already installed."
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Avello installation completed successfully."
!macroend
