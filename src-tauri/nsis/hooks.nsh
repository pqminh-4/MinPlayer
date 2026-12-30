; MinPlayer NSIS Post-Uninstall Cleanup Hook
; Removes Desktop Shortcut, HKCU Run autostart, and Windows "Open With" ProgID/Registry entries
; created by MinPlayer Aurora Setup Bootstrapper (all per-user HKCU, zero UAC).

!macro NSIS_HOOK_POSTUNINSTALL
  ; 1. Remove Desktop shortcut created by Aurora Setup Bootstrapper
  Delete "$DESKTOP\MinPlayer.lnk"

  ; 2. Remove HKCU Windows Startup entry
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MinPlayer"

  ; 3. Remove per-user "Open With" Application & ProgId registrations
  DeleteRegKey HKCU "Software\Classes\Applications\minplayer.exe"
  DeleteRegKey HKCU "Software\Classes\MinPlayer.MediaFile"

  DeleteRegValue HKCU "Software\Classes\.mp3\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.flac\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.wav\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.ogg\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.opus\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.m4a\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.aac\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.mp4\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.mkv\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.webm\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.avi\OpenWithProgids" "MinPlayer.MediaFile"
  DeleteRegValue HKCU "Software\Classes\.mov\OpenWithProgids" "MinPlayer.MediaFile"

  ; 4. Notify Windows Explorer shell so Open With associations refresh immediately
  ; SHCNE_ASSOCCHANGED = 0x08000000, SHCNF_IDLIST = 0x0000
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
