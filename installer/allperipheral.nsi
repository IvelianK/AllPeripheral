; SPDX-FileCopyrightText: 2026 IvelianK
; SPDX-License-Identifier: GPL-3.0-or-later
; Per-user installer: no administrator rights needed.
; makensis -DVERSION=0.1.0-alpha.10 -DEXE=<allperipheral.exe> -DRUST_NOTICES=<COPYRIGHT-library.html of the Rust toolchain> -DOUT=<output> allperipheral.nsi
Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!include FileFunc.nsh
!include Sections.nsh

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\AllPeripheral"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPROVED "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
Var CleanCode

Name "AllPeripheral"
OutFile "${OUT}"
; Fixed: the uninstaller only deletes its own files from this folder.
InstallDir "$LOCALAPPDATA\Programs\AllPeripheral"
BrandingText " "
; Windows only takes numbers here: 0.1.0-alpha.10 is 0.1.0.0.
!searchparse "${VERSION}-" "" NUMBERS "-"
VIProductVersion "${NUMBERS}.0"
VIAddVersionKey ProductName "AllPeripheral"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey FileDescription "AllPeripheral installer"
VIAddVersionKey LegalCopyright "Copyright (C) 2026 IvelianK"

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\allperipheral.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(RunText)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
; The first one is the default; NSIS picks from the Windows UI language.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"

LangString RunText ${LANG_ENGLISH} "Open AllPeripheral"
LangString RunText ${LANG_SPANISH} "Abrir AllPeripheral"
LangString CloseFailed ${LANG_ENGLISH} "Could not close AllPeripheral. Close it and try again."
LangString CloseFailed ${LANG_SPANISH} "No se ha podido cerrar AllPeripheral. Ciérralo y vuelve a intentarlo."
LangString Need64 ${LANG_ENGLISH} "AllPeripheral requires 64-bit Windows."
LangString Need64 ${LANG_SPANISH} "AllPeripheral necesita Windows de 64 bits."
LangString NeedNewer ${LANG_ENGLISH} "AllPeripheral requires Windows 10 version 1607 or later, or Windows 11 on ARM."
LangString NeedNewer ${LANG_SPANISH} "AllPeripheral necesita Windows 10 versión 1607 o posterior, o Windows 11 en ARM."
LangString Autostart ${LANG_ENGLISH} "Start with the computer"
LangString Autostart ${LANG_SPANISH} "Iniciar con el ordenador"
LangString CleanFailed ${LANG_ENGLISH} "Equalizer APO or HidHide could not be left as they were: a controller may still be hidden. Your settings are kept. Install AllPeripheral again, and HidHide if you have removed it, and open it to undo it."
LangString CleanFailed ${LANG_SPANISH} "No se ha podido dejar Equalizer APO o HidHide como estaban: puede quedar un mando oculto. Se conservan tus ajustes. Vuelve a instalar AllPeripheral, y HidHide si lo has quitado, y ábrelo para deshacerlo."
LangString DeleteSettings ${LANG_ENGLISH} "Also delete my settings"
LangString DeleteSettings ${LANG_SPANISH} "Borrar también mis ajustes"

!macro CloseRunning
  ; The executable cannot be replaced or deleted while the previous version is running.
  ${If} ${FileExists} "$INSTDIR\allperipheral.exe"
    StrCpy $0 1
    ExecWait '"$INSTDIR\allperipheral.exe" --quit' $0
    ${If} $0 != 0
      ; A damaged copy cannot answer, but it is not running either if its file can be written.
      ClearErrors
      FileOpen $0 "$INSTDIR\allperipheral.exe" a
      ${If} ${Errors}
        MessageBox MB_OK|MB_ICONSTOP "$(CloseFailed)" /SD IDOK
        Abort
      ${EndIf}
      FileClose $0
    ${EndIf}
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(Need64)" /SD IDOK
    Abort
  ${EndIf}
  ; SetThreadDpiAwarenessContext appeared in build 14393; ARM only runs x64 programs since build 22000.
  StrCpy $0 14393
  ${If} ${IsNativeARM64}
    StrCpy $0 22000
  ${EndIf}
  ${IfNot} ${AtLeastBuild} $0
    MessageBox MB_OK|MB_ICONSTOP "$(NeedNewer)" /SD IDOK
    Abort
  ${EndIf}
  ; An update keeps the user's choice. In a silent install nobody has chosen it.
  ReadRegStr $0 HKCU "${UNINSTALL}" "DisplayVersion"
  ReadRegStr $1 HKCU "${RUN}" "AllPeripheral"
  ${If} $1 == ""
    ${If} $0 != ""
    ${OrIf} ${Silent}
      SectionSetFlags 1 0
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "AllPeripheral"
  SectionIn RO
  !insertmacro CloseRunning
  SetOutPath "$INSTDIR"
  File "/oname=allperipheral.exe" "${EXE}"
  File "/oname=LICENSE.txt" "..\LICENSE"
  File "..\THIRD_PARTY.md"
  File "/oname=COPYRIGHT-rust.html" "${RUST_NOTICES}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortCut "$SMPROGRAMS\AllPeripheral.lnk" "$INSTDIR\allperipheral.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "AllPeripheral"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "IvelianK"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\allperipheral.exe"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0
SectionEnd

Section "$(Autostart)" SEC_AUTOSTART
  WriteRegStr HKCU "${RUN}" "AllPeripheral" '"$INSTDIR\allperipheral.exe" --background'
SectionEnd

; Last one: leaves the program running, with its notification area icon. The final checkbox only opens the interface.
Section "-Launch"
  ${IfNot} ${SectionIsSelected} ${SEC_AUTOSTART}
    DeleteRegValue HKCU "${RUN}" "AllPeripheral"
  ${EndIf}
  Exec '"$INSTDIR\allperipheral.exe" --background'
SectionEnd

Section "un.AllPeripheral"
  SectionIn RO
  !insertmacro CloseRunning
  ; Takes its equalizer out of Equalizer APO, and what it left hidden out of HidHide.
  ClearErrors
  ExecWait '"$INSTDIR\allperipheral.exe" --uninstall' $CleanCode
  ${If} ${Errors}
    StrCpy $CleanCode 1
  ${EndIf}
  ${If} $CleanCode <> 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(CleanFailed)" /SD IDOK
  ${EndIf}
  DeleteRegValue HKCU "${RUN}" "AllPeripheral"
  DeleteRegValue HKCU "${APPROVED}" "AllPeripheral"
  DeleteRegKey HKCU "${UNINSTALL}"
  Delete "$SMPROGRAMS\AllPeripheral.lnk"
  Delete "$INSTDIR\allperipheral.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD_PARTY.md"
  Delete "$INSTDIR\COPYRIGHT-rust.html"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd

Section /o "un.$(DeleteSettings)"
  ; They say what is still hidden.
  ${If} $CleanCode == 0
    Delete "$APPDATA\AllPeripheral\config.json"
    Delete "$APPDATA\AllPeripheral\equalizer-apo-config.txt"
    Delete "$APPDATA\AllPeripheral\config.unreadable-*.json"
    Delete "$APPDATA\AllPeripheral\config.backup-*.json"
    Delete "$APPDATA\AllPeripheral\*.tmp"
    Delete "$APPDATA\AllPeripheral\via\*.tmp"
    Delete "$APPDATA\AllPeripheral\address"
    Delete "$APPDATA\AllPeripheral\lock"
    Delete "$APPDATA\AllPeripheral\via\????-????.json"
    RMDir "$APPDATA\AllPeripheral\via"
    RMDir "$APPDATA\AllPeripheral"
  ${EndIf}
SectionEnd
