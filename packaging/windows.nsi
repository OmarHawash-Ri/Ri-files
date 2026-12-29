; Windows installer. makensis /DVERSION=1.2.3 /DSRC=<folder with the files> /DOUT=<setup.exe> windows.nsi
; Installs for the current user only, so Windows asks for no administrator password.
Unicode true
!include "MUI2.nsh"
Name "Ri Files"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Ri Files"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ri Files"
!define MUI_ICON "ri-files.ico"
!define MUI_UNICON "ri-files.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\ri-files.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section
  SetOutPath "$INSTDIR"
  File "${SRC}\*.*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Ri Files.lnk" "$INSTDIR\ri-files.exe"
  CreateShortcut "$DESKTOP\Ri Files.lnk" "$INSTDIR\ri-files.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Ri Files"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "Ri"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\ri-files.exe"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd

; only the files we put there: your settings stay
Section "Uninstall"
  Delete "$INSTDIR\ri-files.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\AI-NOTICE.md"
  Delete "$INSTDIR\THIRD-PARTY.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Ri Files.lnk"
  Delete "$DESKTOP\Ri Files.lnk"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
