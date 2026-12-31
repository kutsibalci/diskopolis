; SPDX-License-Identifier: GPL-3.0-or-later
; Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors
;
; The Windows installer. Installs for the current user only, so it never asks
; for administrator rights.
;
;   makensis -INPUTCHARSET UTF8 -DVERSION=0.2.0 -DEXE=/full/path/diskopolis.exe \
;            -DOUT=/full/path/diskopolis-setup.exe installer/diskopolis.nsi

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include MUI2.nsh
!include FileFunc.nsh

!define APP "Diskopolis"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"
; makensis works from the folder of this script.
!define ROOT ".."

Name "${APP}"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "Software\${APP}" "InstallDir"
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${APP}"
VIAddVersionKey FileDescription "${APP} Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "© 2026 Hüseyin Kutsi Balcı, GPL-3.0-or-later"

!define MUI_ICON "${ROOT}/assets/icon.ico"
!define MUI_UNICON "${ROOT}/assets/icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "$(TEXT_WELCOME)"
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\diskopolis.exe"
!define MUI_FINISHPAGE_LINK "github.com/kutsibalci/diskopolis"
!define MUI_FINISHPAGE_LINK_LOCATION "https://github.com/kutsibalci/diskopolis"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; The first one is used when Windows speaks neither.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"

LangString TEXT_WELCOME ${LANG_ENGLISH} "Fly through your disk as a 3D city: folders are districts, files are buildings.$\r$\n$\r$\nDiskopolis is free software. It is installed for you only and needs no administrator rights.$\r$\n$\r$\nClick Next to continue."
LangString TEXT_WELCOME ${LANG_TURKISH} "Diskinizi 3D bir şehir olarak gezin: klasörler mahalle, dosyalar bina.$\r$\n$\r$\nDiskopolis özgür bir yazılımdır. Yalnızca sizin hesabınıza kurulur, yönetici izni istemez.$\r$\n$\r$\nDevam etmek için İleri düğmesine basın."
LangString NAME_APP ${LANG_ENGLISH} "Diskopolis (required)"
LangString NAME_APP ${LANG_TURKISH} "Diskopolis (gerekli)"
LangString NAME_START ${LANG_ENGLISH} "Start menu shortcut"
LangString NAME_START ${LANG_TURKISH} "Başlat menüsü kısayolu"
LangString NAME_DESKTOP ${LANG_ENGLISH} "Desktop shortcut"
LangString NAME_DESKTOP ${LANG_TURKISH} "Masaüstü kısayolu"
LangString NAME_MENU ${LANG_ENGLISH} "Right-click menu for folders"
LangString NAME_MENU ${LANG_TURKISH} "Klasörlerde sağ tık menüsü"
LangString DESC_APP ${LANG_ENGLISH} "The program itself."
LangString DESC_APP ${LANG_TURKISH} "Programın kendisi."
LangString DESC_START ${LANG_ENGLISH} "Find Diskopolis by typing its name in the Start menu."
LangString DESC_START ${LANG_TURKISH} "Başlat menüsüne adını yazınca Diskopolis çıkar."
LangString DESC_DESKTOP ${LANG_ENGLISH} "An icon on your desktop."
LangString DESC_DESKTOP ${LANG_TURKISH} "Masaüstüne bir simge koyar."
LangString DESC_MENU ${LANG_ENGLISH} "Adds “Explore in Diskopolis” when you right-click a folder or drive. On Windows 11 it is under “Show more options”."
LangString DESC_MENU ${LANG_TURKISH} "Bir klasöre ya da diske sağ tıklayınca “Diskopolis'te gez” çıkar. Windows 11'de “Daha fazla seçenek göster” altındadır."
LangString MENU_TEXT ${LANG_ENGLISH} "Explore in Diskopolis"
LangString MENU_TEXT ${LANG_TURKISH} "Diskopolis'te gez"
LangString SHORTCUT_TIP ${LANG_ENGLISH} "Fly through your disk as a 3D city"
LangString SHORTCUT_TIP ${LANG_TURKISH} "Diskinizi 3D bir şehir olarak gezin"
LangString ASK_HISTORY ${LANG_ENGLISH} "Also delete the saved scans that “What grew?” compares with?"
LangString ASK_HISTORY ${LANG_TURKISH} "“Ne büyüdü?” için saklanan eski taramalar da silinsin mi?"

Section "$(NAME_APP)" SecApp
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "/oname=diskopolis.exe" "${EXE}"
  File "/oname=LICENSE.txt" "${ROOT}/LICENSE"
  File "/oname=FONT-LICENSE.txt" "${ROOT}/assets/fonts/OFL.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\${APP}" "InstallDir" "$INSTDIR"

  ; Settings > Apps
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\diskopolis.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Hüseyin Kutsi Balcı"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/kutsibalci/diskopolis"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "$(NAME_START)" SecStart
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\diskopolis.exe" "" "$INSTDIR\diskopolis.exe" 0 SW_SHOWNORMAL "" "$(SHORTCUT_TIP)"
SectionEnd

Section "$(NAME_DESKTOP)" SecDesktop
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\diskopolis.exe" "" "$INSTDIR\diskopolis.exe" 0 SW_SHOWNORMAL "" "$(SHORTCUT_TIP)"
SectionEnd

Section "$(NAME_MENU)" SecMenu
  WriteRegStr HKCU "Software\Classes\Directory\shell\${APP}" "" "$(MENU_TEXT)"
  WriteRegStr HKCU "Software\Classes\Directory\shell\${APP}" "Icon" "$INSTDIR\diskopolis.exe"
  WriteRegStr HKCU "Software\Classes\Directory\shell\${APP}\command" "" '"$INSTDIR\diskopolis.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\Drive\shell\${APP}" "" "$(MENU_TEXT)"
  WriteRegStr HKCU "Software\Classes\Drive\shell\${APP}" "Icon" "$INSTDIR\diskopolis.exe"
  ; A drive arrives as C:\ and a backslash before the closing quote would
  ; swallow it. C:\. means the same place.
  WriteRegStr HKCU "Software\Classes\Drive\shell\${APP}\command" "" '"$INSTDIR\diskopolis.exe" "%1."'
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "$(DESC_APP)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStart} "$(DESC_START)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "$(DESC_DESKTOP)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMenu} "$(DESC_MENU)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "Software\Classes\Directory\shell\${APP}"
  DeleteRegKey HKCU "Software\Classes\Drive\shell\${APP}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\${APP}"

  ; Only what the installer put there. The folder goes if nothing else is in it.
  Delete "$INSTDIR\diskopolis.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\FONT-LICENSE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$LOCALAPPDATA\${APP}\settings.txt"
  RMDir "$LOCALAPPDATA\${APP}"

  ; Saved scans belong to the user: keep them unless told otherwise.
  IfFileExists "$LOCALAPPDATA\${APP}\history\*.*" 0 done
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(ASK_HISTORY)" /SD IDNO IDNO done
    RMDir /r "$LOCALAPPDATA\${APP}\history"
    RMDir "$LOCALAPPDATA\${APP}"
  done:
SectionEnd
