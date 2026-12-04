; Stock NSIS Windows Installer script for Forma Studio (zero external plugins required)
!include "MUI2.nsh"
!include "WinMessages.nsh"

!ifndef VERSION
  !define VERSION "0.5.0"
!endif
!ifndef BIN_DIR
  !define BIN_DIR "..\..\target\release"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "forma-studio-${VERSION}-windows-x86_64-setup.exe"
!endif

Name "Forma Studio ${VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\FormaStudio"
RequestExecutionLevel user

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR\bin"
  File "${BIN_DIR}\forma-studio.exe"
  File "${BIN_DIR}\forma.exe"
  File "${BIN_DIR}\forma-mcp.exe"

  ; Append $INSTDIR\bin to per-user PATH via PowerShell (idempotent, clean)
  nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$$p=[Environment]::GetEnvironmentVariable(\"Path\",\"User\"); $$b=\"$INSTDIR\bin\"; if(($$p -split \";\") -notcontains $$b){ [Environment]::SetEnvironmentVariable(\"Path\",($$p.TrimEnd(\";\")+\";\"+$$b).TrimStart(\";\"),\"User\") }"'
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=2000

  ; Start Menu & Desktop Shortcuts (start in Documents so the default workspace lands there)
  SetOutPath "$DOCUMENTS"
  CreateDirectory "$SMPROGRAMS\Forma Studio"
  CreateShortcut "$SMPROGRAMS\Forma Studio\Forma Studio.lnk" "$INSTDIR\bin\forma-studio.exe" "preview"
  CreateShortcut "$SMPROGRAMS\Forma Studio\Uninstall Forma Studio.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Forma Studio.lnk" "$INSTDIR\bin\forma-studio.exe" "preview"

  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$$p=[Environment]::GetEnvironmentVariable(\"Path\",\"User\"); $$b=\"$INSTDIR\bin\"; $$n=(($$p -split \";\") | Where-Object { $$_ -and $$_ -ne $$b }) -join \";\"; [Environment]::SetEnvironmentVariable(\"Path\",$$n,\"User\")"'
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=2000
  Delete "$DESKTOP\Forma Studio.lnk"
  RMDir /r "$SMPROGRAMS\Forma Studio"
  RMDir /r "$INSTDIR"
SectionEnd
