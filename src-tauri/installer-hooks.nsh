; 설치 프로그램(NSIS)에 끼워 넣는 동작 (기존 Electron 런처 build/installer.nsh와 같은 정리 규칙).
; 제거할 때:
;  - 업데이트 설치 파일 폴더: 항상 지운다.
;  - 게임 파일(instances, meta, runtime, 옛 모양의 game = 월드 세이브·모드·스크린샷·게임 본체·런처 전용 Java): 물어보고, 기본은 "아니요".
;    위치는 런처가 레지스트리(HKCU\Software\MyLauncher-Web의 LibraryRoot)에 적어 둔다. 위치를 못 읽거나 이상하면 아무것도 지우지 않는다.
;  - 설정·로그인 정보(%APPDATA%\MyLauncher-Web): 따로 물어보고, 기본은 "아니요".
; 조용히 제거(/S)할 때는 "아니요"로 답한 것으로 친다.

; 설치할 때:
;  - 옛 Electron판 런처(appId com.kindeo.mylauncherweb)가 깔려 있으면 먼저 조용히 제거한다 (--updated: 게임 파일·설정·로그인은 그대로 둔다).
;    그래야 Electron판의 자동 업데이트로 이 설치 파일이 실행돼도 런처가 두 개 남지 않는다.
;  - 업데이트 설치(--force-run)로 조용히 실행됐으면 설치 뒤에 새 런처를 켠다 (Electron판 업데이트는 이 값을 넘겨 준다).
Var MlOldDir
Var MlOldUninstaller
Var MlTmp

