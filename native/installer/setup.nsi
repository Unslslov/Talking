Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "Sections.nsh"
Name "Talking"
OutFile "Talking-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Talking"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "icon.ico"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Talking"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"
LangString calls ${LANG_ENGLISH} "Virtual microphone for calls (optional)"
LangString calls ${LANG_RUSSIAN} "Виртуальный микрофон для звонков (необязательно)"
LangString about ${LANG_ENGLISH} "VB-CABLE by VB-Audio, www.vb-cable.com. Donationware. Donations welcome. Requires administrator approval and restart. You can also install it later in Voice settings."
LangString about ${LANG_RUSSIAN} "VB-CABLE от VB-Audio, www.vb-cable.com. Donationware. Можно поддержать автора. Нужны права администратора и перезагрузка. Можно установить позже в настройках голоса."
LangString later ${LANG_ENGLISH} "Restart Windows later to finish. Check your default microphone and headphones in Windows sound settings."
LangString later ${LANG_RUSSIAN} "Заверши установку перезагрузкой Windows позднее. Проверь основной микрофон и наушники в настройках звука."
LangString failed ${LANG_ENGLISH} "VB-CABLE not confirmed. Try again in Talking → Settings → Voice."
LangString failed ${LANG_RUSSIAN} "Установка VB-CABLE не подтверждена. Повтори в Talking → Настройки → Голос."
Section "Talking" App
  SectionIn RO
  SetOutPath "$INSTDIR"
  File /r "payload\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  !ifndef PROBE
    CreateShortcut "$SMPROGRAMS\Talking.lnk" "$INSTDIR\talking.exe"
    WriteRegStr HKCU "${KEY}" "DisplayName" "Talking"
    WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\talking.exe"
    WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  !endif
SectionEnd
Section /o "$(calls)" Cable
  IfSilent done
  StrCpy $0 1
  ExecWait '"$INSTDIR\talking.exe" --install-vb-cable' $0
  ${If} $0 == 0
  ${OrIf} $0 == 2
    MessageBox MB_OK|MB_ICONINFORMATION "$(later)"
  ${Else}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(failed)"
  ${EndIf}
  done:
SectionEnd
Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "Windows x64 required."
    Abort
  ${EndIf}
  SetRegView 64
  ReadRegDWORD $0 HKLM "SYSTEM\CurrentControlSet\Services\VBAudioVACMME" "Start"
  ${IfNot} ${Errors}
    SectionSetText ${Cable} ""
    SectionSetFlags ${Cable} ${SF_RO}
  ${EndIf}
FunctionEnd
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${App} "Talking · Windows x64"
  !insertmacro MUI_DESCRIPTION_TEXT ${Cable} "$(about)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END
Section "Uninstall"
  SetRegView 64
  !ifndef PROBE
    Delete "$SMPROGRAMS\Talking.lnk"
    DeleteRegKey HKCU "${KEY}"
  !endif
  !include "remove.nsh"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
