; Makes Livena-Setup.exe: makensis -DVERSION=0.1.0 -DOUT=<file> installer.nsi, after `cargo build --release`.
; Installs for the current user only, so Windows asks for no administrator.
Unicode true
!include "MUI2.nsh"
Name "Livena"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Livena"
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Livena"
VIAddVersionKey "FileDescription" "Livena setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Livena"
!define MUI_ICON "icons\icon.ico"
!define MUI_UNICON "icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Livena.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Georgian"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Livena"

!macro StopLivena
  nsExec::Exec 'taskkill /F /IM Livena.exe'   ; an older version that is running would keep its file
  Sleep 500
!macroend

Section
  !insertmacro StopLivena
  SetOutPath "$INSTDIR"
  File "target\release\Livena.exe"
  File "/oname=LICENSE.txt" "..\LICENSE"
  File "/oname=NOTICE.txt" "..\NOTICE"
  File "..\THIRD_PARTY_NOTICES.md"
  File "licenses.txt"
  File "/oname=silero-vad-license.txt" "..\third_party\silero-vad\LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Livena.lnk" "$INSTDIR\Livena.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Livena"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\Livena.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  !insertmacro StopLivena
  Delete "$INSTDIR\Livena.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\licenses.txt"
  Delete "$INSTDIR\silero-vad-license.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Livena.lnk"
  RMDir /r "$APPDATA\ge.livena.desktop"        ; settings
  RMDir /r "$LOCALAPPDATA\ge.livena.desktop"   ; what WebView2 keeps
  DeleteRegKey HKCU "${KEY}"
SectionEnd
