; Installs beside the other programs of the same author: C:\Program Files\QasimMGM\ToolDeck
!macro NSIS_HOOK_PREINSTALL
  ${If} $INSTDIR == "$PROGRAMFILES64\ToolDeck"
    StrCpy $INSTDIR "$PROGRAMFILES64\QasimMGM\ToolDeck"
    SetOutPath $INSTDIR
  ${EndIf}
!macroend
