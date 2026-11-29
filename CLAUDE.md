# MyLauncher 2.x (Tauri 2 + React + Rust) 개발 지침

## 기본 원칙
- 나는 코딩 초보자이며 한국어를 쓴다. 답변은 쉽고 짧게, 결과를 먼저.
- 작업 전에 간단한 계획을 설명하고 확인을 받는다.
- 실제로 실행·시험하지 않은 기능은 완료라고 말하지 않는다. 확인한 것과 못 한 것을 나눠 보고한다.
- 허락 전에는 Git 커밋이나 버전 변경을 하지 않는다.
- 서명 비밀 열쇠(`*.pem` 등), CurseForge API 열쇠, 실제 계정 정보는 읽거나 저장하지 않는다.

## 목표
기존 런처 `../MyLauncher - rust`(MyLauncher-Web 1.1.x, 1.20.1 + Forge 고정)를 바탕으로, 프리즘 런처·CurseForge 앱처럼
**여러 마인크래프트 버전·모드 로더·모드팩**을 쓸 수 있는 런처를 만든다.
- 기존 폴더들(`../MyLauncher - *`)은 읽기만 한다. 수정하지 않는다.
- **기존 런처(MyLauncher-Web 1.x)의 다음 버전(2.x)**이다. 같은 이름(`MyLauncher-Web`, 바로가기 `MyLauncher`)·식별자(`com.kindeo.mylauncherweb.tauri`)·
  실행 파일 이름(`mylauncher-tauri`, tauri.conf의 mainBinaryName)·데이터 폴더·릴리스 저장소·서명을 쓴다. 1.x가 업데이트로 받아 같은 자리에 덮어 설치한다.
  이 이름·식별자·폴더·서명 머리말을 바꾸면 기존 사용자의 업데이트가 끊긴다. 바꾸지 않는다.
- 데이터 `%APPDATA%\MyLauncher-Web`, 게임 `%LOCALAPPDATA%\MyLauncher-Web`(기록 파일 library-location.json). 계정·설정 파일은 1.x와 같은 모양이라 그대로 이어 쓴다.
- 1.x의 게임 폴더(`<게임 폴더>/game`)는 2.x를 처음 켤 때 `game/layout_upgrade.rs`가 새 모양으로 옮긴다
  (versions·libraries·assets → meta, 나머지 → instances/rpg-server). 같은 이름이 이미 있으면 덮어쓰지 않고 남긴다.
- 시험할 때는 환경 변수 `MYLAUNCHER_USER_DATA=임시폴더`(또는 `--user-data-dir=`)로 실제 데이터를 건드리지 않는다. 이때 게임 폴더도 그 안의 `library`가 된다.

## 폴더 모양 (게임 쪽)
```
<게임 폴더>/meta       게임 본체(versions)·라이브러리(libraries)·에셋(assets). 모든 인스턴스가 같이 쓴다.
<게임 폴더>/instances  인스턴스마다 폴더 하나: instance.json + mods, config, saves, screenshots …
<게임 폴더>/runtime    런처 전용 Java. 필요한 종류(java-runtime-gamma 등)마다 폴더 하나.
```
- **인스턴스** = 마인크래프트 버전 + 모드 로더 + 자기만의 게임 폴더. `game/instance.rs`.
- `library::game_dir()`은 **지금 고른 인스턴스**의 폴더다. 그래서 모드·셰이더·스크린샷·백업·용량 같은 기존 기능은 고른 인스턴스에 대해 동작한다.
- 기본 인스턴스 `rpg-server`(1.20.1 + Forge 47.4.26)는 서버 모드 목록(rpg-mod-core의 manifest.json)으로 자동 관리되고 지울 수 없다.
  서버 Forge 버전이 바뀌면 `game/install.rs`의 MC_VERSION·FORGE_VERSION·지문(sha1)·크기를 같이 바꾼다 (켤 때 기본 인스턴스가 따라간다).
