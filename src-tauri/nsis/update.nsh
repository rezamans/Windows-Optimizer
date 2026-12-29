; Tauri's installer suggests removing the old version first. When an older version is there, this file shows
; one page in place of all the questions: "Update from x to y". The app is replaced where it is, and everything it saved stays.
; The functions are in the last macro, because Tauri puts it after its own variables.
Var UpdateDialog
Var UpdateHere
Page custom PageUpdate PageUpdateLeave
; the welcome page is now the second one, so it would get a Back button that leads nowhere
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeShow

!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateHere = 1
    ; the questions are over: go on to the last page, which can open the app again
    StrCpy $PassiveMode 0
    SetAutoClose true
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishShow
  !insertmacro MUI_FINISHPAGE_INTERFACE

  Function PageUpdate
    ${If} $PassiveMode = 1
    ${OrIf} $UpdateMode = 1
      Abort
    ${EndIf}
    ReadRegStr $ExistingVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${IfThen} $ExistingVersion == "" ${|} Abort ${|}
    nsis_tauri_utils::SemverCompare "${VERSION}" $ExistingVersion
    Pop $VersionCompareResult
    ${IfThen} $VersionCompareResult <> 1 ${|} Abort ${|}

    !insertmacro MUI_HEADER_TEXT "Update ${PRODUCTNAME}" "A newer version is ready to install."
    nsDialogs::Create 1018
    Pop $UpdateDialog
    ${NSD_CreateLabel} 0 0 100% 12u "Version on this PC:  $ExistingVersion"
    Pop $0
    ${NSD_CreateLabel} 0 14u 100% 12u "New version:  ${VERSION}"
    Pop $0
    ${NSD_CreateLabel} 0 38u 100% 40u "Click Update to replace the old version. You do not need to uninstall it first. Your settings and history stay.$\r$\n$\r$\nIf ${PRODUCTNAME} is open, it closes during the update."
    Pop $0
    GetDlgItem $0 $HWNDPARENT 1
    SendMessage $0 ${WM_SETTEXT} 0 "STR:&Update"
    nsDialogs::Show
  FunctionEnd

  Function WelcomeShow
    GetDlgItem $0 $HWNDPARENT 3
    ShowWindow $0 ${SW_HIDE}
  FunctionEnd

  Function PageUpdateLeave
    StrCpy $UpdateHere 1
    StrCpy $UpdateMode 1
    StrCpy $PassiveMode 1
  FunctionEnd

  Function FinishShow
    ${If} $UpdateHere = 1
      SendMessage $mui.FinishPage.Title ${WM_SETTEXT} 0 "STR:${PRODUCTNAME} is updated"
      SendMessage $mui.FinishPage.Text ${WM_SETTEXT} 0 "STR:This PC now has version ${VERSION}. Before, it had $ExistingVersion."
      ; an update leaves the shortcuts as they are
      ${NSD_Uncheck} $mui.FinishPage.ShowReadme
      ShowWindow $mui.FinishPage.ShowReadme ${SW_HIDE}
    ${EndIf}
  FunctionEnd
!macroend
