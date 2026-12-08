# MyLauncher 2.x 구조 자세히 (CLAUDE.md에서 옮김. 필요한 부분만 찾아 읽는다)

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
<게임 폴더>/snapshots/store  같은 파일 합치기의 한 벌 (<sha1 앞 2자>/<sha1>). 게임 폴더 옮기기도 같이 옮긴다.
```
- **인스턴스** = 마인크래프트 버전 + 모드 로더 + 자기만의 게임 폴더. `game/instance.rs`.
- `library::game_dir()`은 **지금 고른 인스턴스**의 폴더다. 그래서 모드·셰이더·스크린샷·백업·용량 같은 기존 기능은 고른 인스턴스에 대해 동작한다.
- **RPG 서버 인스턴스** `rpg-server`(1.20.1 + Forge 47.4.26)는 서버 모드 목록(rpg-mod-core의 manifest.json)으로 자동 관리된다. **있어도 되고 없어도 된다**: 새로 설치한 사람에게는 만들지 않고(빈 홈의 추천 카드·새 인스턴스 창에서 `instance_add_server`), 1.x에서 옮겨 온 폴더가 있거나 업데이트한 사람(first-run `look`)에게는 만든다. 지우면 휴지통으로 가고 다시 저절로 생기지 않는다 (`instance.rs`의 `should_create_server`).
- **인스턴스가 하나도 없을 수 있다.** 그때 `active_id()`는 빈 글자, `active()`는 빈 바닐라 인스턴스, `game_dir()`은 `instances/.none`이다. 게임 시작은 거부하고 홈은 `EmptyHome`을 보인다. 고른 것을 쓰는 코드를 더할 때 이 경우를 살핀다.
  서버 Forge 버전이 바뀌면 `game/install.rs`의 MC_VERSION·FORGE_VERSION·지문(sha1)·크기를 같이 바꾼다 (켤 때 RPG 서버 인스턴스가 따라간다).
- 서버 모드 동기화는 기본 인스턴스에서만 동작한다. 권장 메모리 안내는 기본 인스턴스(서버 목록)와 FTB 모드팩 인스턴스(`recommended_ram`)에서 동작한다.
- 충돌 안내·문제 보고는 **마지막으로 게임을 시작한 인스턴스** 기준이다(`game/mod.rs`의 `last_instance`).

## 구조
- `src/` React + TypeScript (2026-12 화면 다시 짜기: 목업 `docs/mockup/fusion.html`, 다른 런처 조사 `docs/archive/launchers-plan.md`)
  - **위쪽 메뉴 줄** `layout/TopBar.tsx`(제목 줄을 겸한다, 높이 44): 홈 · 인스턴스 · 찾기 · 소식(안 읽음 점) … 빠른 찾기(`components/QuickFind`, Ctrl+K) · **↓ 받기와 업데이트**(`components/TasksButton`: 받는 중 + 받을 수 있는 업데이트, 인스턴스 새 버전은 `lib/updateStore.ts`, 확인하지 못한 것은 `failed`에 담아 "모두 최신"이라고 하지 않는다) · **⋯ 더 보기**(`components/MoreMenu`: 새로고침·문제 보고. 로그는 인스턴스의 로그 칸이고, 예전 로그 화면은 빠른 찾기로만 연다. "로그 보기"는 `playFlow.openLogs`) · 전체 설정 · 계정 얼굴(`AccountCard`) · 창 버튼(`layout/WindowControls`). 홈에서는 사진 위에 얹힌다(`.on-photo`). 펼치는 작은 창은 `lib/useDrop.ts`.
  - 화면 이름(`app/pages.ts`): home · instances · find · news · log · settings. 왼쪽 줄은 없다.
  - **홈 = 사진 무대** `pages/HomePage.tsx`: 고른 인스턴스의 사진(RPG는 `HeroSlides`, 나머지는 최근 스크린샷 → 기본 사진: `lib/photos.ts`), 이름(한 줄)·상태 줄(`StatusLine`)·[관리](인스턴스 화면)·플레이(`components/PlayButton` big), 아래 선반(RPG 맨 앞, 나머지는 최근 순, ←→로 고르기), 오른쪽 위 접는 소식 판.
    플레이 글자: 로그인 전 "Microsoft로 로그인" → "받고 플레이"(처음) / "업데이트 후 플레이"(서버 모드) / "플레이". 받을 게 있어도 누르면 받고 바로 켠다. 받기만은 ⌃ 메뉴. 모드팩 새 버전은 저절로 올리지 않는다.
    홈의 소식 판·소식 점은 RPG 서버가 없는 사람에게 RPG 소식을 보이지 않는다(`newsFeed.relevant`).
    선반에서 고르면 화면은 바로 바꾸고(preview) 실제 고르기(`playFlow.selectInstance`)는 멈춘 뒤 한 번. 그동안 `holdPlay`로 플레이를 막는다.
  - **인스턴스 화면** `pages/InstancesPage.tsx`(머리의 ⋯ 메뉴 `instances/InstanceMenu`: 이름 바꾸기·폴더 열기·내보내기(`instances/ExportDialog`: 형식 인스턴스 zip(프리즘)·CurseForge·Modrinth, 이름·버전, 담을 파일 트리, 저장 위치. Rust `game/instance_export.rs`: 모드는 파일 지문으로 Modrinth(sha1)·CurseForge(murmur2)에서 찾아 주소·번호로 적고 못 찾은 것은 overrides에 담는다. 개발용 `MYLAUNCHER_TEST_EXPORT_DIR=폴더`면 저장 창 없이 그 폴더에 저장)·다시 설치(모드팩이면 같은 버전 다시 받기, 아니면 게임 파일 고치기)·지우기): 왼쪽 이름 목록(찾기·정렬·묶음·바로 플레이·설치 진행), 오른쪽 `pages/instances/InstancePane.tsx`(사진 머리 + 칸 줄). 칸: 개요(`Overview`: 버전·모드 로더·로더 버전·모드 수 카드 + 모드팩 카드 [홈페이지 열기]·[보기](모드팩 상세, 윤곽선 버튼) + 할 일·월드·스크린샷) · 모드 · 리소스 팩 · 셰이더 팩 · 월드 · 스크린샷 · 로그 · 버전(모드팩이면 모드팩 버전 고르기 `PackVersionTab`, 마인크래프트 버전·로더는 모드팩이 정하므로 못 바꿈. 직접 만든 것은 `VersionTab`으로 마인크래프트 버전·로더 고르기. 서버 인스턴스는 칸 없음) · 변경내역(모드팩만, `PackChangesTab`) · 설정. 칸 목록은 `tabsFor`.
    칸 열기: `playFlow.openInstanceManage(id, tab)` → `mylauncher:inst-tab`(`{ id, tab }`, tab은 `mods`·`mods:market`·`settings:pack`처럼). 게임 중이라 고르지 못해도 볼 수는 있다(플레이만 막힘).
    새 인스턴스 창 `CreateDialog`, 파일 불러오기·끌어다 놓기, 직접 받을 파일, 모드팩 업데이트도 이 화면. `playFlow.openNewInstance(kind)` → `mylauncher:new-instance`.
  - 인스턴스 목록 `lib/instancesStore.ts`(`useInstances`, 사진·"어제"·플레이 시간 글자). 목록이 바뀌면 `mylauncher:instances`, 고른 것이 바뀌면 `mylauncher:instance`.
  - 최근 월드로 바로 들어가기 `lib/worlds.ts` → `playInstance(id, world)` → Rust `game_start`의 `world`(quickPlaySingleplayer, 마인크래프트 1.20+, 이름은 Rust가 다시 검사). 플레이 시간은 게임이 끝날 때 `instance::add_play_time`.
  - **소식** `pages/NewsPage.tsx` + `lib/newsFeed.ts`: RPG 공지(`lib/newsStore.ts`)·RPG 패치노트(`patchnotes_get` kind `server`)·런처·모드팩(kind `pack` + 인스턴스 id)을 날짜순으로. 공지 종류(Supabase category)가 `런처`면 런처 소식으로 나뉜다. 읽음 표시는 localStorage `newsRead`. 열기는 `openNews({ id | kind })`.
  - **콘텐츠 틀** `pages/instances/ContentView.tsx`: 모드·리소스 팩·셰이더 팩·월드의 설치된 목록이 같은 모양. 위에 검색칸·보기·아이콘 버튼·[받기], 아래는 폭을 다 쓰는 표(제목을 누르면 정렬, 줄을 누르면 그 아래에 자세히, 줄 끝에 켜기·휴지통). 모드는 줄 앞 체크칸으로 여러 개를 골라 켜기·끄기·휴지통(`inst_mods_set_enabled_many`·`inst_mods_delete_many`). 표는 80줄씩 이어서 그린다. 켜진 스위치는 중립색(주황은 플레이와 고른 것에만). 모드 파일 안에 그림·이름이 없으면 인터넷에서 찾은 것으로 채운다(Rust `mods/online.rs`: 파일 지문으로 Modrinth·CurseForge에 묻고 `mod-online/<id>.json`에 기억).
  - **인스턴스의 받기** `pages/instances/ContentMarket.tsx`(칸 이름 `mods:market`처럼): 모드·리소스 팩·셰이더 팩을 찾아 그 인스턴스에 넣는다. 인스턴스 화면 자리를 통째로 쓰고, 왼쪽(인스턴스 이름·종류·받을 곳·분류) + 오른쪽 목록, 누르면 상세(`find/PackDetail`에 `content`를 준 것, 그 인스턴스에 맞는 버전만). 여러 개를 누르면 차례로 하나씩 받는다. 종류·이름 비교는 `instances/content.ts`.
    `playFlow.openFind({ kind, id })`는 모드·팩이면 이 화면을 연다(모드팩만 찾기 화면). RPG 서버의 모드는 `pages/ModsPage.tsx`(같은 표 + 서버 상태 줄, 묶음마다 제목 줄, 목록 정보 `lib/modsStore.ts`), RPG 서버의 셰이더 팩(설치됨)은 `pages/mods/shaders.tsx`.
    스크린샷 칸은 `ShotsTab`. 로그 칸은 `LogsTab`(그 인스턴스의 logs·crash-reports + 런처 기록, Rust `game/instance_logs.rs`: 목록에 있는 파일만, 끝 512KB만, 비밀 글자는 문제 보고와 같이 가림). 칸 목록은 `InstanceTabs.tsx`(`InstanceTabBody`, `TABS`, `VersionTab`).
  - **인스턴스 설정** `pages/instances/InstanceSettings.tsx`: 왼쪽 메뉴 없이 한 장으로 이어서 보인다(정보[이름·버전·모드팩·폴더, 버전 [바꾸기]는 `VersionTab`을 그 자리에 펼침] · 서버(RPG만, `ServerPanel`) · 메모리·Java(JVM 인자는 접기) · 게임 창 · 서버 자동 접속(서버 인스턴스 아님) · 관리) + 오른쪽 목차(넓은 창에서만). 상자 없이 제목+선, 부품은 `settingsParts.tsx`(`Sec`·`Row`), 모양은 `styles/css/isettings.css`. 저장 버튼 없이 바꾸면 바로 저장하고 안내는 `showToast`. 이 인스턴스만 바꾼 줄에는 주황 점 + [되돌리기], 맨 위에 요약 줄 + [모두 전체 설정으로](`OWN_KEYS`). 칸 이름(`settings:memory`)은 그 묶음으로 내려간다(`START_SECTION`). 목업 `docs/mockup/instance-settings.html`.
  - **찾기(종류 고르기)**: 찾기 칸 안 왼쪽의 종류 드롭다운(모드팩·모드·셰이더 팩·리소스 팩, localStorage `findKind`, `FindBar`의 `kindPicker`)으로 바꿔 찾는다. 모드로더 필터는 모드팩·모드에만, FTB는 모드팩에만. 분류는 종류+받을 곳마다 따로 기억.
    모드팩은 아래 그대로(`packs_search`). 모드·셰이더 팩·리소스 팩은 Rust `find_search`·`find_versions`(`mods/modrinth_find.rs`, 인스턴스 없이 필터 값으로 거름, 짝 `curseforge_find.rs`). 상세는 `PackDetail`의 `find` prop(들어 있는 것 칸 없음, 필터에 맞는 버전만 + [모두 보기]).
    [받기]는 `find/TargetDialog`(넣을 인스턴스 고르기: 서버·바닐라 모드·맞는 파일 없는 인스턴스는 흐리게, 맞는 순)를 열고, 받기는 인스턴스 받기와 같은 `instances/contentInstall.ts`. `playFlow.openFind({ kind })`는 id가 없고 고른 인스턴스도 없을 때만 이 화면을 그 종류로 연다. 월드는 Rust `Kind::World`(CurseForge 17, CurseForge만): `mods/world_zip.rs`가 임시 폴더에 풀어 검사(경로 탈출·링크·크기·level.dat)한 뒤 saves로 옮기고 같은 이름은 `이름 (2)`, 버전 규칙(`world_version_ok`: 인스턴스가 더 옛 버전이면 거부, 더 새 버전이면 화면이 확인, 모르면 경고)은 `content.ts`의 `worldFit`과 같다. 월드 칸에서 받는 중 줄을 본다. 데이터 팩은 Rust `Kind::Data`(project_type datapack·CurseForge 6945, 로더는 `datapack` 파일만)이고 넣는 곳이 월드라 `inst_find_install`의 `world`(필수, `datapack_dir`가 saves 안에 실제 있는 월드만 허용 → `saves/<월드>/datapacks`)와 창의 월드 고르기(인스턴스 줄 아래 펼침). 받는 중 줄은 인스턴스의 월드 칸에 보인다.
  - **모드팩 찾기** `pages/FindPage.tsx`: 왼쪽 필터(받을 곳·버전·로더·분류, 접을 수 있음) + 오른쪽 찾기 줄과 목록(줄/카드, 아래로 내리면 이어서 받음). 받을 곳 "모두"는 Modrinth+CurseForge를 같이 찾아 섞는다(열쇠가 없으면 Modrinth만, 한쪽 분류만 고르면 그쪽만). 두 곳에 같이 있는 것은 한 줄로 합친다(`pages/find/merge.ts`: 이름이 같고 만든 사람이 같거나 설명이 똑같으면. 남는 쪽은 Modrinth, 다른 쪽은 `Found.alt`). 합친 줄은 받은 수를 사이트마다 보이고(많이 받은 순은 더한 값), [설치]·[받기]를 누르면 `find/VersionPickDialog`를 연다: 위에서 받을 곳(Modrinth|CurseForge, localStorage `pickSite`)과 고르기 칸(마인크래프트 버전·로더·종류, 처음은 모든 종류)을 고르고, 아래 표(두 곳 버전을 합친 목록, "있는 곳" 아이콘은 표시만, 가장 새 정식 버전에 "추천")에서 줄 끝 [설치]를 누른다. 고른 곳에 없는 버전은 "…에만 있어요". 두 곳에서 같은 쪽(50개씩)을 받아 합치고 쪽 넘기기(`find/list.tsx`의 `Pager`, 버전 칸과 같이 씀)는 고르기 칸 줄 오른쪽에. 마인크래프트 버전·로더는 사이트에서 거른다(`load`의 `PickQuery`). 같은 버전은 파일 지문 sha1(Rust `version_row`·`versions_out`의 `sha1`)이 같거나, 없으면 버전 번호·마인크래프트 버전·로더가 같고 올린 날이 7일 안. 인스턴스의 받기 화면도 같다. 상세는 Modrinth 쪽을 연다. 줄에 올리면 [설치](필터에 맞는 가장 새 정식 버전, 모드 로더가 여럿이면 버전 칸을 열어 고르게 한다)와 [버전 고르기], 누르면 상세. 결과마다 `provider`가 붙는다. 설치를 시작하면(파일 불러오기·끌어다 놓기도) `playFlow.packStarted`가 인스턴스 화면으로 옮겨 설치하는 모습(`instances/InstallPane`: 진행 막대 + 이번 설치의 기록)을 보이고, 끝날 때까지 보고 있으면 그 인스턴스를 고른다. 글자·분류 이름은 `pages/find/labels.ts`, 목록·필터 부품 `pages/find/list.tsx`, 찾기(섞기·이어 받기) `pages/find/useFindSearch.ts`(둘 다 받기 화면과 같이 쓴다). 보기·필터 펼침은 localStorage(`findView`·`findFilters`). 뒤로를 화면이 먼저 쓰려면 `usePageBack`(`mylauncher:back`을 막는다). 뒤로 버튼은 위쪽 줄이 아니라 화면 안에 내용과 같은 줄로 하나만 둔다(`components/BackButton`: 상세의 사진 왼쪽 위, 내려가면 칸 줄 맨 앞 · 받기 화면의 인스턴스 이름 앞 · 로그와 전체 설정의 제목 앞).
  - **모드팩 상세** `pages/find/PackDetail.tsx`: 사진 머리 + 칸(소개·들어 있는 것·바뀐 점·스크린샷·버전). 버전 칸은 50개씩 쪽으로 받아(`packs_versions`·`find_versions`·`inst_find_versions`의 `page` → `{ versions, total }`. Rust `packs::VERSION_PAGE`·`page_index`. CurseForge는 사이트에 쪽으로, Modrinth·FTB는 전체를 받아 잘라서. `page`가 없으면 예전 그대로) 표 위 고르기 칸 줄 오른쪽의 쪽 넘기기(`Pager`)로 본다. 표 위 고르기 칸: 마인크래프트 버전·모드 로더(이 모드가 지원하는 것만: `packs_detail`의 `mc`·`loaders`, CurseForge는 latestFilesIndexes에서. 없으면 정식 버전 전체)는 사이트에서 거르고(모든 쪽에 걸쳐), 종류와 제목을 눌러 정렬(이름·올린 날·받은 수·종류)은 보고 있는 쪽 안에서. 인스턴스에 넣을 때는 마인크래프트 버전·로더 칸이 없다. 버전 줄의 바뀐 점(아이콘)은 칸을 옮기지 않고 그 버전의 바뀐 점을 창(`LogDialog`)으로 띄운다. 들어 있는 것(모드팩)으로 가면, 뒤로(← · Alt+← · Esc)는 찾기 목록으로 나가지 않고 버전 칸의 그 쪽·스크롤 자리로 돌아온다(`mylauncher:back`을 capture로 먼저 받아 막는다. 칸 줄을 직접 누르면 이 기억은 지운다). 받아 둔 쪽은 칸을 오가도 다시 받지 않는다. Rust는 `packs/detail.rs`(`packs_detail`·`packs_changelog`·`packs_contents`). 들어 있는 것은 모드팩을 통째로 받지 않고 zip의 목록과 설명 파일만 나눠 받아(Range) 읽는다. 소개·바뀐 점은 만든 사람이 쓴 HTML·마크다운이라 `lib/richText.tsx`가 허용한 태그만 React로 다시 그린다(HTML을 그대로 넣지 않는다, 마크다운은 `lib/markdown.ts`). 사진 서버 목록은 `tauri.conf.json`의 img-src(csp·devCsp)와 richText의 IMAGE_HOSTS, 링크를 묻지 않고 여는 곳은 Rust `packs::LINK_HOSTS`와 richText의 LINK_HOSTS를 같이 고친다. 소개 글 속 링크는 `packs_open_web_link(url, confirmed)`로 연다: 목록 안이면 바로, 다른 https 사이트는 `needConfirm`으로 한 번 묻고(알림의 [열기]), 내 컴퓨터·IP·포트·계정이 든 주소는 열지 않는다(`web_link_trust`). 끼워 넣은 유튜브 영상(iframe)은 앱 안에서 재생하지 않고 미리보기 카드(`i.ytimg.com` 사진 + 재생 표시)로 바꿔, 누르면 브라우저의 유튜브에서 연다.
  - 키보드: Alt+←/→ · 마우스 옆 버튼 · F5 · Ctrl+K · Ctrl+Enter(플레이) · Esc(작은 창 닫기 → 상세·받기·읽기에서 돌아가기(`mylauncher:back`) → 홈). 켜진 위쪽 메뉴를 다시 눌러도 `mylauncher:back`. 창을 여는 메뉴 항목은 먼저 메뉴 버튼에 초점을 돌려 닫은 뒤 돌아오게 하고, 상세는 `useReturnFocus`. 이름 뒤 조사는 `lib/josa.ts`. 켜면 초점은 플레이.
  - 잠깐 안내 `lib/toast.ts`의 `showToast`(`components/Toast`), 아이콘 글자 `components/Ico.tsx`.
  - 처음 켤 때 설정 화면: `pages/SetupWizard.tsx`(모양은 `styles/css/setup.css`). 외관 → 게임 폴더 → 계정. 처음 쓰는 사람은 세 단계, 예전 버전에서 업데이트한 사람은 외관만.
    무엇을 보일지는 Rust `core/first_run.rs`가 켤 때(게임 폴더·설정 파일이 생기기 전에) 정해 데이터 폴더의 `first-run.json`에 적는다. 설정 화면이 떠 있는 동안 "바뀐 점" 팝업은 미뤘다가 끝난 뒤 띄운다.
  - `pages/LogPage.tsx`·`SettingsPage.tsx`(전체 설정: 왼쪽 목차·찾기(Ctrl+F) + 한 장 9묶음. 묶음은 `pages/settings/*Section.tsx`, 부품·찾기용 data-k·[기본값으로](Rust `defaults`)는 `settings/sheet.tsx`, 모양 `styles/css/settings-page.css`, 목업 `docs/mockup/settings.html`. 바꾸면 바로 저장하고 `saveSettings(changes, { label })`이 아래 안내에 [되돌리기]·Ctrl+Z를 붙인다(`showToast`의 action). 다른 화면에서는 `showSettingsTab(이름)`으로 그 묶음에 내려간다). 로그 줄 `lib/logStore.ts`, 설정 값 `lib/settingsStore.ts`, 모드 목록 결과 모양 `lib/modTypes.ts`(Rust `mods/list.rs`·`shaders.rs`와 같이 고친다), 공지 `lib/newsStore.ts`, 서버 상태·연결 진단 `lib/statusStores.ts`, 계정·스킨 `lib/accountStore.ts`(얼굴 그림 `components/FaceBox`), 플레이 버튼에 보일 모양·런처 업데이트 상태 `lib/playStore.ts`(무엇을 보일지는 `lib/playFlow.ts`), "내 버전" `lib/launcherInfo.ts`. 설정의 "버전 골라서 설치"는 `settings/VersionInstallCard.tsx`.
  - 창 닫기는 `lib/ui.ts`의 `closeDialog`(사라지는 움직임은 CSS). 닫히면 React에서 빼는 창(`VersionPickDialog`·`TargetDialog`·바뀐 점 `LogDialog`)은 `onClose`를 `afterFade`로 감싸 움직임이 끝난 뒤에 뺀다(바로 빼면 확 사라진다). `open`으로 늘 붙어 있는 창은 필요 없다.
  - 게임 시작 안내 창(`BackupDialog`·`MemoryDialog`·`WhatsnewDialog`·`CrashDialog`)은 `dialogs/`에서 React가 그리고, 언제 띄울지는 `lib/playFlow.ts`가 `lib/playDialogs.ts`로 요청한다. 로그 화면의 "문제 보고"는 `lib/problemReport.ts`.
  - `components/`: 여러 화면이 같이 쓰는 부품 (`RamSlider`, `Dropdown`, `HomePills`(연결 상태 알약), `HeroSlides`, `UpdatePill`, 위의 `PlayButton`·`TasksButton`·`MoreMenu`·`AccountCard`·`FaceBox`·`QuickFind`·`Toast`).
  - `lib/`: 작은 도우미. `tauri.ts`(Rust 부르기), `ui.ts`, `format.ts`, `menuKeys.ts`, `usePresence.ts`.
  - `bridge/launcher.ts`: `window.launcher` 창구. 인스턴스가 바뀌면 `lib/playFlow.ts`의 `instanceChanged()`가 홈의 버전·플레이 버튼·모드 목록을 맞춘다.
  - `src/styles/theme.css`(색·글자 변수) + `src/styles/css/*.css`(불러오는 순서는 `main.tsx`, 새 틀은 `shell/01~09-*.css`(옛 shell.css를 구역별로 나눈 것, 번호 순서대로 불러온다), 콘텐츠·설정 칸은 `ihome.css`). 움직임은 `motion.css`, `tauri.css`는 직접 그리는 창 버튼만. 색은 `theme.css`의 변수에서만 정한다. 알림 점은 빨강 `--notice`(사진 위는 `--notice-photo`)이고 소식·↓·(로그인 전) 계정에만 둔다. 글자 굵기는 600 이하, 간격은 4px 눈금(2px 허용), 글자 크기는 12·13·14·16·20·24·32·34만 쓴다. 유리 효과(반투명 + 흐림)는 홈의 사진 위에만 쓴다. 왼쪽 여백은 `shell/01-frame.css`의 --side(목록의 칸)와 --edge(그 안의 글자·위쪽 줄의 이름·홈)로 맞춘다. 스크롤되는 큰 칸에는 `scrollbar-gutter: stable`을 주고 오른쪽 여백을 12px 줄인다(스크롤 막대가 생겨도 내용이 밀리지 않게).
- `src-tauri/src/`
  - `core/` 경로·JSON 파일·로그·인터넷·DPAPI·트레이·오류 기록·버전 비교
  - `account/` 로그인·스킨
  - `game/`: `instance.rs`(인스턴스), `versions.rs`(고를 수 있는 버전 목록), `install.rs`(본체 + Forge·NeoForge·Fabric·Quilt 설치),
    `java.rs`(버전에 맞는 Java), `launch.rs`(실행 명령, 옛 버전 minecraftArguments 포함), 설정·백업·스크린샷·문제 보고·용량
  - `packs/`: 모드팩. `mod.rs`(설치 흐름·경로 검사·검색 필터 검사 `Filters`), `modrinth.rs`, `curseforge.rs`
  - `mods/`: 서버 모드 동기화 (기본 인스턴스 전용: `list.rs`·`sync.rs` 등) + 인스턴스 화면의 칸·찾기 화면용 (`instance_mods.rs`, `instance_packs.rs`, `modrinth_find.rs`, `curseforge_find.rs`)
  - `game/instance_files.rs`: 인스턴스의 월드(백업·지우기)·스크린샷 탭
  - `game/hooks.rs` + 화면 `pages/settings/HooksCard.tsx`: 직접 적는 실행 설정 4칸(`preLaunchCmd`·`postExitCmd`·`wrapperCmd`·`envVars`, 인스턴스 `Overrides`에도 있음).
    **직접 적은 값만 실행한다**: 모드팩·공유 코드·다른 런처 가져오기는 이 칸을 채우지 않는다(`import_local`은 maxRam만). 값 검사는 `settings::normalize`.
    시작 전 명령은 30초 제한이고 실패해도 게임은 켠다("알림: …" 토스트), 끝난 뒤 명령은 5분 제한(런처를 닫는 모드에서는 안 돌림). 환경 변수는 JAVA_TOOL_OPTIONS 등 JVM 인자 차단 목록을 우회하는 이름을 막는다.
  - 게임을 켠 뒤 런처 동작은 `closeOnLaunch` > `hideToTray` > `minimizeOnLaunch` 중 하나만(normalize가 우선순위로 정리, 화면은 드롭다운 하나). 월드 백업 보관 개수 `backupKeep`(2·3·5·10·0=모두).
  - 캐시·임시 파일 `game/usage.rs`의 `cache_info`·`cache_clear_all`(mod-meta·mod-online·받다 만 `.part`만, 휴지통으로)
  - `home/`: 소식·패치노트·서버 상태, 홈 배경(`background.rs`), Wallpaper Engine 가져오기(`wallpaper_engine.rs`)
  - `update/`: 런처 업데이트. `mod.rs`, `manifest.rs`(서명된 목록), `config.rs`(서명된 원격 설정), `pending.rs`(받아 둔 업데이트·되돌리기)
  - 저장 파일 `core/jsonfile.rs`: 쓰기는 임시 파일 → 디스크 기록(sync) → 이름 바꾸기. 중요한 파일(전체 설정·`instance.json`·`server.json`)은 `write_json_protected`/`read_json_protected`: 바로 전 것을 `.bak`로 두고, 깨졌으면 `.bak`로 되살리고, 둘 다 안 되면 `.broken`으로 보관한 뒤 `logsauncher.log`에 남긴다(`crash_log::write_plain`). 모드팩 파일은 이 이름들(`packs::safe_rel`)과 8.3 짧은 이름 모양을 덮어쓰지 못한다.
  - 서버 모드 동기화가 GitHub 목록을 받지 못하면, 지난번에 끝까지 맞춘 목록(`<인스턴스>/mylauncher-last-manifest.json`)과 기록·파일(크기·sha256)이 모두 맞을 때만 그대로 켜고 "알림: 모드 목록을 확인하지 못해 지난번 모드로 켜요."를 띄운다(`mods/sync.rs` `last_sync_still_ok`, 무결성 검사 때는 안 함).
- `scripts/`: `release.mjs`(릴리스 한 번에), `sign-update.mjs`, `make-changelog.mjs`, `make-manifest.mjs`, `make-remote-config.mjs`
- `installer/`: 처음 설치용 **설치 프로그램** `MyLauncher-Setup.exe`(따로 만든 작은 Tauri 앱, 창 640×420). 런처를 품지 않고, 서명된 목록(latest.json)에서
  최신 **정식** 설치 파일을 받아 지문·서명을 확인한 뒤 `/S /D=폴더`로 조용히 실행한다. 업데이트용 설치 파일(`MyLauncher-Web-Tauri-Setup.exe`)·이름·서명은 그대로다.
  화면 `installer/src`(Rust 부르기는 `api.ts`만), Rust `installer/src-tauri/src`(`net.rs` 받기·서명, `win.rs` 레지스트리·폴더). 명령: `npm run setup:dev`·`setup:build`·`setup:typecheck`, 시험은 `cd installer/src-tauri && cargo test`.
  공개키·서명 머리말·허용 주소가 `update/`와 `installer/src-tauri/src/net.rs` 두 곳에 있다. 고칠 때 둘 다.

## 2026-12 추가 기능 (docs/archive/next-plan.md의 A~F)
- **다른 런처에서 가져오기**: Rust `packs/import_local/`(명령·가져오기 `mod.rs`, 런처별 읽기 `read.rs`, 찾기 `scan.rs`, 크기·복사 `copy.rs`; `import_scan`·`import_pick_folder`·`import_run`; CurseForge 앱 `minecraftinstance.json`, Modrinth 앱 `app.db`(rusqlite, 임시 복사본을 읽음)·옛 `profile.json`, 프리즘 `instance.cfg`+`mmc-pack.json`). 원본은 읽기만, 링크는 따라가지 않고, 실패·취소하면 만든 폴더를 지운다. 인스턴스의 `origin`으로 "이미 가져옴"을 알아본다. 화면은 `components/ImportLocal`(처음 설정 마지막 단계 `SetupWizard`·`dialogs/ImportDialog`)이고, `playFlow.openImportLocal()`로 연다. 켤 때 한 번 묻기는 `first-run.json`의 `importAsked`(`core/first_run.rs`). 진행 단계 이름 "파일 복사 중"은 Rust와 `playFlow.ts` 두 곳.
- **자동 접속은 서버가 켜져 있을 때만**: `game/autoconnect.rs`(켜기 직전 상태 확인 최대 3초). 설정 `autoConnectOnlyOnline`(기본 켜짐, 인스턴스 `Overrides`에도 있음). Rust 로그 줄 "알림: …"은 화면이 토스트로 보인다(`playFlow.readPlayLog`).
- **모드팩 첫 시작 메모리 창**: `Instance.ram_asked`, `settings_cmd::settings_first_ram`·`instance_ram_answer`, 화면 `dialogs/FirstRamDialog`(`startGame`이 받기 전에 띄움). 어림 기준 `settings::ram_for_mods`는 Rust 한 곳.
- **직접 넣은 모드 불일치 경고**: `mods/compat.rs`(`inst_mods_check` → 화면이 "그래도 넣기"를 묻고 `inst_mods_add_paths`). 막지 않는다.
- **서버 기준으로 되돌리기**: `mods/restore.rs`(`mods_restore_server(dry_run)`), 화면 `dialogs/RestoreDialog`(서버 모드 화면 버튼·튕김 창 버튼). config 폴더는 건드리지 않는다.
- **모드팩 공유 코드**: `packs/share.rs`(`ML1-`+base32), 인스턴스 ⋯ 메뉴 "공유 코드 복사", 새 인스턴스 창 "공유 코드" → `dialogs/ShareCodeDialog`.

## 2026-12 추가 기능 2 (docs/next-plan.md의 R~AK 1~3단계)
- **모드 위키·이슈·소스(AC)**: `mods/online.rs`의 `links`(Modrinth·CurseForge 정보, 캐시 v2). 여는 것은 `open_mod_link(id,file,kind)` — 화면이 주소를 보내지 않고 Rust가 기억한 주소만 연다. `packs::LINK_HOSTS` 밖이면 `needConfirm`으로 한 번 묻는다.
- **노트북 외장 그래픽(V)**: `game/gpu.rs`. 설정 `gpuHighPerf`(게임 기본값 화면, 그래픽 카드가 둘 이상일 때만 보임). 켜기 직전에 HKCU `UserGpuPreferences`에 그 java.exe를 적고, 끄면 **우리가 적은 값만** 지운다(`user_data/gpu-prefs.json`).
- **두 인스턴스 비교(AF)**: `mods/compare.rs`(`inst_compare`), 모드 비교는 modId 기준 `mods/diff.rs`(meta 캐시 v6에 modId 추가). 한쪽에만 있는 모드 복사 `inst_mods_copy_from`(맞지 않으면 `needConfirm`). 화면 `instances/CompareDialog`(⋯ 메뉴).
- **초대 링크(AK 1차)**: `mylauncher://pack/<공유 코드>?server=…`. `packs/invite.rs`가 실행 인자에서 읽고(처음 켤 때 `receive(None)`, 이미 켜져 있으면 single-instance가 넘겨줌) `mylauncher:invite`로 알린다. 화면은 `ShareCodeDialog`가 코드를 채워 확인만 하고, 설치는 사용자가 누른다. 등록은 tauri.conf `plugins.deep-link.desktop.schemes`(설치 프로그램이 등록).
- **같은 파일 합치기(R)**: `game/dedup.rs`. 대상은 인스턴스 mods·resourcepacks·shaderpacks 바로 안의 .jar·.zip·.disabled(4KB 이상)만. config·saves는 하지 않는다. `dedup_scan`(크기 같은 것만 sha1, `user_data/dedup-cache.json`)·`dedup_run`(begin_exclusive_task로 게임이 하나라도 켜져 있으면 거부하고 게임 시작을 막고, `.mlswap`으로 바꿨다가 실패하면 되돌림, 다음 실행 때 남은 `.mlswap` 정리, 아무도 안 쓰는 store 파일은 휴지통). 다른 드라이브·FAT32/exFAT는 건너뛰고 이유를 보인다. **파일 내용을 덮어쓰는 코드는 먼저 `dedup::break_link`** (지금은 모드팩 덮어쓰기 풀기 `packs/mod.rs` 한 곳. 받기·복사는 임시 파일 → 이름 바꾸기라 괜찮다). 받기 전에 store에 같은 sha1이 있으면 링크(`download.rs fetch_one`, 설정 `dedupNew` 기본 켜짐). 용량 합계는 `shared_bytes`만큼 뺀다(`usage.rs`). 화면은 설정 › 저장 공간.
- **메모리 그래프(X)**: `game/metrics.rs`. 게임을 켠 뒤 2초마다 프로세스 작업 집합·PC 남은 메모리, Java 9 이상이면 실행 인자에 `-Xlog:gc:file=logs/gc.log…`(상대 경로: 게임 폴더가 작업 폴더)를 더해 GC 뒤 heap을 읽는다(사용자가 GC 로그 인자를 적었으면 안 더함). 최근 10분만 메모리에. 경고 `check`: 1분 동안 GC 뒤 heap ≥ 최대 90% / PC 남은 1GB 미만 3번 → `game:memory-warning` 한 번(`lib/memoryWatch` 토스트). 개요 `instances/MemoryCard`(`game_memory`). Java 앞에 명령을 붙이면 프로세스 메모리는 재지 않는다.
- **게임 여러 개 같이 켜기(Z)**: `game/mod.rs`의 `GameState` = 받기·준비·긴 작업 하나(`prep`, `prep_id`: 게임 준비면 그 인스턴스, 모드팩 받기 등은 None) + 켜진 게임 `games: HashMap<id, GameRun>`. 확인 함수 셋:
  - `is_running()` = 하나라도 켜짐·받는 중 → **공용 파일**: 게임 폴더 옮기기(`move_library`), 캐시 모두 지우기, 월드 복원(`backups_restore`), 런처 업데이트 설치(`update/`), 런처 끄기(Flags.busy).
  - `is_busy(id)` = 그 인스턴스의 게임이 켜짐 / 그 인스턴스를 준비 중 / 어느 인스턴스인지 모를 긴 작업 중 → **인스턴스 하나**: 지우기·버전 바꾸기, 월드·백업(`instance_files`), 모드·팩·셰이더 칸(`server/content::blocked`, `mods/list.rs`, `shaders.rs`), 로그 정리(고른 인스턴스), 서버 모드 되돌리기(rpg-server), 월드 복사(보내는 쪽·받는 쪽 둘 다), 모드팩 업데이트(target).
  - `is_preparing()` → 인스턴스 고르기·RPG 서버 추가 (게임 중에는 된다).
  - `begin_task`(모드팩 설치·가져오기·서버 모드 되돌리기)는 다른 prep만 없으면 게임 중에도 된다. `begin_exclusive_task`(같은 파일 합치기)는 게임이 하나라도 켜져 있으면 거부.
  - `game_start`: 받기·준비 중이면 거부, 같은 인스턴스가 켜져 있으면 거부, 다른 게임이 켜져 있으면 설정 `multiGame`(기본 켜짐)이 꺼졌을 때와 받기만·검사일 때 거부. 거부 이유는 `알림: ` 로그(화면 토스트).
  - 이벤트 `game:runs` `{prep, prepId, games:[{id,name}], allowMulti}` ↔ `lib/gameRuns.ts` (명령 `game_runs`로 처음 한 번). 옛 `game:state`는 하나라도 하는 중이면 running (화면은 더 듣지 않음). 플레이 바(`playFlow.applyRuns`)는 고른 인스턴스 기준이고, 다른 게임이 켜져 있으면 "같이 켜기".
  - 같이 켜기 전 `game_check_second`: 최대 메모리 합 + 2GB > PC 메모리, 같은 서버 주소에 자동 접속 → 토스트 [그래도 켜기] (막지 않음).
  - 인스턴스별: 게임 로그 줄(같이 켜져 있으면 `[게임] [이름] `), 튕김 안내·문제 보고(꺼진 게임 기준), 플레이 시간, 메모리 그래프(`metrics` 인스턴스마다), 창 숨기기·내리기는 첫 게임 때·마지막 게임이 꺼질 때. 다른 게임이 켜져 있으면 "켜면 런처 닫기"를 하지 않는다. 위쪽 줄 "인스턴스" 옆에 켜진 게임 수(2개 이상).
- **친구와 같이 하기(AE, e4mc)**: `mods/e4mc.rs`. 인스턴스 ⋯ 메뉴 › [친구와 같이 하기]/[친구 초대 끄기] (`inst_e4mc_status`·`inst_e4mc_enable`·`inst_e4mc_disable`, 게임 중 거부). 처음 한 번 동의(설정 `e4mcAgreed`, 아니면 `needConsent`) → 꺼 둔 e4mc가 있으면 이름만 되돌리고, 없으면 Modrinth `qANg5Jrr`에서 맞는 버전(정식판 먼저, sha1). 맞는 버전이 없으면 `unsupported`(Forge는 1.20.6까지) → '서버 만들기' 안내. 끄기는 `.disabled`. e4mc 파일 알아보기: mod-meta의 modId `e4mc`, 아직 안 읽었으면 이름(`e4mc-`·`e4mc_minecraft-`). 게임 로그 줄(`game/mod.rs` pump)에서 `Domain assigned: <x>.e4mc.link`만 찾아 `game:e4mc-domain` → `lib/friendPlay.ts` [복사] 토스트. 친구 쪽은 e4mc가 없어도 된다.
- **전체 검색(AG)**: 빠른 찾기(`components/QuickFind`)를 열 때 `game/search.rs` `search_index`로 모든 인스턴스의 모드(mod-meta 캐시의 이름·modId, 없으면 파일 이름)·월드(saves 폴더 이름)·리소스 팩·셰이더 팩 이름을 받는다(디스크를 새로 훑지 않음, 2만 줄까지, 실제 3400줄에 0.4초). 두 글자 이상 치면 종류마다 30개까지 + "설정에서 찾기"(`settingsStore.searchSettings` → `mylauncher:settings-search`)·"모드 찾기"·"모드팩 찾기"(`FindTarget.query`). 설정 묶음(메모리·Java 등)은 늘 목록에 있다. 고르면 `lib/searchJump.ts`에 걸러 둘 글자를 맡기고 그 칸을 연다(`ContentView`·`ContentMarket`이 처음 그릴 때 `takeStartFilter`).
- **버전 올리기 도우미(T)**: `mods/upgrade.rs`. 직접 만든 인스턴스만(모드팩·rpg-server·managed는 거부, 목표는 모드 로더가 있는 버전만). `inst_upgrade_check(id,mc,loader,loaderVersion)` → 모드마다 `ok|missing|unknown|blocked`: Modrinth `version_files`(아는 파일인지) + `version_files/update`(새 mc·로더의 최신) → 못 찾은 것은 CurseForge 열쇠가 있을 때 지문(`online::prints`, `fingerprints/432`) → `files_for`(정식판 먼저). `inst_upgrade_run(…,name)`: `is_busy(id)`면 거부, `begin_task`, `instance::create`로 새 인스턴스(설정·아이콘·권장 메모리·배경 복사) → instance.json·mods·logs·crash-reports 빼고 복사 → mods: 찾은 것은 새로 받기(sha1, 꺼 둔 모드는 `.disabled` 이름으로), 못 찾은 것은 `<이름>.jar.disabled`로 복사, 모드 아닌 파일·폴더는 그대로. 실패하면 새 폴더를 휴지통. 진행 줄 이벤트 `inst:upgrade-progress`. 새 버전이 따로 필요로 하는 의존 모드는 아직 더하지 않는다. 화면: 버전 칸 [복제해서 옮기기] → `instances/UpgradeDialog`.
- **월드 옮기기 검사(AD)**: `game/world_check.rs`. level.dat(NBT, flate2로 직접 읽음, 64MB까지)에서 버전(`Data.Version.Name`·`DataVersion`)과 Forge의 `fml.LoadingModList`·`fml.Registries`(블록·아이템을 넣은 모드 = 레지스트리 이름의 앞부분)를 읽는다. Fabric은 모드 목록이 없어 "알 수 없음". `world_check(id,name,to)` → `{newer,older,loader,missing,missingOther}`, `inst_world_copy`(게임 중 거부, 원본은 그대로, 인스턴스 폴더의 `.mltmp-world-*`에 복사한 뒤 `saves`로 이름 바꾸기, 같은 이름이면 `world_zip::free_name`). 화면: 월드 줄의 복사 버튼 → `instances/WorldCopyDialog`. CurseForge 월드 받기(`curseforge_find.rs`)도 같은 경고(`warnings_for`).
- **모드별 로딩 시간(Y, Forge만)**: `game/loadtime.rs` `inst_load_times`. 마지막 `logs/debug.log`의 `modloading-worker-N` 줄 중 AutomaticEventSubscriber "Attempting to inject … for <modid>" 사이 간격 = 그 모드 생성자 시간(대략). 시각은 HH:MM:SS.mmm만 읽는다(날짜 부분은 언어마다 다름). 화면 `instances/LoadTimeCard`(개요, 게임 중엔 숨김).
- **느린 원인 찾기(W, spark)**: `mods/spark.rs` `inst_spark_summary`. crate `prost`로 손으로 적은 메시지(SamplerData 1·2·3, ThreadNode 1·3·4·5, StackTraceNode 3·4·8·9, metadata.sampler_mode 15)를 읽는다. 트리는 납작한 post-order 배열, times는 아래를 포함한 값 → 자기 시간 = 내 것 − 자식 합. 주인은 가장 가까운 `class_sources`(클래스 → 모드) 프레임, 없으면 "마인크래프트·자바". sleep·park·wait 아래는 "쉬는 시간"으로 뺀다. 파일은 `<인스턴스>/config/spark`(또는 `spark`)의 가장 새 `.sparkprofile`. 화면 `instances/SparkCard`: spark 넣기(Modrinth `l6YH9Als`, 누를 때만), 명령 `/sparkc profiler start --timeout 60 --save-to-file` 복사, 상위 5개와 [끄고 해 보기](`inst_mod_set_enabled`, 토스트에 다시 켜기).

## 홈 배경 (docs/archive/home-background-plan.md의 1·2단계)
- 파일: `<게임 폴더>/backgrounds/`에 `<id>.<확장자>`, `<id>.poster.jpg`(동영상·gif의 첫 장면), `backgrounds.json`. 사진 30MB·동영상 2GB까지, 확장자와 첫 바이트를 확인한다. 게임 폴더 옮기기·제거 프로그램이 이 폴더도 다룬다.
- 보여 주는 통로: 사용자 정의 프로토콜 `mlbg`(`http://mlbg.localhost/…`). 정해진 이름 모양만, Range(206)로 4MB씩. `tauri.conf.json`의 csp·devCsp(`img-src`·`media-src`)와 같이 고친다.
- 고르는 순서: 인스턴스(`instance.json`의 `background`) > 전체 설정(`homeBg`) > 기본 (`lib/background.ts`). 설정 값 `homeBg*`는 `settings.rs` ↔ `lib/settingsStore.ts`. 목록에 없는 id는 화면이 건너뛰고, 지우면(휴지통) Rust가 설정·인스턴스에서 비운다.
- 화면: `components/HomeBackdrop.tsx`(홈), `pages/settings/BackgroundCard.tsx`(전체 설정 › 테마), 인스턴스 설정의 정보 묶음, `dialogs/WallpaperImportDialog.tsx`. 멈춘 그림은 화면이 캔버스로 떠서 `bg_set_poster`로 보낸다.
- 동영상·소리는 홈이 안 보이거나 게임 중이면 멈춘다. 최소화·트레이 숨김은 WebView2의 `document.hidden`이 바뀌지 않아서 창에 직접 1초마다(그리고 초점이 바뀔 때) 묻는다.
- 성능 설정: `homeBgAway`(다른 프로그램을 쓸 때 pause·mute·play), `homeBgBattery`(배터리면 멈춘 그림, `navigator.getBattery`). 게임 중에는 video를 화면에서 빼고 src를 놓아 메모리를 비운다. QHD보다 큰 동영상은 "큰 영상" 표시(`isHeavy`, 크기는 `bg_set_poster`가 함께 저장).
- Wallpaper Engine: Steam 레지스트리·`libraryfolders.vdf`로 찾고 동영상형만 복사한다. 원본은 읽기만, 링크는 따라가지 않고, 화면은 찾은 목록의 번호만 보낸다.
- 배경은 내보내기·공유 코드·문제 보고에 넣지 않는다.
- 개발용 빌드 시험: `MYLAUNCHER_TEST_BG_FILES=경로;경로`(파일 고르기 대신), `MYLAUNCHER_TEST_WE_DIR=폴더`(Steam 대신).

## 인스턴스 화면의 칸들
- 모든 명령이 **인스턴스 id를 받아** 고른 인스턴스와 상관없이 그 인스턴스 폴더에서 동작한다.
- 기본(서버) 인스턴스는 서버 목록이 버전·모드를 정하므로 버전 바꾸기·모드 받기·추가를 막는다 (설정의 버전 칸은 잠김, 모드 칸은 서버 모드 화면(골라 쓰는 모드 켜고 끄기·받기)이고 받기는 꺼져 있으며 Rust도 거부). 리소스·셰이더 팩은 내가 넣은 것만 넣고 지울 수 있다(서버가 받은 팩은 못 지움). 월드·스크린샷·설정은 쓸 수 있다.
- 게임이 켜져 있거나 받는 중에는 파일을 바꾸는 명령(버전 바꾸기, 모드/팩 켜기·지우기·추가·받기, 세계 지우기·백업)을 거부한다.
- 지우기는 모두 휴지통 (인스턴스 통째 지우기도 `system::move_dir_to_trash_warn`: 휴지통보다 커서 영구 삭제될 때는 윈도우가 먼저 묻는다). 켜기/끄기는 파일 이름 끝 `.disabled`. 추가는 복사(같은 이름은 덮어쓰지 않음). 화면에서 온 파일·세계 이름은 믿지 않고 목록에 있는 것만 쓴다.
- 버전 바꾸기(`instance_change_version`)는 `version_id`를 지워 다음 실행 때 새 버전을 받게 한다. 모드·월드 파일은 건드리지 않는다.
- 찾아서 받기: Modrinth(열쇠 없음)·CurseForge(열쇠 필요, `curseforge_find.rs`). 인스턴스의 마인크래프트 버전·로더에 맞는 것만. 정렬 5가지(relevance·downloads·follows·newest·updated)와 분류 필터(Modrinth는 여러 개, CurseForge는 하나). 모드는 필수 의존 모드도 받는다(최대 25개). 지문(sha1)·정해진 서버(cdn.modrinth.com, forgecdn)만.
  이미 들어 있는 모드는 Modrinth는 파일 지문 조회로, CurseForge는 파일 이름으로만 안다. 모드 업데이트 확인(`inst_mods_check_updates`)은 Modrinth 전용.
- 모드팩 찾기도 같은 정렬·필터(마인크래프트 버전·로더·분류)를 쓴다 (`packs_search`의 `Filters`). FTB는 정렬·필터 없음.
- 분류 이름·정렬값 한국어는 `pages/find/labels.ts`의 `CATEGORY_LABEL`·`SORTS`. Rust가 보내는 모양은 `pages/instances/types.ts`와 같이 고친다.

## 모드 로더 설치 방식
- Forge·NeoForge: 공식 설치 프로그램을 `--installClient`로 실행. 퍼센트는 설치 프로그램이 찍는 줄(Considering library·MainClass)을 세어서 낸다(`InstallSteps`). 지문(sha1)은 maven의 `.sha1` 파일 (서버용 버전은 코드에 고정).
  아주 옛 방식의 Forge 설치 프로그램(1.12.2 초기 이하)은 아직 지원하지 않는다.
- Fabric·Quilt: 공식 메타 서버의 버전 정보(profile json)를 저장하고 라이브러리를 받는다 (허용된 maven 서버만).
- Java: 버전 정보의 `javaVersion.component`대로 Mojang 런처 전용 Java를 받는다. 직접 고른 Java는 그 버전에 맞을 때만 쓴다.
  직접 고르는 Java는 **버전별 칸**(8·17·21·25, 설정 `javaPaths`)이다. 게임이 필요로 하는 버전 → 칸은 `settings::java_slot`(8 이하→8, 17 이하→17, 21 이하→21, 그 위→25).
  쓰는 순서(`settings::JavaPrefs::for_need`): 인스턴스 설정의 Java → 그 버전의 칸 → 예전에 고른 Java(`javaPath`, 모든 버전용) → 런처 전용 Java. 칸은 고를 때 그 버전과 **같은 Java인지** 실행해서 확인한다. Java 칸은 화면의 일반 설정 저장(`apply_changes`)으로 바뀌지 않고 `settings_pick_java(slot)`·`settings_reset_java(slot)`로만 바뀐다. 칸 목록(JAVA_SLOTS)은 `settings.rs`와 `pages/settings/GameSection.tsx` 두 곳.
  인스턴스 설정(`InstanceSettings`)은 바꾸면 바로 저장한다(JVM 인자·서버 주소는 칸을 벗어날 때). RPG 서버 인스턴스의 "켜면 바로 서버에 접속"·"모드팩 먼저 받아 보기"는 서버 칸에 있고 값은 전체 설정 파일(`autoConnect`·`previewChannel`)에 저장된다. `playAfterUpdate`는 이제 쓰지 않는다(파일에는 남는다).

## 모드팩
- Modrinth(열쇠 필요 없음), CurseForge(API 열쇠 필요), FTB(열쇠 필요 없음, `packs/ftb.rs`), 파일 불러오기(.mrpack, CurseForge zip, 프리즘 런처·MultiMC가 내보낸 zip).
  인스턴스 화면에 .mrpack/.zip을 끌어다 놓아도 같은 방식으로 설치한다 (`packs_import_path`, 창이 열려 있을 때는 그쪽이 받는다).
- ATLauncher·Technic·FTB Legacy·FTB 앱 가져오기는 아직 없다.
- 속도: 모드팩을 설치할 때 아직 없는 모드·리소스 팩·셰이더 팩 중 PC에 똑같은 파일(크기·sha1)이 있으면 받지 않고 복사한다(`blocked::reuse_local`, 이 런처·CurseForge·Modrinth 앱·프리즘). 설정 파일은 여러 개를 동시에 푼다.
  다른 런처에서 가져올 때는 복사하면서 게임·Java·모드 로더도 같이 받는다(게임만 실패하면 인스턴스는 남긴다). 파일 여러 개 동시 처리는 `core::system::par_map`.
- 직접 받을 파일(`packs/manual.rs`): 목록을 `.mylauncher-manual.json`에 적고, 다운로드 폴더에서 지문이 맞는 파일을 찾아 복사한다.
- 인스턴스별 설정(`instance.rs`의 Overrides): 메모리·창 크기·Java·JVM 인자·서버 자동 접속 주소(서버 인스턴스가 아닌 인스턴스용, 마인크래프트 1.20+). 적어 둔 항목만 전체 설정을 덮어쓰고, 검사는 전체 설정과 같은 규칙(`settings::normalize`)을 쓴다.
- 모드 정보(`mods/meta.rs`)는 Forge·NeoForge·Fabric·Quilt·옛 Forge(mcmod.info) jar를 읽고, 여러 개를 같이 읽으며, 목록은 기억해 둔 것으로 먼저 보인다(`inst_mods_list`의 quick). 기억 파일은 인스턴스마다 따로 둔다(`mod-meta/<id>.json`).
- CurseForge 열쇠: 빌드할 때 환경 변수 `CURSEFORGE_API_KEY`, 또는 데이터 폴더의 `curseforge-api-key.txt`. 코드·Git·로그에 넣지 않는다. 열쇠가 막혔을 때 바꾸는 순서는 `docs/curseforge-key.md`.
- 받는 주소는 https의 정해진 서버만, 파일 경로는 인스턴스 폴더 밖으로 못 나간다, 지문(sha1) 확인.
- CurseForge에서 만든 사람이 외부 받기를 막은 파일(API에 받는 주소가 없음): Modrinth(지문) → GitHub → 내 PC의 같은 파일 → CDN 주소를 만들어 받기(`packs/blocked.rs`) → "직접 받을 파일" 순서.
  지문(sha1)을 아는 파일만, 파일마다 한 번만 받아 보고, 못 받아도 나머지 설치는 계속한다. 막힌 파일에는 API 열쇠를 보내지 않고(열쇠는 API가 주소를 준 파일을 edge.forgecdn.net에서 받을 때만), 런처 이름(User-Agent)은 숨기거나 바꾸지 않는다.
  끄기: `remote-config/config.source.json`의 `curseforgeCdn`을 false로 바꿔 서명해 올린다 (런처는 켤 때와 3시간마다 확인).
- 모드팩이 넣은 파일 목록은 인스턴스의 `.mylauncher-pack.json`에 적는다 (모드팩 업데이트 때 없어진 파일만 지우려고).

## 성능 (2026-12 측정·개선, 측정 도구는 시험용 복사본 + CDP)
- Tauri의 `async`가 아닌 명령은 창을 맡은 메인 스레드에서 돈다. 그동안 창 끌기·다른 명령이 모두 멈추므로, 파일을 많이 다루는 명령은 `async` + `spawn_blocking`으로 만든다(예: `server_from_instance`의 모드 복사).
- 게임 로그: 게임이 내보내는 줄은 `game/mod.rs` `watch_game`이 0.1초(또는 200줄)씩 모아 `logbus::log_many` → 이벤트 `game:log-lines`(문자열 배열)로 보낸다. 나머지 로그는 그대로 `game:log` 한 줄씩. 화면은 `bridge/launcher.ts` `onLog`가 둘 다 받아 한 줄씩 넘긴다.
- 숨은 화면은 로그 새 줄을 듣지 않는다(`LogPage`·`LogsTab`의 `useSyncExternalStore(active ? subscribeLog : listenNothing, …)`).
- 큰 화면들은 `App.tsx`에서 `memo`로 감싸고, `AppContext`에는 지금 페이지(page)를 넣지 않는다: 화면을 바꿀 때 active가 바뀐 두 화면만 다시 그린다. 지금 페이지가 필요하면 props(active)로 받는다.
- 이미 있는 파일 확인(`download.rs` `download_with`, 무결성 검사의 sha1 포함)은 `par_map`으로 나눠 한다.
- 모드 칸의 인터넷 정보(`inst_mods_online`)는 켜기·끄기(`.disabled`)만 바뀌면 다시 묻지 않는다(`ContentView`의 `sameFile`·`onlineOf`).

## 업데이트 (런처)
- 서명 확인(Ed25519)·서명된 목록·예비 서버·서명 머리말(`MyLauncher-Web update/manifest/config`)·열쇠는 1.x와 같다.
- 릴리스 저장소 `kindeo8989/mylauncher-releases`, Supabase 경로 `releases/`, 설치 파일 이름 `MyLauncher-Web-Tauri-Setup.exe` (1.x와 같다).
- 켤 때 업데이트: 시작 창에서 확인(최대 6초, 기다리지 않고 바로 시작하며 GitHub·Supabase의 목록·서명을 모두 동시에 받는다)하고, 새 버전이 있으면 진행률을 보여 주며 받아(최대 2분) 바로 설치한 뒤 다시 켠다. 오래 걸리거나 실패하면 그냥 켜고, 받기는 뒤에서 계속한다(`update-ready.json`). 받아 둔 것은 다음에 켤 때 지문·서명을 다시 확인한 뒤 바로 설치한다.
- 되돌리기: 새 버전이 두 번 연속 화면을 띄우지 못하면 다음에 켤 때 이전 버전으로 되돌릴지 묻는다 (`update-pending.json`). 되돌린 버전은 자동 업데이트에서 건너뛴다 (`update-blocked.json`).
  실패 횟수는 `main.rs` setup 맨 앞(panic 훅 다음)에서 `pending::startup_check`로 올린다. "켤 때 자동 확인"이 꺼져 있어도 묻는다(시작 창 없이 묻고, 아니면 평소처럼 켠다).
- 모드팩 업데이트는 런처 업데이트와 별개로 인스턴스 화면에서 인스턴스마다 확인한다.

## 실행·시험·배포
- 개발: `npm run tauri dev` (또는 `npx vite --port 1420` + `src-tauri\target\debug\mylauncher-next.exe`. 개발용 실행 파일 이름만 Cargo 이름을 따르고, 설치판은 `mylauncher-tauri.exe`)
- 시험: `npm test` (화면 시험 → Rust 시험), 타입 검사 `npm run typecheck`
- 실제 서버 확인 시험(평소엔 건너뜀): `cd src-tauri && cargo test live_ -- --ignored --nocapture` (버전 목록·Modrinth·CurseForge·업데이트 목록)
- 개발용 빌드에서만: `MYLAUNCHER_TEST_OFFLINE=이름`이면 로그인한 것처럼 보이고 시험용 계정으로 게임 실행을 확인한다. `MYLAUNCHER_TEST_TEMP=1`이면 게임 폴더가 Temp에 있을 때의 안내(`TempFolderDialog`)를 본다.
- 시험용 화면 조작: `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`로 켜고 CDP로 붙는다.
- 버전 이름 규칙: 시험판은 `2.1.0-beta.N`(채널 test), 정식은 숫자만 `2.1.0`(채널 stable). 같은 숫자로 시험판·정식을 따로 만들면 자동 업데이트가 건너뛰므로 `release.mjs`가 어긋나면 멈춘다. 시험판 파일을 그대로 정식으로 낼 때는 숫자만 쓰고 stable로 낸다. 실제 구별은 GitHub "시험판" 표시가 아니라 latest.json의 channel이다. 시험판은 Supabase에 설치 파일을 올리지 않는다.
- 릴리스: `docs/release-notes/release-notes-<버전>.md`를 쓴 뒤 `npm run release -- <비밀키.pem> [stable|test]` → 파일 확인 → 같은 명령에 `--publish`.
  (비밀키는 이 PC에서만 쓴다. GitHub Actions에는 넣지 않는다.)
- 버전 올리기: `npm run version:set -- <새 버전>` (허락 전에는 바꾸지 않는다)

## 주의
- 위쪽 메뉴 줄 높이: `theme.css --titlebar-height`와 `main.rs TITLEBAR_HEIGHT`가 같아야 한다 (44).
- 설치 프로그램 틀(`src-tauri/nsis/installer.nsi`)은 Tauri 기본 틀의 복사본이다. Tauri CLI를 올릴 때는 `docs/nsis-template.md` 절차로 다시 합친다. 바로가기 이름은 `MyLauncher`.
- 게임 시작·받기 흐름과 인스턴스 바뀜 처리는 `src/lib/playFlow.ts`(TypeScript, 다른 코드와 같은 엄격한 설정). Rust가 JSON으로 보내는 값은 `any`로 두지 않고 받는 쪽에서 모양을 적는다 (`lib/modTypes.ts`, `lib/statusStores.ts`, `lib/newsStore.ts`; Rust가 보내는 모양과 같이 고친다). 켤 때 한 번 할 일은 `startPlay()`에 두고 App.tsx가 화면을 그린 뒤 부른다. 단, `public/theme.js`는 첫 화면 전에 적용해야 해서 일반 JS로 둔다. package.json에 `"type": "module"`을 넣지 않는다.
- 진행률(플레이 버튼·받는 중 창)의 단계 이름("게임 파일 받는 중", "모드 로더 설치 중", "모드팩 받는 중" …)은 Rust와 `src/lib/playFlow.ts` 두 곳에 있다. 고칠 때 둘 다.
- 버전 비교 규칙은 `src/lib/version.ts`와 `core/version.rs` 두 곳에 있다. 고칠 때 둘 다, 시험도 둘 다.
- 마인크래프트 옛 버전의 log4j 설정(`logging.client`)은 보안 패치를 겸하므로 실행 인자에서 빼지 않는다.
