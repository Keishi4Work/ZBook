; Bộ cài theo người dùng, không cần quyền admin. package.sh truyền vào: APP (thư mục đã xếp), OUT, VERSION, RELEASE, KIB.
Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"

!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Zbook"

Name "Zbook"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Zbook"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
BrandingText "Zbook ${VERSION}-${RELEASE}"

VIProductVersion "${VERSION}.${RELEASE}"
VIAddVersionKey /LANG=1066 "ProductName" "Zbook"
VIAddVersionKey /LANG=1066 "FileDescription" "Bộ cài Zbook"
VIAddVersionKey /LANG=1066 "FileVersion" "${VERSION}-${RELEASE}"
VIAddVersionKey /LANG=1066 "LegalCopyright" ""

!define MUI_ICON "zbook.ico"
!define MUI_UNICON "zbook.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\zbook.exe"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Gỡ ứng dụng Zbook. Ghi chú, PDF, tiến độ đọc và model AI đã tải vẫn được giữ lại."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Vietnamese"

; Chép đè lên app đang chạy thì được nửa cũ nửa mới. Windows không cho mở file exe đang chạy để ghi.
!macro WaitForClose UN
Function ${UN}WaitForClose
    again:
        IfFileExists "$INSTDIR\zbook.exe" 0 done
        ClearErrors
        FileOpen $0 "$INSTDIR\zbook.exe" a
        IfErrors running
        FileClose $0
        Goto done
    running:
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Zbook đang mở. Hãy đóng Zbook rồi bấm Retry (Thử lại)." /SD IDCANCEL IDRETRY again
        SetErrorLevel 3
        Abort "Zbook đang mở nên chưa thay đổi gì."
    done:
FunctionEnd
!macroend
!insertmacro WaitForClose ""
!insertmacro WaitForClose "un."

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "Zbook cần Windows 64 bit." /SD IDOK
        Abort
    ${EndIf}
    ; Tesseract 5.5.6 dừng với lỗi khi đường dẫn của nó có chữ nằm ngoài bảng mã của máy, như tên người dùng "Kỳ Anh".
    ; Lần cài đầu ở máy như vậy thì gợi ý chỗ khác, vẫn không cần quyền admin và vẫn sửa được ở trang chọn thư mục.
    IfFileExists "$INSTDIR\zbook.exe" done
    ; Đổi sang ASCII rồi so lại: khác nhau là có chữ ngoài ASCII
    System::Call "kernel32::WideCharToMultiByte(i 20127, i 0, w '$INSTDIR', i -1, m .r1, i ${NSIS_MAX_STRLEN}, p 0, p 0)"
    StrCmpS $1 $INSTDIR done
    ReadEnvStr $2 "SystemDrive"
    StrCpy $INSTDIR "$2\Zbook"
    done:
FunctionEnd

Section "Zbook" SecApp
    SectionIn RO
    Call WaitForClose
    ; Bản cũ có thể có file mà bản mới không còn dùng. Chỉ dọn khi đúng là chỗ đã cài Zbook: người dùng chọn được thư mục.
    IfFileExists "$INSTDIR\uninstall.exe" 0 +4
        IfFileExists "$INSTDIR\zbook.exe" 0 +3
        RMDir /r "$INSTDIR\runtime"
        RMDir /r "$INSTDIR\licenses"
    SetOutPath "$INSTDIR"
    File /r "${APP}/*"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    CreateShortcut "$SMPROGRAMS\Zbook.lnk" "$INSTDIR\zbook.exe"

    WriteRegStr HKCU "Software\Classes\zbook" "" "URL:Zbook"
    WriteRegStr HKCU "Software\Classes\zbook" "URL Protocol" ""
    WriteRegStr HKCU "Software\Classes\zbook\DefaultIcon" "" "$INSTDIR\zbook.exe,0"
    WriteRegStr HKCU "Software\Classes\zbook\shell\open\command" "" '"$INSTDIR\zbook.exe" "%1"'

    WriteRegStr HKCU "${KEY}" "DisplayName" "Zbook"
    WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}-${RELEASE}"
    WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\zbook.exe"
    WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${KEY}" "EstimatedSize" ${KIB}
    WriteRegDWORD HKCU "${KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "Biểu tượng trên màn hình" SecDesktop
    CreateShortcut "$DESKTOP\Zbook.lnk" "$INSTDIR\zbook.exe"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "Ứng dụng, kèm sẵn phần nhận dạng chữ, đọc PDF, chạy AI và đọc thành tiếng."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Lối tắt trên màn hình chính."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Chỉ gỡ thứ bộ cài đã đặt: thư mục có thể do người dùng chọn. Dữ liệu ở %LOCALAPPDATA%\Zbook và %APPDATA%\Zbook để nguyên.
Section "Uninstall"
    Call un.WaitForClose
    RMDir /r "$INSTDIR\runtime"
    RMDir /r "$INSTDIR\licenses"
    !include "${FILES}"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\Zbook.lnk"
    Delete "$DESKTOP\Zbook.lnk"
    DeleteRegKey HKCU "Software\Classes\zbook"
    DeleteRegKey HKCU "${KEY}"
SectionEnd
