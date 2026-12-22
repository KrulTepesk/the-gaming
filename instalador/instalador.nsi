; Instalador do The Gaming:  makensis -DVERSAO=0.2.0 instalador/instalador.nsi
; Instala so para o usuario atual, sem pedir administrador. Assim o app consegue se atualizar sozinho.
Unicode true
!ifndef VERSAO
  !error "Informe a versao: makensis -DVERSAO=0.2.0 instalador/instalador.nsi"
!endif
!include MUI2.nsh
!include LogicLib.nsh
!define NOME "The Gaming"
!define UN "Software\Microsoft\Windows\CurrentVersion\Uninstall\TheGaming"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Name "${NOME}"
OutFile "..\TheGaming-Instalador.exe"
InstallDir "$LOCALAPPDATA\Programs\TheGaming"
InstallDirRegKey HKCU "${UN}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "${NOME} ${VERSAO}"
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\TheGaming.exe"
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"
VIProductVersion "${VERSAO}.0"
VIAddVersionKey "ProductName" "${NOME}"
VIAddVersionKey "FileDescription" "Instalador do ${NOME}"
VIAddVersionKey "FileVersion" "${VERSAO}"
VIAddVersionKey "LegalCopyright" "KrulTepesk"

Section "${NOME}" S1
  SectionIn RO
  nsExec::Exec 'taskkill /IM TheGaming.exe /F'
  Pop $0
  ; a versao 0.1.0 se chamava Toca: sai o programa, ficam os dados (o app traz na primeira vez)
  ReadRegStr $1 HKCU "Software\Toca" "Pasta"
  ${If} $1 != ""
    nsExec::Exec 'taskkill /IM Toca.exe /F'
    Pop $0
    Sleep 600
    Delete "$1\Toca.exe"
    Delete "$1\WebView2Loader.dll"
    Delete "$1\Desinstalar.exe"
    RMDir "$1"
    Delete "$SMPROGRAMS\Toca.lnk"
    Delete "$DESKTOP\Toca.lnk"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Toca"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.krul.toca"
    DeleteRegValue HKCU "${RUN}" "Toca"
    DeleteRegKey HKCU "Software\Toca"
  ${EndIf}
  Sleep 400
  SetOutPath "$INSTDIR"
  File "..\TheGaming.exe"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\${NOME}.lnk" "$INSTDIR\TheGaming.exe"
  WriteRegStr HKCU "${UN}" "DisplayName" "${NOME}"
  WriteRegStr HKCU "${UN}" "DisplayVersion" "${VERSAO}"
  WriteRegStr HKCU "${UN}" "Publisher" "KrulTepesk"
  WriteRegStr HKCU "${UN}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UN}" "DisplayIcon" "$INSTDIR\TheGaming.exe"
  WriteRegStr HKCU "${UN}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${UN}" "NoModify" 1
  WriteRegDWORD HKCU "${UN}" "NoRepair" 1
SectionEnd
Section "Atalho na área de trabalho" S2
  CreateShortcut "$DESKTOP\${NOME}.lnk" "$INSTDIR\TheGaming.exe"
SectionEnd
Section "Abrir junto com o Windows (conta música e jogo)" S3
  WriteRegStr HKCU "${RUN}" "TheGaming" '"$INSTDIR\TheGaming.exe" --bandeja'
SectionEnd

; instalando por cima: mantem as escolhas de antes
Function .onInit
  ReadRegStr $0 HKCU "${UN}" "InstallLocation"
  ReadRegStr $1 HKCU "Software\Toca" "Pasta"
  ${If} $0 != ""
    ReadRegStr $2 HKCU "${RUN}" "TheGaming"
    ${If} $2 == ""
      !insertmacro UnselectSection ${S3}
    ${EndIf}
    ${IfNot} ${FileExists} "$DESKTOP\${NOME}.lnk"
      !insertmacro UnselectSection ${S2}
    ${EndIf}
  ${ElseIf} $1 != ""
    ReadRegStr $2 HKCU "${RUN}" "Toca"
    ${If} $2 == ""
      !insertmacro UnselectSection ${S3}
    ${EndIf}
    ${IfNot} ${FileExists} "$DESKTOP\Toca.lnk"
      !insertmacro UnselectSection ${S2}
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM TheGaming.exe /F'
  Pop $0
  Sleep 600
  Delete "$INSTDIR\TheGaming.exe"
  Delete "$INSTDIR\TheGaming.antigo.exe"
  Delete "$INSTDIR\TheGaming.novo.exe"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NOME}.lnk"
  Delete "$DESKTOP\${NOME}.lnk"
  DeleteRegKey HKCU "${UN}"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.krul.thegaming"
  DeleteRegKey HKCU "Software\Classes\the-gaming"
  DeleteRegValue HKCU "${RUN}" "TheGaming"
  ; a estante (dados) fica guardada de proposito
SectionEnd
