; AgentBar one-click installer: double-click, it installs for you (no admin rights) and starts.
; Build: makensis -DAPP_EXE=path\to\agentbar.exe -DHOOK_EXE=path\to\agentbar-hook.exe -DVERSION=0.1.0 installer\AgentBar.nsi

Unicode true
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\AgentBar"
!define WEBVIEW2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "AgentBar"
Caption "Installing AgentBar"
OutFile "AgentBar-Setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\AgentBar"
SetCompressor /SOLID lzma
Icon "..\src-tauri\icons\icon.ico"
UninstallIcon "..\src-tauri\icons\icon.ico"
BrandingText "AgentBar ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true
ManifestDPIAware true

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "AgentBar"
VIAddVersionKey "FileDescription" "AgentBar installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"

; no wizard pages: just the progress bar, which closes itself
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "Install"
  ; an older copy may be running: stop it so its files can be replaced
  nsExec::Exec 'taskkill /IM AgentBar.exe /F'
  Sleep 400

  SetOutPath "$INSTDIR"
  File "/oname=AgentBar.exe" "${APP_EXE}"
  File "/oname=agentbar-hook.exe" "${HOOK_EXE}"
  WriteUninstaller "$INSTDIR\Uninstall AgentBar.exe"
  CreateShortcut "$SMPROGRAMS\AgentBar.lnk" "$INSTDIR\AgentBar.exe" "" "$INSTDIR\AgentBar.exe" 0

  ; "Apps & features" entry
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "AgentBar"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "AgentBar"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\AgentBar.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall AgentBar.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall AgentBar.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  ; AgentBar draws with Microsoft Edge WebView2 (built into Windows 11, and into Windows 10 with Edge)
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 webview_ok
  ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 webview_ok
  MessageBox MB_OK|MB_ICONINFORMATION "AgentBar needs Microsoft Edge WebView2, which is missing on this PC.$\r$\n$\r$\nThe download page will open: install it, then start AgentBar from the Start menu."
  ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/#download"
  Goto done
  webview_ok:
  Exec '"$INSTDIR\AgentBar.exe"'
  done:
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM AgentBar.exe /F'
  Sleep 400
  ; take AgentBar's hooks out of Claude Code's settings (everything else is kept)
  ExecWait '"$INSTDIR\AgentBar.exe" --remove-hooks'
  Delete "$INSTDIR\AgentBar.exe"
  Delete "$INSTDIR\agentbar-hook.exe"
  Delete "$INSTDIR\Uninstall AgentBar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\AgentBar.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "AgentBar"
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