- 서버 모드 동기화는 기본 인스턴스에서만 동작한다. 권장 메모리 안내는 기본 인스턴스(서버 목록)와 FTB 모드팩 인스턴스(`recommended_ram`)에서 동작한다.
- 충돌 안내·문제 보고는 **마지막으로 게임을 시작한 인스턴스** 기준이다(`game/mod.rs`의 `last_instance`).

## 구조
- `src/` React + TypeScript
  - **홈 = 고른 인스턴스 화면** `pages/HomePage.tsx`: 위쪽 탭(개요·모드·리소스 팩·셰이더 팩·월드·스크린샷·버전·설정). 개요는 배경 사진·큰 제목·소식, 나머지 탭은 사진 위에 뜬 판(`home-panel`)에 `pages/instances/InstanceTabs.tsx`의 `InstanceTabBody`를 그린다. 다른 화면에서 탭을 열 때는 `playFlow.openInstanceManage(id, tab)`(고르고 홈으로 간 뒤 `mylauncher:home-tab`).
  - **찾기** `pages/FindPage.tsx`(왼쪽 메뉴 맨 위): 모드팩·모드·리소스 팩·셰이더 팩을 한 화면에서 찾는다. 왼쪽은 종류·받을 곳·넣을 인스턴스·정렬·필터, 오른쪽은 결과 → 상세(버전·받기). 모드팩은 새 인스턴스로(진행은 모든 인스턴스 카드, `mylauncher:pack-started`), 나머지는 고른 인스턴스에 넣는다(받은 뒤 `mylauncher:inst-files`로 열린 탭이 다시 읽는다). 다른 화면에서 열 때는 `playFlow.openFind({ kind, id })`. 글자(정렬·분류 한국어·지원 버전 줄)는 `pages/find/labels.ts`.
  - `pages/InstancesPage.tsx`: **모든 인스턴스** 화면 (카드 목록·만들기, 모드팩 찾기·불러오기·업데이트·직접 받을 파일). 카드의 "관리"는 홈의 탭을 연다. 모양은 `styles/css/instances.css`.
    창·부품은 `pages/instances/`: `CreateDialog`(새 인스턴스), `parts`(아이콘·⋯ 메뉴·진행 막대·확인 창), `types`(자료 모양).
    홈의 탭 내용(아래 "인스턴스 관리 화면")도 여기: `InstanceTabs`(탭 목록 + 버전 탭 + `InstanceTabBody`), `VersionPicker`(버전·로더 고르기, 새 인스턴스 창과 같이 씀), `ModsTab`, `PacksTab`(리소스 팩·셰이더 팩), `WorldsTab`, `ShotsTab`, `SettingsPanel`(인스턴스별 설정), `useFileDrop`(끌어다 놓기).
  - 처음 켤 때 설정 화면: `pages/SetupWizard.tsx`(모양은 `styles/css/setup.css`). 외관 → 게임 폴더 → 계정. 처음 쓰는 사람은 세 단계, 예전 버전에서 업데이트한 사람은 외관만.
    무엇을 보일지는 Rust `core/first_run.rs`가 켤 때(게임 폴더·설정 파일이 생기기 전에) 정해 데이터 폴더의 `first-run.json`에 적는다. 설정 화면이 떠 있는 동안 "바뀐 점" 팝업은 미뤘다가 끝난 뒤 띄운다.
  - **서버 모드** = RPG 서버 인스턴스의 홈 › 모드 탭: `pages/ModsPage.tsx`(+`pages/mods/` 줄·셰이더 탭, `InstanceTabBody`가 서버 인스턴스일 때 그린다), 목록 정보는 `lib/modsStore.ts`. 홈은 고른 인스턴스만 보여 주므로 켜기·끄기·받기가 바로 된다 (따로 있던 서버 모드 화면·읽기 전용 보기는 없앴다).
    RPG 서버 개요에만 서버 상태 알약(`HomePills.ServerPill`이 스스로 숨는다)·소식·패치노트 링크가 있다. 다른 인스턴스의 개요는 오른쪽에 요약(`HomePage.OverviewCards`: 모드·팩·월드·스크린샷 개수, 누르면 그 탭).
    왼쪽 아래 ↻와 왼쪽 줄의 RPG 아이콘 빨간 점은 다른 인스턴스를 골라 둔 동안에도 RPG 서버 모드에 받을 게 있으면 켜진다(`playFlow.refreshServerDot` → `playStore.setServerPending`).
    다른 인스턴스의 모드·스크린샷은 홈(인스턴스 화면)의 탭에서만 다룬다 (따로 있던 스크린샷 화면은 없앴다).
  - 인스턴스 카드의 "플레이"는 `lib/playFlow.ts`의 `playInstance(id)`(바꾸고 홈으로 가서 플레이 바의 큰 버튼과 같은 일).
  - `pages/LogPage.tsx`·`PatchnotesPage.tsx`·`SettingsPage.tsx`(+`pages/settings/` 탭별 파일)·`ModsPage.tsx`: React로 다시 쓴 옛 화면 (로그 줄은 `lib/logStore.ts`, 설정 값은 `lib/settingsStore.ts`, 모드 목록은 `lib/modsStore.ts`(결과 모양은 `lib/modTypes.ts`: Rust `mods/list.rs`·`shaders.rs`가 보내는 모양과 같이 고친다), 공지는 `lib/newsStore.ts`, 서버 상태·연결 진단은 `lib/statusStores.ts`, 로그인한 계정·스킨은 `lib/accountStore.ts`, 플레이 바에 보일 모양·런처 업데이트 상태는 `lib/playStore.ts`(무엇을 보일지는 `lib/playFlow.ts`가 정한다), "내 버전" 정보는 `lib/launcherInfo.ts`). 설정 화면의 "버전 골라서 설치" 칸은 `settings/VersionInstallCard.tsx`.
  - 그 밖의 `pages/`(홈), `dialogs/`, `layout/`: 기존 런처 화면을 React로 옮긴 것. 게임 시작 안내 창(`BackupDialog`·`MemoryDialog`·`WhatsnewDialog`·`CrashDialog`)은 React가 그리고, 언제 띄울지는 `lib/playFlow.ts`가 `lib/playDialogs.ts`로 요청한다. 로그 화면의 "문제 보고"(`lib/problemReport.ts`)도 React.
  - `components/`: 여러 화면에서 같이 쓰는 React 부품 (`QuickFind.tsx`: 빠른 찾기 Ctrl+K·제목 줄 버튼 — 인스턴스 바꾸기·탭·화면·할 일, `RamSlider.tsx`: 메모리 슬라이더(전체 설정·인스턴스 설정이 같이 씀), `Dropdown.tsx`: 고르기 목록, `NewsPanel.tsx`: 홈의 소식 패널, `HomePills.tsx`: 서버 상태·연결 상태 알약, `HeroSlides.tsx`: 홈 배경 슬라이드, `AccountMenu.tsx`: 홈의 계정 칩·메뉴, `PlayBar.tsx`: 홈 하단 플레이 바, `UpdatePill.tsx`: 런처 업데이트 알약). 공지 크게보기·전체 소식 창은 `dialogs/NewsDialogs.tsx`, 공지 정보는 `lib/newsStore.ts`.
  - `lib/`: 작은 도우미. `tauri.ts`(Rust 부르기), `ui.ts`, `format.ts`(크기·날짜·메모리 글자), `logStore.ts`(로그 줄), `settingsStore.ts`(설정 값·저장), `launcherInfo.ts`(옛 코드 → React 정보), `menuKeys.ts`(메뉴 키보드 조작), `usePresence.ts`(닫힐 때 애니메이션이 끝난 뒤 숨기기).
  - 왼쪽 줄(`layout/Sidebar.tsx`)의 인스턴스 아이콘 목록은 `layout/InstanceRail.tsx`: 누르면 그 인스턴스를 고르고 홈을 연다(`playFlow.openInstance`, "보고 있는 것 = 플레이할 것"). RPG 서버는 맨 위. ＋ 메뉴는 `playFlow.openNewInstance(kind)` → 인스턴스 화면이 `mylauncher:new-instance`를 받아 창을 띄운다. 목록이 바뀌면 인스턴스 화면이 `mylauncher:instances`를 보낸다. 화면 다시 만들기 계획은 `docs/redesign-plan.md`.
  - `bridge/launcher.ts`: `window.launcher` 창구. 인스턴스 화면·홈이 `lib/playFlow.ts`의 `instanceChanged()`를 불러 홈의 버전 줄·플레이 버튼·모드 목록을 맞춘다.
  - `src/styles/theme.css`(색·글자 변수) + `src/styles/css/*.css`(화면 모양, 불러오는 순서는 `main.tsx`). 움직임은 `motion.css`(위쪽은 기본, 아래쪽 "움직임 조정" 층이 그 위를 덮는다), `tauri.css`는 직접 그리는 제목 줄 버튼만. 색은 `theme.css`의 변수에서만 정한다. 글자 굵기는 600 이하, 간격은 4px 눈금(2px 허용), 글자 크기는 12·13·14·16·20·24·32·34만 쓴다. 유리 효과(반투명 + 흐림)는 사진 위에 올라가는 홈 화면에만 쓴다.
