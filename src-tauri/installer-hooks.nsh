; 설치 프로그램(NSIS)에 끼워 넣는 동작.
; 새 앱(MyLauncher-Next)은 기존 런처(MyLauncher-Web)와 따로 설치된다. 기존 런처의 파일·설정은 건드리지 않는다.
; 제거할 때:
;  - 업데이트 설치 파일 폴더: 항상 지운다.
;  - 게임 파일(instances, meta, runtime = 월드 세이브·모드·스크린샷·게임 본체·런처 전용 Java): 물어보고, 기본은 "아니요".
;    위치는 런처가 레지스트리(HKCU\Software\MyLauncher-Next의 LibraryRoot)에 적어 둔다. 위치를 못 읽거나 이상하면 아무것도 지우지 않는다.
;  - 설정·로그인 정보(%APPDATA%\MyLauncher-Next): 따로 물어보고, 기본은 "아니요".
; 조용히 제거(/S)할 때는 "아니요"로 답한 것으로 친다.
; 설치할 때:
;  - 업데이트 설치(--force-run)로 조용히 실행됐으면 설치 뒤에 새 런처를 켠다.
Var MlTmp

!macro NSIS_HOOK_PREINSTALL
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
  ; '설치된 앱' 목록에 보이는 이름
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${SHORTCUTNAME}"

  ; 조용히(/S) 또는 진행 창만(/P) 실행됐을 때만 본다.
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
  RMDir /r "$TEMP\mylauncher-next-installer"

  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "게임 파일도 함께 삭제할까요?$\n$\n모든 인스턴스의 월드 세이브, 모드, 스크린샷이 함께 지워지고 되돌릴 수 없어요.$\n'아니요'를 누르면 게임 파일은 그대로 남겨요." /SD IDNO IDNO mlSkipGame
    ReadRegStr $0 HKCU "Software\MyLauncher-Next" "LibraryRoot"
    ; 드라이브 글자로 시작하는 전체 경로(예: D:\...)일 때만 믿는다.
    StrCpy $1 $0 1 1
    ${If} $1 != ":"
      MessageBox MB_OK|MB_ICONEXCLAMATION "게임 폴더 위치를 알 수 없어서 게임 파일은 지우지 않았어요.$\n런처 데이터 폴더 아래의 게임 폴더를 직접 지워 주세요." /SD IDOK
      Goto mlSkipGame
    ${EndIf}
    RMDir /r "$0\instances"
    RMDir /r "$0\meta"
    RMDir /r "$0\runtime"
    RMDir "$0" ; 비어 있을 때만 지워진다
    DeleteRegKey HKCU "Software\MyLauncher-Next"
  mlSkipGame:

  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "설정과 로그인 정보도 함께 삭제할까요?$\n$\n'아니요'를 누르면 나중에 다시 설치했을 때 설정과 로그인이 그대로 남아 있어요." /SD IDNO IDNO mlSkipSettings
    RMDir /r "$APPDATA\MyLauncher-Next"
  mlSkipSettings:
!macroend
