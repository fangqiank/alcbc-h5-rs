; 丰盛教会动态 NSIS 安装器（对齐 alcbc-tauri 的 nsis 打包目标）
; CI 用法: makensis /DAPP_EXE=<exe路径> installer.nsi
!define PRODUCT_NAME "丰盛教会动态"
!define PRODUCT_DIR "$LOCALAPPDATA\ALCBC\丰盛教会动态"

Name "${PRODUCT_NAME}"
OutFile "${OUT_FILE}"
InstallDir "${PRODUCT_DIR}"
Unicode true
RequestExecutionLevel user
XPStyle on

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "install"
  SetOutPath "$INSTDIR"
  File "/oname=丰盛教会动态.exe" "${APP_EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; 开始菜单快捷方式
  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\丰盛教会动态.exe" "" "$INSTDIR\丰盛教会动态.exe" 0
  ; 桌面快捷方式
  CreateShortcut "$DESKTOP\${PRODUCT_NAME}.lnk" "$INSTDIR\丰盛教会动态.exe" "" "$INSTDIR\丰盛教会动态.exe" 0

  ; 卸载信息（应用列表可见）
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ALCBCSchedule" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ALCBCSchedule" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ALCBCSchedule" "DisplayIcon" "$INSTDIR\丰盛教会动态.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ALCBCSchedule" "Publisher" "ALCBC"
SectionEnd

Section "uninstall"
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  RMDir /r "$SMPROGRAMS\${PRODUCT_NAME}"
  Delete "$INSTDIR\丰盛教会动态.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ALCBCSchedule"
SectionEnd