- `src-tauri/src/`
  - `core/` 경로·JSON 파일·로그·인터넷·DPAPI·트레이·오류 기록·버전 비교
  - `account/` 로그인·스킨
  - `game/`: `instance.rs`(인스턴스), `versions.rs`(고를 수 있는 버전 목록), `install.rs`(본체 + Forge·NeoForge·Fabric·Quilt 설치),
    `java.rs`(버전에 맞는 Java), `launch.rs`(실행 명령, 옛 버전 minecraftArguments 포함), 설정·백업·스크린샷·문제 보고·용량
  - `packs/`: 모드팩. `mod.rs`(설치 흐름·경로 검사·검색 필터 검사 `Filters`), `modrinth.rs`, `curseforge.rs`
  - `mods/`: 서버 모드 동기화 (기본 인스턴스 전용: `list.rs`·`sync.rs` 등) + 인스턴스 관리 화면용 (`instance_mods.rs`, `instance_packs.rs`, `modrinth_find.rs`, `curseforge_find.rs`)
  - `game/instance_files.rs`: 관리 화면의 월드(백업·지우기)·스크린샷 탭
  - `home/`: 소식·패치노트·서버 상태
  - `update/`: 런처 업데이트. `mod.rs`, `manifest.rs`(서명된 목록), `config.rs`(서명된 원격 설정), `pending.rs`(받아 둔 업데이트·되돌리기)
