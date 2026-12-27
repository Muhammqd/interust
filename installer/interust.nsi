; The setup program of Interust (NSIS, https://nsis.sourceforge.io).
; make-setup.bat in the project folder does everything: it builds Interust, fills "files" and runs this.
; By hand: makensis -DVERSION=0.12.1 interust.nsi (add -DAMD64 where NSIS can make 64-bit setups, as on Debian)
!ifdef AMD64
  Target amd64-unicode
!endif
Unicode true
ManifestDPIAware true
ManifestSupportedOS Win10
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!include WinVer.nsh
!include x64.nsh

; what Windows has to know to offer Interust as the browser for links (src/opener.rs writes the same)
!define CLIENT "Software\Clients\StartMenuInternet\Interust"
!define LINK "InterustURL"
!define PAGE "InterustHTML"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Interust"
Name "Interust"
OutFile "Interust-Setup.exe"
; for this user only, so Windows does not ask for an administrator
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Interust"
InstallDirRegKey HKCU "Software\Interust" "InstallDir"
BrandingText "Interust ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Interust"
VIAddVersionKey FileDescription "Interust Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "GPL-3.0-or-later"

!define MUI_ICON "setup.ico"
!define MUI_UNICON "setup.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP_STRETCH AspectFitHeight
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Install Interust"
!define MUI_WELCOMEPAGE_TEXT "Interust is a fast web browser that uses little memory.$\r$\n$\r$\nIt is free and open source (GPL-3.0). The source code is installed with it.$\r$\n$\r$\nClick Next to continue."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Interust is installed"
!define MUI_FINISHPAGE_TEXT "You can also find it in the Start menu."
!define MUI_FINISHPAGE_RUN "$INSTDIR\interust.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Interust"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Put Interust on the desktop"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION OnDesktop
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function OnDesktop
  CreateShortcut "$DESKTOP\Interust.lnk" "$INSTDIR\interust.exe"
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "Interust needs 64-bit Windows 10 or 11." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

; a running program cannot be replaced or removed
!macro Closed
  retry:
  IfFileExists "$INSTDIR\interust.exe" 0 free
    ClearErrors
    FileOpen $0 "$INSTDIR\interust.exe" a
    IfErrors 0 close
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Interust is open. Close it, then press Retry.$\r$\n$\r$\nNo window? Right-click its icon next to the clock and choose Quit Interust." /SD IDCANCEL IDRETRY retry
      SetErrorLevel 2
      Abort "Interust is open."
    close:
    FileClose $0
  free:
!macroend

; Started by Interust itself (/S /UPDATE): it is about to close, so wait for it, up to a minute.
; /START opens Interust afterwards, also when nothing could be installed.
Var Update
Var Start
!macro StartAgain
  ${If} $Start == 1
    Exec '"$INSTDIR\interust.exe" --again'
  ${EndIf}
!macroend

Section
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/START" $2
  ${IfNot} ${Errors}
    StrCpy $Start 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $1 "/UPDATE" $2
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
  ClearErrors
  ${If} $Update == 1
    StrCpy $3 0
    ${Do}
      ClearErrors
      FileOpen $0 "$INSTDIR\interust.exe" a
      ${IfNot} ${Errors}
        FileClose $0
        ${ExitDo}
      ${EndIf}
      IntOp $3 $3 + 1
      Sleep 500
      ${If} $3 > 120
        !insertmacro StartAgain
        SetErrorLevel 2
        Abort "Interust is open."
      ${EndIf}
    ${Loop}
    ClearErrors
  ${EndIf}
  !insertmacro Closed
  SetOutPath "$INSTDIR"
  File "files\interust.exe"
  File /nonfatal "files\WebView2Loader.dll"
  File "files\LICENSE.txt"
  File "THIRD-PARTY.txt"
  File "files\interust-source.zip"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Interust.lnk" "$INSTDIR\interust.exe"

  WriteRegStr HKCU "Software\Interust" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Interust"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "Interust"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\interust.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ; Interust in the list of browsers in the Windows settings
  WriteRegStr HKCU "Software\Classes\${LINK}" "" "Interust link"
  WriteRegStr HKCU "Software\Classes\${LINK}" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\${LINK}\DefaultIcon" "" "$INSTDIR\interust.exe,0"
  WriteRegStr HKCU "Software\Classes\${LINK}\Application" "ApplicationName" "Interust"
  WriteRegStr HKCU "Software\Classes\${LINK}\Application" "ApplicationIcon" "$INSTDIR\interust.exe,0"
  WriteRegStr HKCU "Software\Classes\${LINK}\shell\open\command" "" '"$INSTDIR\interust.exe" --open "%1"'
  WriteRegStr HKCU "Software\Classes\${PAGE}" "" "Interust page"
  WriteRegStr HKCU "Software\Classes\${PAGE}\DefaultIcon" "" "$INSTDIR\interust.exe,0"
  WriteRegStr HKCU "Software\Classes\${PAGE}\Application" "ApplicationName" "Interust"
  WriteRegStr HKCU "Software\Classes\${PAGE}\Application" "ApplicationIcon" "$INSTDIR\interust.exe,0"
  WriteRegStr HKCU "Software\Classes\${PAGE}\shell\open\command" "" '"$INSTDIR\interust.exe" --open "%1"'
  WriteRegStr HKCU "${CLIENT}" "" "Interust"
  WriteRegStr HKCU "${CLIENT}\DefaultIcon" "" "$INSTDIR\interust.exe,0"
  WriteRegStr HKCU "${CLIENT}\shell\open\command" "" '"$INSTDIR\interust.exe"'
  WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationName" "Interust"
  WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationDescription" "A web browser that stays light on memory."
  WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationIcon" "$INSTDIR\interust.exe,0"
  WriteRegStr HKCU "${CLIENT}\Capabilities\StartMenu" "StartMenuInternet" "Interust"
  WriteRegStr HKCU "${CLIENT}\Capabilities\URLAssociations" "http" "${LINK}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\URLAssociations" "https" "${LINK}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".htm" "${PAGE}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".html" "${PAGE}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".xht" "${PAGE}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".xhtml" "${PAGE}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".pdf" "${PAGE}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".svg" "${PAGE}"
  WriteRegStr HKCU "Software\RegisteredApplications" "Interust" "${CLIENT}\Capabilities"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${GetSize} "$INSTDIR" "/S=0K /G=0" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" "$0"
  !insertmacro StartAgain
SectionEnd

Section "Uninstall"
  !insertmacro Closed
  Delete "$INSTDIR\interust.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\interust-source.zip"
  Delete "$INSTDIR\uninstall.exe"
  ; only when nothing else is in it: the user may have chosen a folder of their own
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Interust.lnk"
  Delete "$DESKTOP\Interust.lnk"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\Interust"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Interust"
  DeleteRegKey HKCU "${CLIENT}"
  DeleteRegKey HKCU "Software\Classes\${LINK}"
  DeleteRegKey HKCU "Software\Classes\${PAGE}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your bookmarks, history, settings and sign-ins? This cannot be undone.$\r$\n$\r$\nDownloaded files are not touched." /SD IDNO IDNO keep
    RMDir /r "$APPDATA\Interust"
    RMDir /r "$LOCALAPPDATA\Interust"
  keep:
SectionEnd
