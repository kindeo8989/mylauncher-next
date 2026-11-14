# 설치 프로그램 틀(NSIS) 관리

`src-tauri/nsis/installer.nsi`는 **Tauri 기본 설치 틀을 복사해서 몇 군데만 고친 것**이에요. (`tauri.conf.json`의 `bundle.windows.nsis.template`)
Tauri를 올리면 기본 틀이 바뀔 수 있어서, 고친 곳을 새 틀에 다시 넣는 절차가 필요해요.

## 기준
- 보관된 기본 틀: `src-tauri/nsis/base/installer.nsi.tauri-cli-v<버전>` (지금은 Tauri CLI 2.12.4)
- 지금 상태 보기: `node scripts/nsis-merge.mjs --status`

## 우리가 고친 곳 (51줄)
1. **바로가기 이름** — `!define SHORTCUTNAME "MyLauncher"`를 추가하고, 바로가기를 만들고 지우는 `${PRODUCTNAME}.lnk` 21곳을 `${SHORTCUTNAME}.lnk`로 바꿨어요. (내부 이름 `MyLauncher-Web`은 폴더·레지스트리·제거 정보에 그대로 써요.)
2. **`--updated` 처리** — 옛 Electron판의 자동 업데이트가 설치 파일을 `--updated`로 실행할 때, 클릭이 필요한 화면을 건너뛰고 작은 진행 창만 보여 줘요 (`/P`와 같은 방식).

나머지 동작(옛 바로가기 이름 바꾸기, 제거 때 질문, Electron 정리, 설치된 앱 이름)은 틀이 아니라 `src-tauri/installer-hooks.nsh`에 있어서 Tauri를 올려도 영향이 없어요.

## Tauri CLI를 올릴 때
1. `package.json`의 `@tauri-apps/cli`를 올리고 `npm install`.
2. `node scripts/nsis-merge.mjs <새 버전>` — 새 기본 틀을 받아서 "우리 틀 + 옛 기본 틀 + 새 기본 틀"을 합쳐 `installer.nsi.merged`를 만들어요. 충돌 수가 나와요.
3. 충돌(`<<<<<<<`)이 있으면 그 곳을 직접 고쳐요.
4. `node scripts/nsis-merge.mjs --accept <새 버전>` — 합친 결과를 적용하고 기본 틀을 새 버전으로 바꿔요.
5. `npm run tauri build`로 설치 파일을 만들고, 바로가기 이름(MyLauncher)과 Electron판에서 넘어올 때의 진행 창이 그대로인지 확인해요.