- `scripts/`: `release.mjs`(릴리스 한 번에), `sign-update.mjs`, `make-changelog.mjs`, `make-manifest.mjs`, `make-remote-config.mjs`
- `installer/`: 처음 설치용 **설치 프로그램** `MyLauncher-Setup.exe`(따로 만든 작은 Tauri 앱, 창 640×420). 런처를 품지 않고, 서명된 목록(latest.json)에서
  최신 **정식** 설치 파일을 받아 지문·서명을 확인한 뒤 `/S /D=폴더`로 조용히 실행한다. 업데이트용 설치 파일(`MyLauncher-Web-Tauri-Setup.exe`)·이름·서명은 그대로다.
  화면 `installer/src`(Rust 부르기는 `api.ts`만), Rust `installer/src-tauri/src`(`net.rs` 받기·서명, `win.rs` 레지스트리·폴더). 명령: `npm run setup:dev`·`setup:build`·`setup:typecheck`, 시험은 `cd installer/src-tauri && cargo test`.
  공개키·서명 머리말·허용 주소가 `update/`와 `installer/src-tauri/src/net.rs` 두 곳에 있다. 고칠 때 둘 다.

## 인스턴스 관리 화면 (홈의 탭)
- 홈 위쪽 탭(모드·리소스 팩·셰이더 팩·월드·스크린샷·버전·설정). 모든 명령이 **인스턴스 id를 받아** 고른 인스턴스와 상관없이 그 인스턴스 폴더에서 동작한다.
- 기본(서버) 인스턴스는 서버 목록이 버전·모드를 정하므로 버전 바꾸기·모드 받기·추가를 막는다 (버전 탭은 숨기고, 모드 탭은 서버 모드 화면(골라 쓰는 모드 켜고 끄기·받기)이고 모드 받기·추가는 Rust도 거부). 리소스·셰이더 팩은 내가 넣은 것만 넣고 지울 수 있다(서버가 받은 팩은 못 지움). 월드·스크린샷·설정은 쓸 수 있다.
- 모든 인스턴스의 "관리"로 열 때의 탭은 `InstanceTabs.defaultTab`: 모드를 쓰는 인스턴스는 모드, 바닐라·서버 인스턴스는 월드.
- 게임이 켜져 있거나 받는 중에는 파일을 바꾸는 명령(버전 바꾸기, 모드/팩 켜기·지우기·추가·받기, 세계 지우기·백업)을 거부한다.
- 지우기는 모두 휴지통 (인스턴스 통째 지우기도 `system::move_dir_to_trash_warn`: 휴지통보다 커서 영구 삭제될 때는 윈도우가 먼저 묻는다). 켜기/끄기는 파일 이름 끝 `.disabled`. 추가는 복사(같은 이름은 덮어쓰지 않음). 화면에서 온 파일·세계 이름은 믿지 않고 목록에 있는 것만 쓴다.
- 버전 바꾸기(`instance_change_version`)는 `version_id`를 지워 다음 실행 때 새 버전을 받게 한다. 모드·월드 파일은 건드리지 않는다.
- 찾아서 받기: Modrinth(열쇠 없음)·CurseForge(열쇠 필요, `curseforge_find.rs`). 인스턴스의 마인크래프트 버전·로더에 맞는 것만. 정렬 5가지(relevance·downloads·follows·newest·updated)와 분류 필터(Modrinth는 여러 개, CurseForge는 하나). 모드는 필수 의존 모드도 받는다(최대 25개). 지문(sha1)·정해진 서버(cdn.modrinth.com, forgecdn)만.
  이미 들어 있는 모드는 Modrinth는 파일 지문 조회로, CurseForge는 파일 이름으로만 안다. 모드 업데이트 확인(`inst_mods_check_updates`)은 Modrinth 전용.
