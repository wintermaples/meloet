; The hooks of the bundler's installer.nsi (bundle > windows > nsis > installerHooks). It is
; included before the template defines PRODUCTNAME, so the name is written out here.

; For the current user the bundler installs into %LOCALAPPDATA%\meloet, which is meloet's own
; data folder (the lock, the cache, the state, the sound pack; meloet-os windows/dirs.rs). The
; programs go to %LOCALAPPDATA%\Programs\meloet, the per-user place for programs, so the data
; folder holds only data: the page of the folder shows that place (GUI), and an install into
; the data folder, chosen or silent, goes there.
!define MELOET_DATA_DIR "$LOCALAPPDATA\meloet"
!define MELOET_PROGRAM_DIR "$LOCALAPPDATA\Programs\meloet"

!define MUI_CUSTOMFUNCTION_GUIINIT MeloetGuiInit
Function MeloetGuiInit
  ${If} $INSTDIR == "${MELOET_DATA_DIR}"
    StrCpy $INSTDIR "${MELOET_PROGRAM_DIR}"
  ${EndIf}
FunctionEnd

; The template's SetOutPath has made the data folder by then; it goes again when it is empty.
!macro NSIS_HOOK_PREINSTALL
  ${If} $INSTDIR == "${MELOET_DATA_DIR}"
    StrCpy $INSTDIR "${MELOET_PROGRAM_DIR}"
    SetOutPath $INSTDIR
    RMDir "${MELOET_DATA_DIR}"
  ${EndIf}
!macroend

; The template writes the association of .meloet under HKCU\Software\Classes but does not tell
; File Explorer, which then shows the old icon and type until it starts again.
!macro NSIS_HOOK_POSTINSTALL
  !insertmacro UPDATEFILEASSOC
!macroend

; The template's APP_UNASSOCIATE writes back what .meloet named before the last install (its
; backup value), keeps the key, and takes away the class meloet.song. That is nothing, or
; meloet.song itself when meloet was installed over itself (each install backs up what is
; there); a key that names nothing or that class goes.
!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $R0 SHCTX "Software\Classes\.meloet" ""
  ${If} $R0 == ""
  ${OrIf} $R0 == "meloet.song"
    DeleteRegValue SHCTX "Software\Classes\.meloet" "meloet.song_backup"
    DeleteRegValue SHCTX "Software\Classes\.meloet" ""
    DeleteRegKey /ifempty SHCTX "Software\Classes\.meloet"
  ${EndIf}
  !insertmacro UPDATEFILEASSOC
!macroend
