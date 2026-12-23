; Instalador do Tsuzuku:  makensis -DVERSAO=0.2.0 instalador/instalador.nsi
; Instala so para o usuario atual, sem pedir administrador. Assim o app consegue se atualizar sozinho.
Unicode true
!ifndef VERSAO
  !error "Informe a versao: makensis -DVERSAO=0.2.0 instalador/instalador.nsi"
!endif
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!define NOME "Tsuzuku"
!define UN "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tsuzuku"
!define ANTIGO "Software\Microsoft\Windows\CurrentVersion\Uninstall\TheGaming"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Name "${NOME}"
OutFile "..\Tsuzuku-Instalador.exe"
InstallDir "$LOCALAPPDATA\Programs\Tsuzuku"
InstallDirRegKey HKCU "${UN}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "${NOME} ${VERSAO}"
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Tsuzuku.exe"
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
  nsExec::Exec 'taskkill /IM Tsuzuku.exe /F'
  Pop $0
  ; ate a 0.4.1 o app se chamava The Gaming: sai o programa, ficam os dados
  ReadRegStr $1 HKCU "${ANTIGO}" "InstallLocation"
  ${If} $1 != ""
    nsExec::Exec 'taskkill /IM TheGaming.exe /F'
    Pop $0
    Sleep 800
    Delete "$1\TheGaming.exe"
    Delete "$1\TheGaming.antigo.exe"
    Delete "$1\TheGaming.novo.exe"
    Delete "$1\Desinstalar.exe"
    RMDir "$1"
    Delete "$SMPROGRAMS\The Gaming.lnk"
    Delete "$DESKTOP\The Gaming.lnk"
    DeleteRegValue HKCU "${RUN}" "TheGaming"
    DeleteRegKey HKCU "${ANTIGO}"
  ${EndIf}
  Sleep 400
  SetOutPath "$INSTDIR"
  File "..\Tsuzuku.exe"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\${NOME}.lnk" "$INSTDIR\Tsuzuku.exe"
  WriteRegStr HKCU "${UN}" "DisplayName" "${NOME}"
  WriteRegStr HKCU "${UN}" "DisplayVersion" "${VERSAO}"
  WriteRegStr HKCU "${UN}" "Publisher" "KrulTepesk"
  WriteRegStr HKCU "${UN}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UN}" "DisplayIcon" "$INSTDIR\Tsuzuku.exe"
  WriteRegStr HKCU "${UN}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${UN}" "NoModify" 1
  WriteRegDWORD HKCU "${UN}" "NoRepair" 1
SectionEnd
Section "Atalho na área de trabalho" S2
  CreateShortcut "$DESKTOP\${NOME}.lnk" "$INSTDIR\Tsuzuku.exe"
SectionEnd
Section "Abrir junto com o Windows (conta música e jogo)" S3
  WriteRegStr HKCU "${RUN}" "Tsuzuku" '"$INSTDIR\Tsuzuku.exe" --bandeja'
SectionEnd

; chamado pelo proprio app, em silencio: abre de novo no fim
Section "-reabrir"
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/ABRIR" $R1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\Tsuzuku.exe"'
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/BANDEJA" $R1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\Tsuzuku.exe" --bandeja'
  ${EndIf}
SectionEnd

; instalando por cima: mantem as escolhas de antes
Function .onInit
  ReadRegStr $0 HKCU "${UN}" "InstallLocation"
  ReadRegStr $1 HKCU "${ANTIGO}" "InstallLocation"
  ${If} $0 != ""
    ReadRegStr $2 HKCU "${RUN}" "Tsuzuku"
    ${If} $2 == ""
      !insertmacro UnselectSection ${S3}
    ${EndIf}
    ${IfNot} ${FileExists} "$DESKTOP\${NOME}.lnk"
      !insertmacro UnselectSection ${S2}
    ${EndIf}
  ${ElseIf} $1 != ""
    ; quem escolheu outra pasta continua nela
    ${If} $1 != "$LOCALAPPDATA\Programs\TheGaming"
    ${AndIf} $INSTDIR == "$LOCALAPPDATA\Programs\Tsuzuku"
      StrCpy $INSTDIR $1
    ${EndIf}
    ReadRegStr $2 HKCU "${RUN}" "TheGaming"
    ${If} $2 == ""
      !insertmacro UnselectSection ${S3}
    ${EndIf}
    ${IfNot} ${FileExists} "$DESKTOP\The Gaming.lnk"
      !insertmacro UnselectSection ${S2}
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM Tsuzuku.exe /F'
  Pop $0
  Sleep 600
  Delete "$INSTDIR\Tsuzuku.exe"
  Delete "$INSTDIR\Tsuzuku.antigo.exe"
  Delete "$INSTDIR\Tsuzuku.novo.exe"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NOME}.lnk"
  Delete "$DESKTOP\${NOME}.lnk"
  DeleteRegKey HKCU "${UN}"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.krul.thegaming"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.krul.tsuzuku"
  DeleteRegKey HKCU "Software\Classes\the-gaming"
  DeleteRegValue HKCU "${RUN}" "Tsuzuku"
  ; a estante (dados) fica guardada de proposito
SectionEnd