- 찾기 화면의 모드팩도 같은 정렬·필터(마인크래프트 버전·로더·분류)를 쓴다 (`packs_search`의 `Filters`). FTB는 정렬·필터 없음.
- 분류 이름·정렬값 한국어는 `pages/find/labels.ts`의 `CATEGORY_LABEL`·`SORTS`. Rust가 보내는 모양은 `pages/instances/types.ts`와 같이 고친다.

## 모드 로더 설치 방식
- Forge·NeoForge: 공식 설치 프로그램을 `--installClient`로 실행. 지문(sha1)은 maven의 `.sha1` 파일 (서버용 버전은 코드에 고정).
  아주 옛 방식의 Forge 설치 프로그램(1.12.2 초기 이하)은 아직 지원하지 않는다.
- Fabric·Quilt: 공식 메타 서버의 버전 정보(profile json)를 저장하고 라이브러리를 받는다 (허용된 maven 서버만).
- Java: 버전 정보의 `javaVersion.component`대로 Mojang 런처 전용 Java를 받는다. 직접 고른 Java는 그 버전에 맞을 때만 쓴다.
  직접 고르는 Java는 **버전별 칸**(8·17·21·25, 설정 `javaPaths`)이다. 게임이 필요로 하는 버전 → 칸은 `settings::java_slot`(8 이하→8, 17 이하→17, 21 이하→21, 그 위→25).
  쓰는 순서(`settings::JavaPrefs::for_need`): 인스턴스 설정의 Java → 그 버전의 칸 → 예전에 고른 Java(`javaPath`, 모든 버전용) → 런처 전용 Java. 칸은 고를 때 그 버전과 **같은 Java인지** 실행해서 확인한다. Java 칸은 화면의 일반 설정 저장(`apply_changes`)으로 바뀌지 않고 `settings_pick_java(slot)`·`settings_reset_java(slot)`로만 바뀐다. 칸 목록(JAVA_SLOTS)은 `settings.rs`와 `MemoryPanel.tsx` 두 곳.
  인스턴스 설정 탭(`SettingsPanel`)은 저장하지 않은 변경이 있으면 저장 줄에 알리고, 바뀐 게 없으면 저장 버튼을 끈다.

