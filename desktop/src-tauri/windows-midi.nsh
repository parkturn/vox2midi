; Microsoft's terms for its preview MIDI API don't allow it on Windows before 11 25H2.
!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
  ${If} $0 < 26200
    Delete "$INSTDIR\Windows.Devices.Midi2.dll"
    Delete "$INSTDIR\Windows.Devices.Midi2.pri"
  ${EndIf}
!macroend