; 옛 Electron판(electron-builder) 설치 폴더에서 그 프로그램이 설치하는 파일만 지운다 (폴더째 지우지 않는다).
; 이름은 실제 Electron판 설치 모양(win-unpacked)에서 뽑았다. 모르는 파일·폴더(사용자가 넣은 것 등)는 하나도 지우지 않고,
; 하위 폴더(locales, resources)와 설치 폴더는 비어 있을 때만 지워진다(RMDir에 /r 없음).
; 호출하는 쪽이 "Electron 앱 폴더가 맞다"고 확인한 뒤에만 부른다. 설치 폴더 자체의 정리는 호출하는 쪽에서 한다.
!macro MlWipeOldElectron DIR
  Delete "${DIR}\MyLauncher-Web.exe"
  Delete "${DIR}\MyLauncher-Web_wer.dll"
  Delete "${DIR}\chrome_100_percent.pak"
  Delete "${DIR}\chrome_200_percent.pak"
  Delete "${DIR}\resources.pak"
  Delete "${DIR}\icudtl.dat"
  Delete "${DIR}\snapshot_blob.bin"
  Delete "${DIR}\v8_context_snapshot.bin"
  Delete "${DIR}\d3dcompiler_47.dll"
  Delete "${DIR}\dxcompiler.dll"
  Delete "${DIR}\dxil.dll"
  Delete "${DIR}\ffmpeg.dll"
  Delete "${DIR}\libEGL.dll"
  Delete "${DIR}\libGLESv2.dll"
  Delete "${DIR}\vk_swiftshader.dll"
  Delete "${DIR}\vk_swiftshader_icd.json"
  Delete "${DIR}\vulkan-1.dll"
  Delete "${DIR}\LICENSE.electron.txt"
  Delete "${DIR}\LICENSES.chromium.html"
  Delete "${DIR}\LICENSE"
  Delete "${DIR}\version"
  Delete "${DIR}\locales\*.pak"
  RMDir "${DIR}\locales"
  Delete "${DIR}\resources\app.asar"
  Delete "${DIR}\resources\app-update.yml"
  Delete "${DIR}\resources\elevate.exe"
  RMDir "${DIR}\resources"
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; electron-builder는 appId로 정해지는 고정 열쇠(GUID)에 설치 위치를 적어 둔다.
  ReadRegStr $MlOldDir HKCU "Software\343d23a3-f041-5f1d-8450-245a469471bc" "InstallLocation"
  ${If} $MlOldDir != ""
    ; 드라이브 글자로 시작하는 전체 경로일 때만 믿는다.
    StrCpy $MlTmp $MlOldDir 1 1
    ${If} $MlTmp == ":"
      StrCpy $MlOldUninstaller "$MlOldDir\Uninstall MyLauncher-Web.exe"
      ${If} ${FileExists} "$MlOldUninstaller"
        DetailPrint "이전 버전(Electron판) 런처를 정리하는 중..."
        ; _?= 는 맨 끝에 둔다 (제거가 끝날 때까지 기다리게 하는 옵션).
        ExecWait '"$MlOldUninstaller" /S /KEEP_APP_DATA /currentuser --updated _?=$MlOldDir'
      ${EndIf}
      ; 옛 제거 프로그램이 파일이 사용 중이라며 중간에 멈추는 일이 있었다 (시험에서 확인).
      ; 앱 파일이 아직 남아 있으면 설치 폴더만 직접 지운다. 게임 파일·설정·로그인(%APPDATA%, 레지스트리 LibraryRoot)은 건드리지 않는다.
      ; 앱 폴더로 확실한 곳(Electron 실행 파일과 resources 폴더가 있는 곳)에서만, 그 앱이 설치한 파일만 지운다.
      ; 모르는 파일이 있으면 그대로 남고 폴더도 남는다(폴더째 지우지 않음).
      ${If} ${FileExists} "$MlOldDir\MyLauncher-Web.exe"
      ${AndIf} ${FileExists} "$MlOldDir\resources\*.*"
        DetailPrint "이전 버전 파일을 직접 지우는 중..."
        !insertmacro MlWipeOldElectron "$MlOldDir"
      ${EndIf}
      Delete "$MlOldUninstaller"
      RMDir "$MlOldDir" ; 비어 있을 때만 지워진다
      ; 레지스트리 정리는 폴더가 비었는지가 아니라 옛 실행 파일이 없어졌는지로 정한다(모르는 파일이 남아도 옛 앱은 지워진 것).
      ${IfNot} ${FileExists} "$MlOldDir\MyLauncher-Web.exe"
        DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\343d23a3-f041-5f1d-8450-245a469471bc"
        DeleteRegKey HKCU "Software\343d23a3-f041-5f1d-8450-245a469471bc"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Windows '설치된 앱' 목록이 잘 알아보도록 제거 정보를 다른 앱과 같은 모양으로 다시 적는다 (따옴표 없는 경로, 설치 날짜, 버전 숫자, 조용히 제거 명령).
  ; 값 이름·위치는 Tauri 기본 설치 파일이 쓰는 UNINSTKEY와 같다.
  !define MlUninstKey "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCTNAME}"
  ${GetTime} "" "L" $0 $1 $2 $3 $4 $5 $6
  WriteRegStr SHCTX "${MlUninstKey}" "InstallDate" "$2$1$0"
  WriteRegStr SHCTX "${MlUninstKey}" "InstallLocation" "$INSTDIR"
  WriteRegStr SHCTX "${MlUninstKey}" "DisplayIcon" "$INSTDIR\${MAINBINARYNAME}.exe"
  WriteRegStr SHCTX "${MlUninstKey}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr SHCTX "${MlUninstKey}" "Version" "${VERSION}.0"
  WriteRegStr SHCTX "${MlUninstKey}" "VersionMajor" "${VERSIONMAJOR}"
  WriteRegStr SHCTX "${MlUninstKey}" "VersionMinor" "${VERSIONMINOR}"
  !undef MlUninstKey

  ; 바로가기 이름 바꾸기: 예전에는 내부 이름(MyLauncher-Web)으로 만들었다. 이 런처의 바로가기이면 새 이름(MyLauncher)으로 바꾼다.
  ; 바꿔도 바탕화면·시작 메뉴의 위치는 그대로다. (시작/작업 표시줄 고정은 Windows가 따로 기억해서 이름이 안 바뀌면 고정을 한 번 해제하고 다시 고정해야 할 수 있다.)
  SetShellVarContext current
  !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 1
    ${IfNot} ${FileExists} "$DESKTOP\${SHORTCUTNAME}.lnk"
      Rename "$DESKTOP\${PRODUCTNAME}.lnk" "$DESKTOP\${SHORTCUTNAME}.lnk"
    ${Else}
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
  !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 1
    ${IfNot} ${FileExists} "$SMPROGRAMS\${SHORTCUTNAME}.lnk"
      Rename "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$SMPROGRAMS\${SHORTCUTNAME}.lnk"
    ${Else}
      Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
  ; '설치된 앱' 목록에 보이는 이름도 같게
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${SHORTCUTNAME}"

  ; 조용히(/S) 또는 진행 창만(/P, Electron판의 --updated) 실행됐을 때만 본다.
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
    ${GetOptions} $CMDLINE "--force-run" $MlTmp
    ${IfNot} ${Errors}
      nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  SetShellVarContext current
  ; 예전 이름(MyLauncher-Web)의 바로가기가 남아 있으면 이 런처의 것일 때만 지운다.
  !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 1
    Delete "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
  !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 1
    Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  ${EndIf}
  RMDir /r "$TEMP\mylauncher-web-installer"

  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "게임 파일도 함께 삭제할까요?$\n$\n모든 인스턴스의 월드 세이브, 모드, 스크린샷이 함께 지워지고 되돌릴 수 없어요.$\n'아니요'를 누르면 게임 파일은 그대로 남겨요." /SD IDNO IDNO mlSkipGame
    ReadRegStr $0 HKCU "Software\MyLauncher-Web" "LibraryRoot"
    ; 드라이브 글자로 시작하는 전체 경로(예: D:\...)일 때만 믿는다.
    StrCpy $1 $0 1 1
    ${If} $1 != ":"
      MessageBox MB_OK|MB_ICONEXCLAMATION "게임 폴더 위치를 알 수 없어서 게임 파일은 지우지 않았어요.$\n런처 데이터 폴더 아래의 게임 폴더를 직접 지워 주세요." /SD IDOK
      Goto mlSkipGame
    ${EndIf}
    RMDir /r "$0\instances"
    RMDir /r "$0\meta"
    RMDir /r "$0\game" ; 2.0 이전 모양의 게임 폴더 (옮기지 못하고 남았을 때)
    RMDir /r "$0\runtime"
    RMDir /r "$0\backgrounds" ; 홈 배경 (런처가 복사해 둔 사진·동영상)
    RMDir "$0" ; 비어 있을 때만 지워진다
    DeleteRegKey HKCU "Software\MyLauncher-Web"
  mlSkipGame:

  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "설정과 로그인 정보도 함께 삭제할까요?$\n$\n'아니요'를 누르면 나중에 다시 설치했을 때 설정과 로그인이 그대로 남아 있어요." /SD IDNO IDNO mlSkipSettings
    RMDir /r "$APPDATA\MyLauncher-Web"
  mlSkipSettings:
!macroend