## 모드팩
- Modrinth(열쇠 필요 없음), CurseForge(API 열쇠 필요), FTB(열쇠 필요 없음, `packs/ftb.rs`), 파일 불러오기(.mrpack, CurseForge zip, 프리즘 런처·MultiMC가 내보낸 zip).
  인스턴스 목록 화면에 .mrpack/.zip을 끌어다 놓아도 같은 방식으로 설치한다 (`packs_import_path`, 관리 화면·창이 열려 있을 때는 그쪽이 받는다).
- ATLauncher·Technic·FTB Legacy·FTB 앱 가져오기는 아직 없다.
- 직접 받을 파일(`packs/manual.rs`): 목록을 `.mylauncher-manual.json`에 적고, 다운로드 폴더에서 지문이 맞는 파일을 찾아 복사한다.
- 인스턴스별 설정(`instance.rs`의 Overrides): 메모리·창 크기·Java·JVM 인자·서버 자동 접속 주소(서버 인스턴스가 아닌 인스턴스용, 마인크래프트 1.20+). 적어 둔 항목만 전체 설정을 덮어쓰고, 검사는 전체 설정과 같은 규칙(`settings::normalize`)을 쓴다.
- 모드 정보(`mods/meta.rs`)는 Forge·NeoForge·Fabric·Quilt jar를 읽고, 기억 파일은 인스턴스마다 따로 둔다(`mod-meta/<id>.json`).
- CurseForge 열쇠: 빌드할 때 환경 변수 `CURSEFORGE_API_KEY`, 또는 데이터 폴더의 `curseforge-api-key.txt`. 코드·Git·로그에 넣지 않는다.
- 받는 주소는 https의 정해진 서버만, 파일 경로는 인스턴스 폴더 밖으로 못 나간다, 지문(sha1) 확인.
- CurseForge에서 만든 사람이 외부 받기를 막은 파일은 우회하지 않고 "직접 받을 파일"로 안내한다.
- 모드팩이 넣은 파일 목록은 인스턴스의 `.mylauncher-pack.json`에 적는다 (모드팩 업데이트 때 없어진 파일만 지우려고).

## 업데이트 (런처)
- 서명 확인(Ed25519)·서명된 목록·예비 서버·서명 머리말(`MyLauncher-Web update/manifest/config`)·열쇠는 1.x와 같다.
- 릴리스 저장소 `kindeo8989/mylauncher-releases`, Supabase 경로 `releases/`, 설치 파일 이름 `MyLauncher-Web-Tauri-Setup.exe` (1.x와 같다).
- 켤 때 업데이트: 시작 창에서 확인(최대 6초)하고, 새 버전이 있으면 진행률을 보여 주며 받아(최대 2분) 바로 설치한 뒤 다시 켠다. 오래 걸리거나 실패하면 그냥 켜고, 받기는 뒤에서 계속한다(`update-ready.json`). 받아 둔 것은 다음에 켤 때 지문·서명을 다시 확인한 뒤 바로 설치한다.
- 되돌리기: 새 버전이 두 번 연속 화면을 띄우지 못하면 다음에 켤 때 이전 버전으로 되돌릴지 묻는다 (`update-pending.json`). 되돌린 버전은 자동 업데이트에서 건너뛴다 (`update-blocked.json`).
- 모드팩 업데이트는 런처 업데이트와 별개로 인스턴스 화면에서 인스턴스마다 확인한다.

## 실행·시험·배포
- 개발: `npm run tauri dev` (또는 `npx vite --port 1420` + `src-tauri\target\debug\mylauncher-next.exe`. 개발용 실행 파일 이름만 Cargo 이름을 따르고, 설치판은 `mylauncher-tauri.exe`)
- 시험: `npm test` (화면 시험 → Rust 시험), 타입 검사 `npm run typecheck`
- 실제 서버 확인 시험(평소엔 건너뜀): `cd src-tauri && cargo test live_ -- --ignored --nocapture` (버전 목록·Modrinth·CurseForge·업데이트 목록)
- 개발용 빌드에서만: `MYLAUNCHER_TEST_OFFLINE=이름`이면 로그인 없이 시험용 계정으로 게임 실행을 확인한다.
- 시험용 화면 조작: `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`로 켜고 CDP로 붙는다.
- 버전 이름 규칙: 시험판은 `2.1.0-beta.N`(채널 test), 정식은 숫자만 `2.1.0`(채널 stable). 같은 숫자로 시험판·정식을 따로 만들면 자동 업데이트가 건너뛰므로 `release.mjs`가 어긋나면 멈춘다. 시험판 파일을 그대로 정식으로 낼 때는 숫자만 쓰고 stable로 낸다. 실제 구별은 GitHub "시험판" 표시가 아니라 latest.json의 channel이다. 시험판은 Supabase에 설치 파일을 올리지 않는다.
- 릴리스: `docs/release-notes/release-notes-<버전>.md`를 쓴 뒤 `npm run release -- <비밀키.pem> [stable|test]` → 파일 확인 → 같은 명령에 `--publish`.
  (비밀키는 이 PC에서만 쓴다. GitHub Actions에는 넣지 않는다.)
- 버전 올리기: `npm run version:set -- <새 버전>` (허락 전에는 바꾸지 않는다)

## 주의
- 제목 줄 높이: `theme.css --titlebar-height`와 `main.rs TITLEBAR_HEIGHT`가 같아야 한다 (31).
- 설치 프로그램 틀(`src-tauri/nsis/installer.nsi`)은 Tauri 기본 틀의 복사본이다. Tauri CLI를 올릴 때는 `docs/nsis-template.md` 절차로 다시 합친다. 바로가기 이름은 `MyLauncher`.
- 게임 시작·받기 흐름과 인스턴스 바뀜 처리는 `src/lib/playFlow.ts`(TypeScript, 다른 코드와 같은 엄격한 설정). Rust가 JSON으로 보내는 값은 `any`로 두지 않고 받는 쪽에서 모양을 적는다 (`lib/modTypes.ts`, `lib/statusStores.ts`, `lib/newsStore.ts`; Rust가 보내는 모양과 같이 고친다). 켤 때 한 번 할 일은 `startPlay()`에 두고 App.tsx가 화면을 그린 뒤 부른다. 단, `public/theme.js`는 첫 화면 전에 적용해야 해서 일반 JS로 둔다. package.json에 `"type": "module"`을 넣지 않는다.
- 진행률 줄의 단계 이름("게임 파일 받는 중", "모드 로더 설치 중", "모드팩 받는 중" …)은 Rust와 `src/lib/playFlow.ts` 두 곳에 있다. 고칠 때 둘 다.
- 버전 비교 규칙은 `src/lib/version.ts`와 `core/version.rs` 두 곳에 있다. 고칠 때 둘 다, 시험도 둘 다.
- 마인크래프트 옛 버전의 log4j 설정(`logging.client`)은 보안 패치를 겸하므로 실행 인자에서 빼지 않는다.
