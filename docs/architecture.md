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
  - **위쪽 메뉴 줄** `layout/TopBar.tsx`(제목 줄을 겸한다, 높이 44): 홈 · 인스턴스 · 찾기 · 소식(안 읽음 점) … 빠른 찾기(`components/QuickFind`, Ctrl+K) · **↓ 받기와 업데이트**(`components/TasksButton`: 받는 중 + 받을 수 있는 업데이트, 인스턴스 새 버전은 `lib/updateStore.ts`, 확인하지 못한 것은 `failed`에 담아 "모두 최신"이라고 하지 않는다. 모드팩 [업데이트]는 묻는 창 없이 `packs_update`를 바로 부르고 진행은 같은 창의 "받는 중"에 보인다. 부르기 전에 `packTaskStore.markPackUpdate(id)`로 표시해서 글자가 "설치" 대신 "업데이트"가 되고, 누른 뒤 진행이 올 때까지 버튼을 잠근다) · **⋯ 더 보기**(`components/MoreMenu`: 새로고침·문제 보고. 로그는 인스턴스의 로그 칸이고, 예전 로그 화면은 빠른 찾기로만 연다. "로그 보기"는 `playFlow.openLogs`) · 전체 설정 · 계정 얼굴(`AccountCard`) · 창 버튼(`layout/WindowControls`). 홈에서는 사진 위에 얹힌다(`.on-photo`). 펼치는 작은 창은 `lib/useDrop.ts`.
  - 화면 이름(`app/pages.ts`): home · instances · find · news · log · settings. 왼쪽 줄은 없다.
  - **홈 = 사진 무대** `pages/HomePage.tsx`: 고른 인스턴스의 사진(RPG는 `HeroSlides`, 나머지는 최근 스크린샷 → 기본 사진: `lib/photos.ts`), 이름(한 줄)·상태 줄(`StatusLine`)·[관리](인스턴스 화면)·플레이(`components/PlayButton` big), 아래 선반(RPG 맨 앞, 나머지는 최근 순, ←→로 고르기), 오른쪽 위 접는 소식 판.
    플레이 글자: 로그인 전 "Microsoft로 로그인" → "받고 플레이"(처음) / "업데이트 후 플레이"(서버 모드) / "플레이". 받을 게 있어도 누르면 받고 바로 켠다. 받기만은 ⌃ 메뉴. 모드팩 새 버전은 저절로 올리지 않는다.
    홈의 소식 판·소식 점은 RPG 서버가 없는 사람에게 RPG 소식을 보이지 않는다(`newsFeed.relevant`).
    선반에서 고르면 화면은 바로 바꾸고(preview) 실제 고르기(`playFlow.selectInstance`)는 멈춘 뒤 한 번. 그동안 `holdPlay`로 플레이를 막는다.
  - **인스턴스 화면** `pages/InstancesPage.tsx`(머리의 ⋯ 메뉴 `instances/InstanceMenu`: 이름 바꾸기·폴더 열기·내보내기(`instances/ExportDialog`: 형식 인스턴스 zip(프리즘)·CurseForge·Modrinth, 이름·버전, 담을 파일 트리, 저장 위치. Rust `game/instance_export.rs`: 모드는 파일 지문으로 Modrinth(sha1)·CurseForge(murmur2)에서 찾아 주소·번호로 적고 못 찾은 것은 overrides에 담는다. 개발용 `MYLAUNCHER_TEST_EXPORT_DIR=폴더`면 저장 창 없이 그 폴더에 저장)·다시 설치(모드팩이면 같은 버전 다시 받기, 아니면 게임 파일 고치기) | 공유·멀티플레이(`instances/ShareDialog`: 공유 코드·초대 링크·친구와 같이 하기·서버 만들기) | 모드 칸이 없을 때만 타임머신·비교 | 지우기. 묶음 사이 줄 `.pm-sep`, 창이 낮으면 메뉴 안 스크롤. 모드를 바꾸는 도구(타임머신·GitHub 모드·비교)는 모드 칸 도구 줄 `instances/ModsAddMenu`([타임머신] + [+] 메뉴: 파일에서 추가·GitHub 릴리스·비교)): 왼쪽 이름 목록(찾기·정렬·묶음·바로 플레이·설치 진행), 오른쪽 `pages/instances/InstancePane.tsx`(사진 머리 + 칸 줄). 칸: 개요(`Overview`: 버전·모드 로더·로더 버전·모드 수 카드 + 모드팩 카드 [홈페이지 열기]·[보기](모드팩 상세, 윤곽선 버튼) + 할 일·월드·스크린샷) · 모드 · 리소스 팩 · 셰이더 팩 · 월드 · 스크린샷 · 로그 · 버전(모드팩이면 모드팩 버전 고르기 `PackVersionTab`, 마인크래프트 버전·로더는 모드팩이 정하므로 못 바꿈. 직접 만든 것은 `VersionTab`으로 마인크래프트 버전·로더 고르기. 서버 인스턴스는 칸 없음) · 변경내역(모드팩만, `PackChangesTab`) · 설정. 칸 목록은 `tabsFor`.
    칸 열기: `playFlow.openInstanceManage(id, tab)` → `mylauncher:inst-tab`(`{ id, tab }`, tab은 `mods`·`mods:market`·`settings:pack`처럼). 게임 중이라 고르지 못해도 볼 수는 있다(플레이만 막힘).
    새 인스턴스 창 `CreateDialog`, 파일 불러오기·끌어다 놓기, 직접 받을 파일, 모드팩 업데이트도 이 화면. `playFlow.openNewInstance(kind)` → `mylauncher:new-instance`.
  - 인스턴스 목록 `lib/instancesStore.ts`(`useInstances`, 사진·"어제"·플레이 시간 글자). 목록이 바뀌면 `mylauncher:instances`, 고른 것이 바뀌면 `mylauncher:instance`.
  - 최근 월드로 바로 들어가기 `lib/worlds.ts` → `playInstance(id, world)` → Rust `game_start`의 `world`(quickPlaySingleplayer, 마인크래프트 1.20+, 이름은 Rust가 다시 검사). 플레이 시간은 게임이 끝날 때 `instance::add_play_time`.
  - **소식** `pages/NewsPage.tsx` + `lib/newsFeed.ts`: RPG 공지(`lib/newsStore.ts`)·RPG 패치노트(`patchnotes_get` kind `server`)·런처·모드팩(kind `pack` + 인스턴스 id)을 날짜순으로. 공지 종류(Supabase category)가 `런처`면 런처 소식으로 나뉜다. 읽음 표시는 localStorage `newsRead`. 열기는 `openNews({ id | kind })`.
  - **콘텐츠 틀** `pages/instances/ContentView.tsx`: 모드·리소스 팩·셰이더 팩·월드의 설치된 목록이 같은 모양. 위에 검색칸·보기·아이콘 버튼·[받기], 아래는 폭을 다 쓰는 표(제목을 누르면 정렬, 줄을 누르면 그 아래에 자세히(월드는 펼치지 않음), 줄 끝에 켜기·휴지통). 모드는 줄 앞 체크칸으로 여러 개를 골라 켜기·끄기·휴지통(`inst_mods_set_enabled_many`·`inst_mods_delete_many`). 표는 80줄씩 이어서 그린다. 켜진 스위치는 중립색(주황은 플레이와 고른 것에만). 모드 파일 안에 그림·이름이 없으면 인터넷에서 찾은 것으로 채운다(Rust `mods/online.rs`: 파일 지문으로 Modrinth·CurseForge에 묻고 `mod-online/<id>.json`에 기억).
  - **인스턴스의 받기** `pages/instances/ContentMarket.tsx`(칸 이름 `mods:market`처럼): 모드·리소스 팩·셰이더 팩을 찾아 그 인스턴스에 넣는다. 인스턴스 화면 자리를 통째로 쓰고, 왼쪽(인스턴스 이름·종류·받을 곳·분류) + 오른쪽 목록, 누르면 상세(`find/PackDetail`에 `content`를 준 것, 그 인스턴스에 맞는 버전만). 여러 개를 누르면 차례로 하나씩 받는다. 종류·이름 비교는 `instances/content.ts`.
    `playFlow.openFind({ kind, id })`는 모드·팩이면 이 화면을 연다(모드팩만 찾기 화면). RPG 서버의 모드는 `pages/ModsPage.tsx`(같은 표 + 서버 상태 줄, 묶음마다 제목 줄, 목록 정보 `lib/modsStore.ts`), RPG 서버의 셰이더 팩(설치됨)은 `pages/mods/shaders.tsx`.
    스크린샷 칸은 `ShotsTab`. 로그 칸은 `LogsTab`([게임 기록 | 성능], 성능은 `PerfPanel`: StartupCard·MemoryCard·LoadTimeCard·SparkCard, 탭 'logs:perf'로 바로 연다. 개요에는 `PerfSummary` 한 줄과 [자세히]. 게임 기록은 그 인스턴스의 logs·crash-reports + 런처 기록, Rust `game/instance_logs.rs`: 목록에 있는 파일만, 끝 512KB만, 비밀 글자는 문제 보고와 같이 가림). 칸 목록은 `InstanceTabs.tsx`(`InstanceTabBody`, `TABS`, `VersionTab`).
  - **인스턴스 설정** `pages/instances/InstanceSettings.tsx`: 왼쪽 메뉴 없이 한 장으로 이어서 보인다(정보[이름·버전·모드팩·폴더, 버전 [바꾸기]는 `VersionTab`을 그 자리에 펼침] · 서버(RPG만, `ServerPanel`) · 메모리·Java(JVM 인자는 접기) · 게임 창 · 서버 자동 접속(서버 인스턴스 아님) · 관리) + 오른쪽 목차(넓은 창에서만). 상자 없이 제목+선, 부품은 `settingsParts.tsx`(`Sec`·`Row`), 모양은 `styles/css/isettings.css`. 저장 버튼 없이 바꾸면 바로 저장하고 안내는 `showToast`. 이 인스턴스만 바꾼 줄에는 주황 점 + [되돌리기], 맨 위에 요약 줄 + [모두 전체 설정으로](`OWN_KEYS`). 칸 이름(`settings:memory`)은 그 묶음으로 내려간다(`START_SECTION`). 목업 `docs/mockup/instance-settings.html`.
  - **찾기(종류 고르기)**: 찾기 칸 안 왼쪽의 종류 드롭다운(모드팩·모드·셰이더 팩·리소스 팩, localStorage `findKind`, `FindBar`의 `kindPicker`)으로 바꿔 찾는다. 모드로더 필터는 모드팩·모드에만, FTB는 모드팩에만. 분류는 종류+받을 곳마다 따로 기억.
    모드팩은 아래 그대로(`packs_search`). 모드·셰이더 팩·리소스 팩은 Rust `find_search`·`find_versions`(`mods/modrinth_find.rs`, 인스턴스 없이 필터 값으로 거름, 짝 `curseforge_find.rs`). 상세는 `PackDetail`의 `find` prop(들어 있는 것 칸 없음, 필터에 맞는 버전만 + [모두 보기]).
    [받기]는 `find/TargetDialog`(넣을 인스턴스 고르기: 서버·바닐라 모드·맞는 파일 없는 인스턴스는 흐리게, 맞는 순)를 열고, 받기는 인스턴스 받기와 같은 `instances/contentInstall.ts`. `playFlow.openFind({ kind })`는 id가 없고 고른 인스턴스도 없을 때만 이 화면을 그 종류로 연다. 월드는 Rust `Kind::World`(CurseForge 17, CurseForge만): `mods/world_zip.rs`가 임시 폴더에 풀어 검사(경로 탈출·링크·크기·level.dat)한 뒤 saves로 옮기고 같은 이름은 `이름 (2)`, 버전 규칙(`world_version_ok`: 인스턴스가 더 옛 버전이면 거부, 더 새 버전이면 화면이 확인, 모르면 경고)은 `content.ts`의 `worldFit`과 같다. 월드 칸에서 받는 중 줄을 본다. 데이터 팩은 Rust `Kind::Data`(project_type datapack·CurseForge 6945, 로더는 `datapack` 파일만)이고 넣는 곳이 월드라 `inst_find_install`의 `world`(필수, `datapack_dir`가 saves 안에 실제 있는 월드만 허용 → `saves/<월드>/datapacks`)와 창의 월드 고르기(인스턴스 줄 아래 펼침). 받는 중 줄은 인스턴스의 월드 칸에 보인다.
  - **모드팩 찾기** `pages/FindPage.tsx`: 왼쪽 필터(받을 곳·버전·로더·분류, 접을 수 있음) + 오른쪽 찾기 줄과 목록(줄/카드, 아래로 내리면 이어서 받음). 받을 곳 "모두"는 Modrinth+CurseForge를 같이 찾아 섞는다(열쇠가 없으면 Modrinth만, 한쪽 분류만 고르면 그쪽만). 두 곳에 같이 있는 것은 한 줄로 합친다(`pages/find/merge.ts`: 이름이 같고 만든 사람이 같거나 설명이 똑같으면. 남는 쪽은 Modrinth, 다른 쪽은 `Found.alt`. 그림은 Modrinth 것, 다른 쪽만 움직이는 그림(.gif·CurseForge 큰 .webp)이면 그쪽). 합친 줄은 받은 수를 사이트마다 보이고(많이 받은 순은 더한 값), [설치]·[받기]를 누르면 `find/VersionPickDialog`를 연다: 위에서 받을 곳(Modrinth|CurseForge, localStorage `pickSite`)과 고르기 칸(마인크래프트 버전·로더·종류, 처음은 모든 종류)을 고르고, 아래 표(두 곳 버전을 합친 목록, "있는 곳" 아이콘은 표시만, 가장 새 정식 버전에 "추천")에서 줄 끝 [설치]를 누른다. 고른 곳에 없는 버전은 "…에만 있어요". 두 곳에서 같은 쪽(50개씩)을 받아 합치고 쪽 넘기기(`find/list.tsx`의 `Pager`, 버전 칸과 같이 씀)는 고르기 칸 줄 오른쪽에. 마인크래프트 버전·로더는 사이트에서 거른다(`load`의 `PickQuery`). 같은 버전은 파일 지문 sha1(Rust `version_row`·`versions_out`의 `sha1`)이 같거나, 없으면 버전 번호·마인크래프트 버전·로더가 같고 올린 날이 7일 안. 인스턴스의 받기 화면도 같다. 상세는 Modrinth 쪽을 연다. 줄에 올리면 [설치](필터에 맞는 가장 새 정식 버전, 모드 로더가 여럿이면 버전 칸을 열어 고르게 한다)와 [버전 고르기], 누르면 상세. 결과마다 `provider`가 붙는다. 설치를 시작하면(파일 불러오기·끌어다 놓기도) `playFlow.packStarted`가 인스턴스 화면으로 옮겨 설치하는 모습(`instances/InstallPane`: 진행 막대 + 이번 설치의 기록)을 보이고, 끝날 때까지 보고 있으면 그 인스턴스를 고른다. 글자·분류 이름은 `pages/find/labels.ts`, 목록·필터 부품 `pages/find/list.tsx`, 찾기(섞기·이어 받기) `pages/find/useFindSearch.ts`(둘 다 받기 화면과 같이 쓴다). 보기·필터 펼침은 localStorage(`findView`·`findFilters`). 뒤로를 화면이 먼저 쓰려면 `usePageBack`(`mylauncher:back`을 막는다). 뒤로 버튼은 위쪽 줄이 아니라 화면 안에 내용과 같은 줄로 하나만 둔다(`components/BackButton`: 상세의 사진 왼쪽 위, 내려가면 칸 줄 맨 앞 · 받기 화면의 인스턴스 이름 앞 · 로그와 전체 설정의 제목 앞).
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
  - **집 서버 목록(`mods/home.rs`)**: 서명된 원격 설정에 `homeServer {url, publicKey, certSha256}`가 있으면 정식 목록은 집 서버(홈 서버 컨트롤의 "런처 배포", 기본 포트 7481)에서 먼저 받는다. https인데 인증서는 스스로 만든 것이라 인증 기관 대신 `certSha256`(인증서 SHA-256)만 믿고, 프록시·넘어가기는 쓰지 않는다. 목록 서명 머리말 `MyLauncher-Web home-pack`(`update/config.rs` `verify_home_pack`), 번호 `seq`가 지난번(`<데이터 폴더>home-pack-seq.json`, 공개키가 바뀌면 처음부터)보다 작으면 거부. 파일 주소 `files/<sha256>`는 목록 주소 기준으로 바꾸고, 그 호스트·포트의 `/files/<64자>`만 `is_allowed_url`이 허용한다. 받지 못하면 이유(`homeError`)를 로그에 남기고 GitHub 목록으로. 시험판 목록(preview)은 GitHub만. 형식: 홈 서버 컨트롤 저장소 `docs/launcher-distribution.md`.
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
- **모드팩 공유 코드**: `packs/share.rs`(`ML1-`+base32), 인스턴스 ⋯ 메뉴 › 공유·멀티플레이 › 공유 코드 [복사], 새 인스턴스 창 "공유 코드" → `dialogs/ShareCodeDialog`.

## 2026-12 추가 기능 2 (docs/next-plan.md의 R~AK 1~3단계)
- **모드 위키·이슈·소스(AC)**: `mods/online.rs`의 `links`(Modrinth·CurseForge 정보, 캐시 v2). 여는 것은 `open_mod_link(id,file,kind)` — 화면이 주소를 보내지 않고 Rust가 기억한 주소만 연다. `packs::LINK_HOSTS` 밖이면 `needConfirm`으로 한 번 묻는다.
- **노트북 외장 그래픽(V)**: `game/gpu.rs`. 설정 `gpuHighPerf`(게임 기본값 화면, 그래픽 카드가 둘 이상일 때만 보임). 켜기 직전에 HKCU `UserGpuPreferences`에 그 java.exe를 적고, 끄면 **우리가 적은 값만** 지운다(`user_data/gpu-prefs.json`).
- **두 인스턴스 비교(AF)**: `mods/compare.rs`(`inst_compare`), 모드 비교는 modId 기준 `mods/diff.rs`(meta 캐시 v6에 modId 추가). 한쪽에만 있는 모드 복사 `inst_mods_copy_from`(맞지 않으면 `needConfirm`). 버전·로더가 다르면 모드 칸 위에 미리 한 줄(`.cmp-warn`). 화면 `instances/CompareDialog`(모드 칸 [+] 메뉴 `ModsAddMenu`, 모드 칸이 없는 바닐라·서버 인스턴스는 ⋯ 메뉴).
- **초대 링크(AK 1차)**: `mylauncher://pack/<공유 코드>?server=…`. `packs/invite.rs`가 실행 인자에서 읽고(처음 켤 때 `receive(None)`, 이미 켜져 있으면 single-instance가 넘겨줌) `mylauncher:invite`로 알린다. 화면은 `ShareCodeDialog`가 코드를 채워 확인만 하고, 설치는 사용자가 누른다. 등록은 tauri.conf `plugins.deep-link.desktop.schemes`(설치 프로그램이 등록).
- **같은 파일 합치기(R)**: `game/dedup.rs`. 대상은 인스턴스 mods·resourcepacks·shaderpacks 바로 안의 .jar·.zip·.disabled(4KB 이상)만. config·saves는 하지 않는다. `dedup_scan`(크기 같은 것만 sha1, `user_data/dedup-cache.json`)·`dedup_run`(begin_exclusive_task로 게임이 하나라도 켜져 있으면 거부하고 게임 시작을 막고, `.mlswap`으로 바꿨다가 실패하면 되돌림, 다음 실행 때 남은 `.mlswap` 정리, 아무도 안 쓰는 store 파일은 휴지통). 다른 드라이브·FAT32/exFAT는 건너뛰고 이유를 보인다. **파일 내용을 덮어쓰는 코드는 먼저 `dedup::break_link`** (지금은 모드팩 덮어쓰기 풀기 `packs/mod.rs` 한 곳. 받기·복사는 임시 파일 → 이름 바꾸기라 괜찮다). 받기 전에 store에 같은 sha1이 있으면 링크(`download.rs fetch_one`, 설정 `dedupNew` 기본 켜짐). 용량 합계는 `shared_bytes`만큼 뺀다(`usage.rs`). 화면은 설정 › 저장 공간. **런처 업데이트 뒤 한 번 권하기**: `lib/playFlow.ts offerDedup`이 "바뀐 점" 창이 닫힌 뒤 `dedup_scan`으로 찾아 100MB 이상이면 `dialogs/DedupOfferDialog`([나중에]·[정리하기] = `dedup_run`). 찾기에 성공하면 설정 `dedupOffered`를 켜서 다시 묻지 않는다(처음 쓰는 사람은 바로 켬). 게임이 켜져 있거나 다른 창이 떠 있으면 다음 실행 때 다시.
- **메모리 그래프(X)**: `game/metrics.rs`. 게임을 켠 뒤 2초마다 프로세스 작업 집합·PC 남은 메모리, Java 9 이상이면 실행 인자에 `-Xlog:gc:file=logs/gc.log…`(상대 경로: 게임 폴더가 작업 폴더)를 더해 GC 뒤 heap을 읽는다(사용자가 GC 로그 인자를 적었으면 안 더함). 켜기 전에 `logs` 폴더를 만든다(`prepare_gc_log_dir`, 없으면 Java가 켜지지 않음. 못 만들면 인자를 빼고 켬). 최근 10분만 메모리에. 경고 `check`: 1분 동안 GC 뒤 heap ≥ 최대 90% / PC 남은 1GB 미만 3번 → `game:memory-warning` 한 번(`lib/memoryWatch` 토스트). 로그 칸 › 성능 `instances/MemoryCard`(`game_memory`). Java 앞에 명령을 붙이면 프로세스 메모리는 재지 않는다.
- **게임 여러 개 같이 켜기(Z)**: `game/mod.rs`의 `GameState` = 받기·준비·긴 작업 하나(`prep`, `prep_id`: 게임 준비면 그 인스턴스, 모드팩 받기 등은 None) + 켜진 게임 `games: HashMap<id, GameRun>`. 확인 함수 셋:
  - `is_running()` = 하나라도 켜짐·받는 중 → **공용 파일**: 게임 폴더 옮기기(`move_library`), 캐시 모두 지우기, 월드 복원(`backups_restore`), 런처 업데이트 설치(`update/`), 런처 끄기(Flags.busy).
  - `is_busy(id)` = 그 인스턴스의 게임이 켜짐 / 그 인스턴스를 준비 중 / 어느 인스턴스인지 모를 긴 작업 중 → **인스턴스 하나**: 지우기·버전 바꾸기, 월드·백업(`instance_files`), 모드·팩·셰이더 칸(`server/content::blocked`, `mods/list.rs`, `shaders.rs`), 로그 정리(고른 인스턴스), 서버 모드 되돌리기(rpg-server), 월드 복사(보내는 쪽·받는 쪽 둘 다), 모드팩 업데이트(target).
  - `is_preparing()` → 인스턴스 고르기·RPG 서버 추가 (게임 중에는 된다).
  - `begin_task`(모드팩 설치·가져오기·서버 모드 되돌리기)는 다른 prep만 없으면 게임 중에도 된다. `begin_exclusive_task`(같은 파일 합치기)는 게임이 하나라도 켜져 있으면 거부.
  - `game_start`: 받기·준비 중이면 거부, 같은 인스턴스가 켜져 있으면 거부, 다른 게임이 켜져 있으면 설정 `multiGame`(기본 켜짐)이 꺼졌을 때와 받기만·검사일 때 거부. 거부 이유는 `알림: ` 로그(화면 토스트).
  - 이벤트 `game:runs` `{prep, prepId, games:[{id,name}], allowMulti}` ↔ `lib/gameRuns.ts` (명령 `game_runs`로 처음 한 번). 옛 `game:state`는 하나라도 하는 중이면 running (화면은 더 듣지 않음). 플레이 바(`playFlow.applyRuns`)는 고른 인스턴스 기준이고, 다른 게임이 켜져 있으면 "같이 켜기".
  - 같이 켜기 전 `game_check_second`: 최대 메모리 합 + 2GB > PC 메모리, 같은 서버 주소에 자동 접속 → 토스트 [그래도 켜기] (막지 않음).
  - 인스턴스별: 게임 로그 줄(같이 켜져 있으면 `[게임] [이름] `), 튕김 안내·문제 보고(꺼진 게임 기준), 플레이 시간, 메모리 그래프(`metrics` 인스턴스마다), 창 숨기기·내리기는 첫 게임 때·마지막 게임이 꺼질 때. 다른 게임이 켜져 있으면 "켜면 런처 닫기"를 하지 않는다. 위쪽 줄 "인스턴스" 옆에 켜진 게임 수(2개 이상).
- **친구와 같이 하기(AE, e4mc)**: `mods/e4mc.rs`. 인스턴스 ⋯ 메뉴 › 공유·멀티플레이(`instances/ShareDialog`) › 친구와 같이 하기 [켜기]/[끄기] (`inst_e4mc_status`·`inst_e4mc_enable`·`inst_e4mc_disable`, 게임 중 거부). 처음 한 번 동의(설정 `e4mcAgreed`, 아니면 `needConsent`) → 꺼 둔 e4mc가 있으면 이름만 되돌리고, 없으면 Modrinth `qANg5Jrr`에서 맞는 버전(정식판 먼저, sha1). 맞는 버전이 없으면 `unsupported`(Forge는 1.20.6까지) → '서버 만들기' 안내. 끄기는 `.disabled`. e4mc 파일 알아보기: mod-meta의 modId `e4mc`, 아직 안 읽었으면 이름(`e4mc-`·`e4mc_minecraft-`). 게임 로그 줄(`game/mod.rs` pump)에서 `Domain assigned: <x>.e4mc.link`만 찾아 `game:e4mc-domain` → `lib/friendPlay.ts` [복사] 토스트. 친구 쪽은 e4mc가 없어도 된다.
- **전체 검색(AG)**: 빠른 찾기(`components/QuickFind`)를 열 때 `game/search.rs` `search_index`로 모든 인스턴스의 모드(mod-meta 캐시의 이름·modId, 없으면 파일 이름)·월드(saves 폴더 이름)·리소스 팩·셰이더 팩 이름을 받는다(디스크를 새로 훑지 않음, 2만 줄까지, 실제 3400줄에 0.4초). 두 글자 이상 치면 종류마다 30개까지 + "설정에서 찾기"(`settingsStore.searchSettings` → `mylauncher:settings-search`)·"모드 찾기"·"모드팩 찾기"(`FindTarget.query`). 설정 묶음(메모리·Java 등)은 늘 목록에 있다. 고르면 `lib/searchJump.ts`에 걸러 둘 글자를 맡기고 그 칸을 연다(`ContentView`·`ContentMarket`이 처음 그릴 때 `takeStartFilter`).
- **버전 올리기 도우미(T)**: `mods/upgrade.rs`. 직접 만든 인스턴스만(모드팩·rpg-server·managed는 거부, 목표는 모드 로더가 있는 버전만). `inst_upgrade_check(id,mc,loader,loaderVersion)` → 모드마다 `ok|missing|unknown|blocked`: Modrinth `version_files`(아는 파일인지) + `version_files/update`(새 mc·로더의 최신) → 못 찾은 것은 CurseForge 열쇠가 있을 때 지문(`online::prints`, `fingerprints/432`) → `files_for`(정식판 먼저). `inst_upgrade_run(…,name)`: `is_busy(id)`면 거부, `begin_task`, `instance::create`로 새 인스턴스(설정·아이콘·권장 메모리·배경 복사) → instance.json·mods·logs·crash-reports 빼고 복사 → mods: 찾은 것은 새로 받기(sha1, 꺼 둔 모드는 `.disabled` 이름으로), 못 찾은 것은 `<이름>.jar.disabled`로 복사, 모드 아닌 파일·폴더는 그대로. 실패하면 새 폴더를 휴지통. 진행 줄 이벤트 `inst:upgrade-progress`. 새 버전이 따로 필요로 하는 의존 모드는 아직 더하지 않는다. 화면: 버전 칸 [복제해서 옮기기] → `instances/UpgradeDialog`.
- **월드 옮기기 검사(AD)**: `game/world_check.rs`. level.dat(NBT, flate2로 직접 읽음, 64MB까지)에서 버전(`Data.Version.Name`·`DataVersion`)과 Forge의 `fml.LoadingModList`·`fml.Registries`(블록·아이템을 넣은 모드 = 레지스트리 이름의 앞부분)를 읽는다. Fabric은 모드 목록이 없어 "알 수 없음". `world_check(id,name,to)` → `{newer,older,loader,missing,missingOther}`, `inst_world_copy`(게임 중 거부, 원본은 그대로, 인스턴스 폴더의 `.mltmp-world-*`에 복사한 뒤 `saves`로 이름 바꾸기, 같은 이름이면 `world_zip::free_name`). 화면: 월드 줄의 복사 버튼 → `instances/WorldCopyDialog`. CurseForge 월드 받기(`curseforge_find.rs`)도 같은 경고(`warnings_for`).
- **모드별 로딩 시간(Y, Forge만)**: `game/loadtime.rs` `inst_load_times`. 마지막 `logs/debug.log`의 `modloading-worker-N` 줄 중 AutomaticEventSubscriber "Attempting to inject … for <modid>" 사이 간격 = 그 모드 생성자 시간(대략). 시각은 HH:MM:SS.mmm만 읽는다(날짜 부분은 언어마다 다름). 화면 `instances/LoadTimeCard`(로그 칸 › 성능, 게임 중엔 숨김. 처음 5개·[모두 보기], 1등 막대만 주황, 설명은 ⓘ 도움말).
- **느린 원인 찾기(W, spark)**: `mods/spark.rs` `inst_spark_summary`. crate `prost`로 손으로 적은 메시지(SamplerData 1·2·3, ThreadNode 1·3·4·5, StackTraceNode 3·4·8·9, metadata.sampler_mode 15)를 읽는다. 트리는 납작한 post-order 배열, times는 아래를 포함한 값 → 자기 시간 = 내 것 − 자식 합. 주인은 가장 가까운 `class_sources`(클래스 → 모드) 프레임, 없으면 "마인크래프트·자바". sleep·park·wait 아래는 "쉬는 시간"으로 뺀다. 파일은 `<인스턴스>/config/spark`(또는 `spark`)의 가장 새 `.sparkprofile`. 화면 `instances/SparkCard`(로그 칸 › 성능): spark 넣기(Modrinth `l6YH9Als`, 누를 때만), 명령 `/sparkc profiler start --timeout 60 --save-to-file` 복사, 상위 5개와 [끄고 해 보기](`inst_mod_set_enabled`, 토스트에 다시 켜기).

## 2026-12 추가 기능 3 (docs/next-plan.md의 H~Q)
- **실행 전 모드 확인(H)**: `mods/conflicts.rs`. `mods_check_conflicts(id)` → `{problems:[{kind: duplicate|missing|loader|version, key, title, files, fix: trashOlder|disable|enable|findMissing, modId}]}`(타입은 `lib/playDialogs.ts` ModProblem). jar마다 주는 modId(jar 안 jar `META-INF/jarjar`·`META-INF/jars` 두 겹까지, Fabric `provides`, Essential 불러오기 jar는 `essential`)·필수 의존(Forge `mandatory=true`/`type="required"`, NeoForge는 type이 없으면 필수, `side="SERVER"` 제외, Fabric `depends`, Quilt 선택 의존 제외)·버전을 읽어 `mod-deps/<id>.json`에 크기·수정 시각과 기억(버전·로더가 바뀌면 처음부터). 로더·버전 검사는 `compat::check_jar_with(lenient)`: 같은 마인크래프트 줄(1.21 ↔ 1.21.1)을 적은 범위는 문제로 보지 않는다. 로더는 그 로더가 읽는 정보 파일을 먼저(Forge는 mods.toml, NeoForge는 neoforge.mods.toml), **1.13 아래 Forge는 mcmod.info만**(`compat::is_legacy_forge`, E에도 적용). Forge 서비스(ITransformationService·IModLocator)로 켜지는 jar와, Sinytra Connector(`connectormod`)가 있을 때의 Fabric jar는 경고하지 않는다. RPG 서버 인스턴스는 서버 목록 파일(`read_state`)끼리의 문제는 알리지 않는다.
  - 고치기 `mods_fix_conflict(id, key)`: 문제를 다시 찾아 그 key가 있을 때만. 같은 모드 → 버전이 가장 높은 것(모르면 최근 파일)만 남기고 휴지통, 안 맞는 jar → `.disabled`, 꺼 둔 jar에 든 의존 → 켜기. 빠진 모드는 받지 않고 그 인스턴스의 모드 받기 칸을 modId로 연다.
  - 화면: `lib/playFlow.ts`의 `continueLaunch`(메모리 안내 다음, 같이 켜기 확인 전. 메모리 창의 `launch`도 여기로) → `dialogs/ConflictDialog`. 설정 `modCheck`(기본 켜짐, 인스턴스 설정 › 관리에서 덮어쓰기 `Overrides.mod_check`). [그래도 시작] 횟수·"다시 보지 않기"는 localStorage `mylauncher:modcheck-count:<id>`·`mylauncher:modcheck-ignore:<id>`. 확인 중 단계 이름은 따로 두지 않았다(기억해 둔 것을 쓰면 0.1초 안팎, 735개 첫 확인 약 2~3초).
  - 시험: 가짜 jar로 중복·필수 없음·선택만 없음·jar 안 jar·Fabric jar in Forge·꺼 둔 의존, 실제 인스턴스 `cargo test live_conflicts -- --ignored --nocapture`(읽기만, 기억 파일은 임시 폴더).

- **런처 게임 설정(I)**: `game/game_options.rs`. `<데이터 폴더>game-options.json` `{groups:{keys,mouse,view,lang,sound}, values, style: modern|legacy, from, updated}`. 묶음: `key_*` / `mouseSensitivity·invertYMouse·rawMouseInput` / `fov·guiScale` / `lang` / `soundCategory_*` (그래픽·시야 거리·전체 화면은 안 함). 명령 `game_options_get|import(id)|set(changes)|clear` ↔ `lib/gameOptions.ts`, 화면 `pages/settings/GameOptionsCard`(설정 › 게임, 맞출 묶음은 칩 한 줄 `sp-seg` + aria-pressed, 칩에 마우스·Tab을 두면 아래 줄 `gopt-hint`에 설명). 게임 시작 직전 `ensure_default_options`·`sync_language` 다음에 `apply`: 켠 묶음의 저장된 키만 덮어쓰고 없으면 끝에 더함(줄 순서·BOM·CRLF 그대로, 없는 파일은 새로). 키 묶음은 1.13 기준 모양(`style_for`)이 같을 때만. 인스턴스별 끄기 `Overrides.game_options_sync`(전체 기본 `gameOptionsSync` 켜짐, 화면에는 인스턴스 설정 › 관리에만). 게임이 끝나면 `on_exit`가 맞춘 값과 달라진 수를 `game:options-changed {id,name,count}`로 → 토스트 [저장](= 그 인스턴스에서 다시 가져오기).
- **새 인스턴스 기본 옵션**: 설정 › 게임 기본값의 접는 칸(`pages/settings/GameSection`). ① `ensure_default_options`(game/mod.rs): options.txt가 **없을 때만** 만들며 한국어·접근성 안내 끔·소리(`optVolume`·`optMusic`)·`DEFAULT_OPTION_LINES`(튜토리얼·자동 점프·멀티 경고·내레이터). ② 마우스·화면 `optMouseSens`(0~200%, 파일엔 ÷200)·`optInvertMouse`(반전)·`optFov`(30~110, 파일엔 (fov−70)/40)·`optGuiScale`(0=자동~4): `first_option_lines`가 **게임 기본값과 다른 것만** 줄로 만들고, `Instance.first_options`가 켜진 인스턴스를 처음 켤 때 `apply_first_options`로 한 번 넣은 뒤 표시를 끈다(options.txt가 있어도 = 모드팩에도). 표시는 직접 만들기(`instance_create`)·모드팩 새로 설치(`packs` start)만 켠다. 예전 인스턴스(값 없음 = false)·복제(버전 올리기·GitHub 시험)·다른 런처에서 가져오기는 건드리지 않는다. 순서: ensure_default_options → apply_first_options → 언어 맞추기 → 런처 게임 설정 apply(켠 칩은 매번 덮음). 시험 `game::first_options_tests`.

- **계정 여러 개(J)**: `account/auth.rs`. 저장 `accounts-tauri.bin`(DPAPI) `Store{active: UUID, list:[Saved]}` 최대 5개(`MAX_ACCOUNTS` ↔ `lib/accountStore.ts`). 처음 읽을 때 새 파일이 없으면 예전 `account-tauri.bin`(없으면 옛 Electron `account.bin`)을 목록에 넣는다. 예전 파일은 남겨 두고, 그 계정을 로그아웃할 때 지운다. `save`(갱신: 고른 계정 그대로)·`save_login`(목록에 넣고 고름, 5개 넘으면 오류)·`switch`·`remove(id)`(마지막이면 `account-import-off` 표시). 세션 캐시는 `provider:UUID`로 구분. 명령 `auth_list`(이름·UUID만, refresh token은 안 보냄)·`auth_switch(id)`(게임 켜짐·받는 중이면 거부)·`auth_logout(clearBrowser, id?)`(목록에 있는 id만). 화면: `components/AccountCard`(다른 계정 목록·얼굴·[계정 추가]·줄마다 로그아웃), `dialogs/LogoutDialog`(그 계정 이름).
- **스킨 바꾸기(K)**: `account/skin_change.rs`. PNG 서명·64×64/64×32·24KB 이하, 팔 모양 classic|slim. 64×64면 오른팔 바깥 두 줄이 투명한지로 얇은 팔을 짐작. `POST api.minecraftservices.com/minecraft/profile/skins`(multipart 본문은 직접 만들어 reqwest 기능을 늘리지 않음), 되돌리기 `DELETE …/skins/active`. 성공하면 `skin::forget`+스킨 캐시 파일 지움. 최근 12개 `<데이터 폴더>skins<sha1>.png`+`recent.json`(이름은 `clean_name`으로 글자만). 기본 스킨 9개(`DEFAULT_SKINS`)는 meta/versions에서 `player/wide/steve.png`가 든 첫 jar를 열어 wide·slim 두 벌을 읽음(받지 않음, 목록에 있는 이름만). 명령 `skin_pick`·`skin_preview(path)`·`skin_apply(source:{path}|{recent}|{default}, variant)`·`skin_reset`·`skin_recent`·`skin_defaults`. 화면 `dialogs/SkinDialog`: 왼쪽 `components/SkinModel`(CSS 3D 상자 6면에 스킨 칸을 붙임, 끌기·←→로 돌리기, 휠로 크게, 앞/뒤/돌리기, 팔 모양), 오른쪽 카드 [PNG 올리기]·지금 스킨·최근·기본 스킨. 고르기만으로는 안 바뀌고 [적용]에서만 보냄. 계정 칸·설정 › 계정의 [스킨 바꾸기]로 연다.
- **타임머신(L)** (화면 이름 **되돌리기**, 창 제목 "예전 상태로 되돌리기"): `game/timemachine.rs`. 파일 내용은 같은 파일 합치기(R)와 같은 `<게임 폴더>/snapshots/store/<sha1 앞 2자>/<sha1>`, 기록은 `snapshots/records/<id>/<밀리초>.json` `{time, reason, auto, files:[{path,sha1,size,mtime}], mods:[ModEntry]}` (계획의 `snapshots/<id>`는 store와 이름이 겹칠 수 있어 records 밑으로). 담는 것 `DIRS`(mods·config·defaultconfigs·kubejs·resourcepacks·shaderpacks)·`FILES`(options.txt·instance.json), 링크(심볼릭·정션)·임시 파일·1GB 넘는 파일은 건너뜀. **mods·resourcepacks·shaderpacks 바로 안의 jar·zip·disabled만 하드 링크**(안 되면 복사), config 등 게임이 그 자리에서 고쳐 쓰는 파일은 언제나 복사.
  - 자동 기록 `auto(id, reason)`/`auto_blocking`: 모드 켜고 끄기·지우기·넣기·복사·업데이트·받기, 팩 넣기·지우기, 모드 문제 고치기, 버전 바꾸기, 모드팩 업데이트 직전. 1분 안의 자동 기록이 있거나 지난 기록과 같으면 건너뜀. 지난 기록과 크기·고친 시각이 같은 파일은 지문을 다시 계산하지 않는다(큰 모드팩 첫 기록은 50~80초 → 그다음은 약 2초). 그래서 **기록이 하나도 없으면 기다리지 않고 뒤에서 "처음 기록"**을 만든다. 같은 인스턴스를 동시에 두 번 기록하지 않음(`TAKING`). 설정 `timeMachine`(기본 켜짐).
  - 남기기: 최근 20개 + 그보다 오래된 것은 2주 안에서 하루 하나(`to_keep`). 지운 뒤 `dedup::clean_store(store, referenced)` — **같은 파일 합치기의 store 정리도 기록이 쓰는 지문은 남긴다.** 인스턴스를 지우면 `forget`.
  - 되돌리기 `tm_restore(id, time)`: 이 인스턴스 게임·준비 중이면 거부, `begin_task`. 지금 상태를 "되돌리기 전"으로 먼저 기록 → 기록의 모든 경로 `safe_rel`(..·절대 경로·범위 밖 거부) 확인, 필요한 store 파일 지문이 하나라도 안 맞으면 아무것도 안 바꿈 → 기록에 없는 파일은 `snapshots/removed/<시각>`에 모아 한 번에 휴지통 → 다른 파일만 `.mlrestore`로 놓고 바꿔 끼움.
  - 명령 `tm_list`(바로 앞 기록과 모드 +−↑)·`tm_snapshot`·`tm_preview`(지금 → 기록: `mods/diff.rs` + 켜짐·꺼짐만 다른 모드 `diff::toggled` + 파일 수. 화면은 켜고 끈 수만큼 파일 되살림·휴지통 수에서 뺀다)·`tm_restore`·`tm_usage`(기록만 쓰는 store 크기)·`tm_clear_all`. 화면 `pages/instances/TimeMachineDialog`(모드 칸 도구 줄 `ModsAddMenu`, 모드 칸이 없으면 인스턴스 ⋯ 메뉴), 설정 › 저장 공간에 자동 기록 스위치·쓰는 공간·[모두 지우기].
  - 시험: 같은 내용 한 벌·jar 링크/config 복사·되돌린 뒤 지문 같음·링크 실패 시 복사·정션 건너뜀·1분 묶음·남기기 규칙·나쁜 경로와 빠진 store 거부. 실제 인스턴스 읽기만 `cargo test live_timemachine_scan -- --ignored --nocapture`.
- **바뀐 점 정리(M)**: `mods/patchnotes.rs`. 비교는 `mods/diff.rs`의 `diff` 하나(modId 기준, 못 읽으면 파일 이름). `markdown(changes)` → `## 추가`·`## 업데이트`(이름 · 옛 → 새)·`## 삭제`, `summary` → `{added, updated, removed, same, markdown, changes}`(타입 `pages/instances/types.ts` PatchNotes). 세 곳:
  1. 모드팩 업데이트 묻기 전 `packs::packs_update_preview(id, versionId)`: 새 버전의 모드팩 파일을 pack-cache에 받아(업데이트 때 다시 씀) 파일 목록을 읽고 `.mylauncher-pack.json`의 `mods/`와 비교. 받기 전이라 jar 안은 못 읽어서 **파일 이름 앞부분(`stem`: 숫자로 시작하는 조각·로더 이름 앞까지)으로 짝짓고** `split_name`으로 "이름 · 버전"을 만든다. 예전 목록이 없으면 `known:false`(화면은 수를 안 보임). 막힌 CurseForge 모드팩은 비교 안 함. 화면: `InstancesPage` updatePack의 확인 글.
  2. 타임머신 `tm_notes(id, time)`: 그 기록과 바로 앞 기록 → [앞 기록과 바뀐 점 복사].
  3. 내보내기 `inst_export_notes(id)`: `<데이터 폴더>export-mods/<id>.json`(내보낼 때마다 `remember_export`)과 지금 모드 비교 → ExportDialog의 "바뀐 점" 칸 초안. 비어 있지 않으면 `Options.notes`로 보내 압축 파일 맨 위에 `CHANGELOG.md`.
  - Modrinth·CurseForge 바뀐 점 링크는 아직 안 붙인다(로컬 jar는 프로젝트 번호를 모름). RPG 서버 목록 바뀜 초안도 아직.
  - 시험: stem·split_name, modId 비교(이름만 바뀐 jar·modId 없는 jar), 모드팩 파일 짝짓기. 실제 서버 `cargo test live_pack_update_preview -- --ignored --nocapture`(Modrinth Fabulously Optimized 옛 버전으로 임시 인스턴스, 같은 버전 = 바뀜 0, 최신과 비교 초안 출력).
- **튕김 모아 보기(O)**: `game/crash_groups.rs`. `cause_of(오류 보고서, hs_err, 게임 로그, 종료 코드)`: 오류 보고서의 Description·첫 예외 줄·모드 쪽 첫 호출 줄(자바·마인크래프트·로더 패키지는 건너뜀)·Forge "Failure message:" 줄(최대 3개, `Mod a requires b`의 a·b는 관련 모드), 없으면 hs_err의 Problematic frame, 없으면 게임 로그 끝 300줄의 예외 줄, 다 없으면 `exit:<코드>`. `normalize`로 줄 번호·주소·람다 번호·[스레드] 머리·큰 숫자를 지우고 관련 모드와 함께 sha1 앞 16자 = 지문. 제목은 `report::clean_report_text`(사용자 폴더 → %USERPROFILE%).
  - 기록 `<데이터 폴더>crash-groups.json` `{groups:[{fp,title,mods,count,first,last,instances,fixes}], pending:[{id,fp,mods}]}`(최근 50 묶음). `game/mod.rs` on_exit: 튕기면 `on_crash` → `game:crashed`에 `id`·`group{count,fixes,mods:[{file,name}]}`. 잘 끝났고 1분 넘게 돌았으면 `on_good_exit`: 그 인스턴스가 튕긴 때의 모드 목록과 지금을 비교해(`fix_text`: 끄기·지우기·업데이트·넣기) 그 묶음의 "고친 방법"으로. (타임머신 기록 대신 튕긴 때 모드 목록을 직접 적어 둔다.)
  - 화면: `CrashDialog`에 "전에도 같은 이유로 튕겼어요 (N번). 그때는 'OO 모드 끄기'로 해결됐어요", 관련 모드가 이 인스턴스에 켜져 있으면 [OO 끄고 다시 시작](`crash_disable_mod(id, file)` → 켜진 jar만 .disabled → `playInstance`, RPG 서버 인스턴스는 안 보임). 로그 화면 [튕김 기록] → `dialogs/CrashGroupsDialog`(`crash_groups_list`·`crash_groups_clear`).
  - O-3(만든 사람에게 GitHub 이슈로 알리기)은 모드팩 정보에 `issues` 주소가 없어서 아직 안 만듦.
  - 시험: 같은 원인 다른 줄 번호 → 같은 지문, 다른 원인·종료 코드 → 다른 지문, 잡음 지우기, 사용자 경로 가리기, 묶기·고친 방법 배우기. 실제 오류 보고서 읽기만 `cargo test live_crash_groups -- --ignored --nocapture`(이 PC: 내 서버 오류 보고서 10개 → 2묶음).
- **튕기는 모드 자동으로 찾기(S)**: `mods/bisect.rs`. 시작할 때 켜진 jar = 후보. 판마다 후보 절반쯤을 `.disabled`로 끄고(`split`: 같이 끌 모드가 적은 것부터, 후보를 다 끄지는 않음) 게임을 켠다. 끈 모드를 꼭 필요로 하는 모드(`conflicts::jar_infos`의 requires·provides, jar 안 jar 포함, 아무도 주지 않는 modId는 무시)도 `closure`로 같이 끈다. 이미 범인이 아닌 모드는 켜 둔다. 문제가 그대로 나면 범인은 켜 둔 후보에, 안 나면 꺼 둔 후보에 → 1개가 남으면 끝(400개 ≈ 9판), 서로 꼭 필요로 해서 못 나누면 남은 후보를 보여 준다.
  - 진행 기록 `<인스턴스>/.mylauncher-bisect.json`(`State`: fp·original·suspects·off·phase test|ask|done·rounds·culprit). 시작 전에 되돌리기 자동 기록("튕기는 모드 찾기 전"). 끝내기·그만두기 `bisect_stop(id, disable)`는 시작할 때 켜짐·꺼짐으로 되돌리고(이름 끝 .disabled만), disable이면 범인과 그것을 꼭 필요로 하는 모드만 끈다.
  - 판정: `game/mod.rs` on_exit에서 찾는 중이면 `bisect::on_exit` → 판단은 `exit_outcome`(파일을 안 건드려 시험함) → 시작한 튕김 지문(crash_groups `fp`)과 같은 이유로 튕기면 바로 다음 판, 다른 이유로 튕기거나 정상 종료면 `ask`(사람이 [문제가 났어요]·[문제 없었어요]·[이번 판 다시]). 지문 없이 시작하면 튕김 = 문제. 찾는 동안에는 로딩 시간 기록·튕김 묶음·고친 방법 배우기·튕김 안내 창을 건너뛰고 `bisect:update`만 보낸다.
  - 찾는 동안 그 인스턴스 모드·팩 칸은 막힌다(`server::content::blocked`, 고른 인스턴스용 `mods/list.rs` 켜고 끄기·지우기·옮기기도).
  - 명령 `bisect_start(id, fp?, title?)`·`bisect_status`·`bisect_list`·`bisect_answer(id, bad)`·`bisect_retry`·`bisect_stop`. 화면: `CrashDialog`의 [튕기는 모드 찾기](RPG 서버 인스턴스는 안 보임) → `lib/bisect.ts`(타입 `BisectState` ↔ Rust `view`) → `dialogs/BisectDialog`(판이 준비되면 `playInstance`, 런처를 켤 때 `bisect_list`로 이어 하기).
  - 시험: 400개 중 하나 9판 안, 라이브러리·그것을 쓰는 모드가 범인, 같이 끄기 규칙, 나눌 수 없음, 파일 이름 바꾸기·되돌리기.
- **받은 모드 악성코드 검사(T)**: `mods/malware.rs`. 알려진 패턴만 찾는다(화면도 그렇게 말함). jar(안의 jar 2단계까지, class 8MB·jar 32MB·항목 6만 개까지)의 class마다: ① 바이트 찾기 — IP `85.217.144.130`·`http://files.skyrage.d`를 byte 배열로 한 자씩 채우는 바이트코드(`byte_array_pattern`), 글자 그대로의 IP·`skyrage.de`·`dev/neko/nekoclient` ② class 파일을 직접 읽어(상수 풀·Code 속성, `walk_code`로 명령 길이 계산) 메서드마다 invoke 순서가 nekodetector SIG1(1단계: String([B)… URL(4인자) → newInstance → forName(3인자) → getMethod → invoke)·SIG2(Runtime·Base64 풀기 → exec)와 맞는지(사이에 다른 호출 허용) ③ 알려진 감염·단계 jar sha1(`KNOWN_SHA1`). 출처: fractureiser 조사 문서(tech.md·users.md), nekodetector·overwolf jar-infection-scanner(MIT). 약한 "-jar" 패턴은 안 씀.
  - 깨끗한 jar의 sha1은 `<데이터>/malware-scan.json`(`SIG_VERSION`이 바뀌면 버림, 3만 개 넘으면 비움)에 기억. 흔적 있는 것은 기억하지 않는다.
  - 검사하는 곳: 파일·끌어다 놓기로 넣기 전(`instance_mods::add_and_view`, 흔적 있으면 복사 안 함), Modrinth·CurseForge 받은 뒤(`modrinth_find::install_mod`, 휴지통), GitHub 받은 뒤(`github_mods::put_into`, 휴지통·오류), 모드팩 설치·업데이트 뒤 뒤에서(`packs::start` → `check_instance_later`, 휴지통). 찾으면 `notify` → 로그 + `malware:found {id, instance, files:[{file,reason,trashed}], signs}`.
  - PC 흔적 `system_signs()`(읽기만): `%LOCALAPPDATA%`·`%APPDATA%\Microsoft Edge`(띄어쓰기), 시작 프로그램 폴더의 .ref·client.jar·lib.dll·libWebGL64.jar·run.bat, LocalLow `…\DOMStore\microsoft-vm-core`.
  - 명령 `malware_scan(id)`(게임 켜짐·받는 중이면 거부, 흔적 있는 jar는 휴지통). 화면: 모드 칸 [+] › 악성코드 검사(`ModsAddMenu`) → `lib/malware.ts`(타입 ↔ Rust) → `dialogs/MalwareDialog`(검사 중·결과·찾음, 백신 검사·비밀번호 바꾸기 안내).
  - 아직: 게임 켜기 전 검사(폴더에 직접 넣은 jar)는 안 함.
  - 시험: 가짜 class로 SIG1(섞인 호출·하나 빠지면 아님)·SIG2·IP 바이트 모양·정상 class·잘린 파일, jar 안 jar. 실제 모드 읽기만 `cargo test live_malware_scan -- --ignored --nocapture`(이 PC: jar 4107개, 흔적 0개).
- **모드 버전 고정(U)**: `mods/pins.rs`. 기록 `<인스턴스>/.mylauncher-pins.json {pins:[{key,name}]}`, 열쇠는 modId(`id:…`) 없으면 파일 이름 앞부분(`stem:…`, `patchnotes::stem`) → 껐다 켜거나 파일 이름이 바뀌어도 유지. 명령 `inst_mod_pin(id, fileName, pinned)`(모드 파일은 안 바꿔서 게임 중에도 됨, 모드 목록을 돌려줌). 모드 목록 `instance_mods::view`가 `pinned`를 붙이고(`mark_list`), 정보를 다 읽은 목록일 때 없어진 모드의 고정을 지운다(그래서 지우면 고정도 풀림).
  - 막는 것: `inst_mods_check_updates`는 고정한 것에 `pinned:true`(화면은 흐린 "새 버전 · 고정됨", [모두 업데이트]·개수에서 뺌), `inst_mod_update`는 거부. 모드팩 업데이트 `packs::run`: `pack_guard`(고정한 모드의 stem·mods/ 경로)에 걸리는 새 파일·막힌 파일은 받지 않고, 옛 파일은 지우지 않고 `.mylauncher-pack.json`에 계속 적는다. `packs_update_preview`도 비교에서 빼고 `pinned`(이름)를 돌려줘 묻는 글에 "그대로 둬요".
  - 막지 않는 것: 끄기·지우기·되돌리기. 모드팩 overrides(압축 안 설정 파일)는 건드리지 않음.
  - 화면: 모드 표 이름 옆 자물쇠(`cv-pin`), 펼친 줄 [버전 고정]/[버전 고정 풀기].
  - 시험: 열쇠(껐다 켜기·이름 바뀜), stem·경로 짝짓기(mods 밖 제외), 목록 표시·없어진 고정 정리.
- **모드팩 섞기(V)**: `mods/merge.rs`. A(기준) + B → 새 인스턴스, 원본은 읽기만(게임 중에도 됨). 같은 마인크래프트 버전·로더, 서버 인스턴스 아님(`read_pair`). 로더 버전·실행 설정·아이콘은 A, 권장 메모리는 큰 쪽, 모드팩 정보(source)는 넣지 않음(모드팩 업데이트가 덮어쓰지 않게).
  - 모드 줄 `rows`: `diff::key_of`(modId, 없으면 파일 이름)로 짝 → same(하나)·differ(기본은 `compare_versions`로 새 쪽, 모르면 A)·onlyA·onlyB. 화면 고르기 `Pick{key, pick: a|b|none}` → `chosen`: A 쪽 먼저, 파일 이름(.disabled 뗀 것)이 겹치면 A만 남기고 `clash`로 알림. 꺼 둔 모드는 꺼진 채로.
  - `inst_merge_preview(a, b, picks?)`: 줄·고른 수·clash·`problems`(두 인스턴스 `conflicts::jar_infos`로 고른 jar만 모아 `find_problems`: 빠진 필수 모드·같은 모드 두 개 등). 화면은 고르기를 바꿀 때마다 0.25초 뒤 다시 부른다.
  - `inst_merge_create(a, b, picks, name)`: `instance::create` → `copy_missing`(A 먼저, B는 없는 파일만. 맨 위 instance.json·mods·logs·crash-reports·saves·screenshots·백업·snapshots·.fabric·`.mylauncher*`는 안 가져옴, 링크 건너뜀, 16GB 상한) → 고른 jar 복사 → 실패하면 새 폴더 휴지통. 뒤에 악성코드 검사(`malware::check_instance`·`notify`).
  - 화면 `pages/instances/MergeDialog`(모드 칸 [+] › 다른 인스턴스와 섞기): 같은 버전·로더 인스턴스만 고르기, 버전 다름은 드롭다운(A·B·넣지 않기), 한쪽에만은 체크, 같음은 접어 둠, 생길 문제·로더 버전 다름 안내, 새 이름(기본 "A + B"). 타입 `MergeRow`·`MergePreview`·`MergeCreated`(types.ts ↔ Rust).
  - 시험: 줄 나누기·새 버전 고르기·사람 고르기·이름 겹침·설정 복사(A 먼저, 월드·mods·런처 기록 안 가져옴). 실제 읽기만 `cargo test live_merge_preview -- --ignored --nocapture`(이 PC: Ambient Odyssey + ATM10 → 859개, 3.4초).
- **GitHub 모드 시험(N, 1차)**: `mods/github_mods.rs`. `gh_releases(repo)`(주소는 github.com/<주인>/<저장소>만, api.github.com 인증 없이, 10분 기억, 초안 빼고 jar 첨부만), `gh_install(id, repo, release, asset, target: this|test)`(test는 원본 복제 `[시험] 이름 + 저장소 태그`, `upgrade::copy_rest` + mods 복사), `gh_check(id)`(새 릴리스). 받기: 그 저장소 /releases/download/ 주소만, 리다이렉트는 한 번씩 github.com·*.githubusercontent.com만 확인, 256MB까지. 모드 정보 파일이 없는 jar는 거부. 기록 `<인스턴스>/.mylauncher-github.json`(sha1), 같은 릴리스·파일인데 지문이 다르면 `changed`. 넣기 전 타임머신 자동 기록. 화면 `pages/instances/GithubModDialog`(모드 칸 [+] › GitHub 릴리스에서 넣기, 처음 저장소는 localStorage `mylauncher:gh-trust:<주인/저장소>`로 한 번 묻기). 릴리스 이름·태그·파일 이름에 적힌 마인크래프트 버전·로더가 인스턴스와 다르면 경고 한 줄(`lib/jarFit.ts`, 짐작이라 막지는 않음, 시험 `tests/jarfit.test.mts`). 새 인스턴스 창의 GitHub 칸·카드의 새 릴리스 점은 아직. 시험: 주소 모양·받는 주소·릴리스 JSON·모드 아닌 jar·지문 바뀜, 실제 `cargo test live_github_releases -- --ignored --nocapture`(ModMenu 받기).

- **로딩 시간 기록·성능 모드 권하기(P)**: `game/startup_time.rs`. 게임이 꺼지면(`on_exit` 뒤 스레드) `logs/latest.log`에서 시간을 재어 `<데이터>/startup-times.json`(인스턴스마다 최근 10개: 시간·exact·켠 모드 수·maxRam·jvmArgs)에 둔다. 재는 줄(실제 로그로 확인): ModernFix `Game took X seconds to start`(exact), 없으면 첫 줄 ~ 월드 들어가기 전(`Starting integrated minecraft server`·`Connecting to 주소, 포트`) **마지막** `Sound engine started`(대략, ModernFix 값보다 5~10% 짧음, 리소스를 두 번 읽는 모드팩 때문에 마지막 것). `inst_startup_time(id)` → last·prev·change(메모리·JVM 인자·모드 수가 바뀌었고 5초·10% 넘게 다르면, 메모리면 undoRam)·perf(1.16 이상 Forge·NeoForge·Fabric·Quilt, 켠 모드 100개 이상, modId modernfix·ferritecore 없음). 화면 `pages/instances/StartupCard`(로그 칸 › 성능 `PerfPanel`, 개요에는 `PerfSummary` 한 줄, [메모리 되돌리기] → `instance_set_max_ram`, [성능 모드 찾기] → 모드 받기 칸 검색, 닫으면 localStorage `mylauncher:perf-hint-off:<id>`). 첫 실행 튜닝은 원래 있던 `DEFAULT_JVM_ARGS`·`first_ram_plan`·`settings_memory_advice`를 그대로 쓴다. 시험: 가짜 로그(ModernFix·Forge/바닐라 시각·두 번 읽기·자정 넘김)·비교 규칙, 실제 `cargo test live_startup_times -- --ignored --nocapture`(읽기만, 성능 모드 규칙은 임시 데이터 폴더).
- **친구가 켜는 서버(Q)**: 주인 쪽 `game/server/sleep.rs`, 친구 쪽 `game/wake.rs`. 런처로 연 서버 설정 › 친구가 들어오려면 › "친구가 켤 수 있게"(`ServerInfo.remoteStart`, 켜면 `remoteKey` = base64url 32바이트를 만든다, [링크 바꾸기] `server_remote_new_key`). 켜 둔 서버가 꺼져 있으면(런처 켤 때 `sleep::start`, 서버가 꺼진 뒤 `supervise`, 설정을 바꾼 뒤 `refresh`) 런처가 그 포트를 대신 지킨다("잠자는 중", 공유기·playit도 열어 둠, `server:sleep` → `serverStore`의 `sleeping`·`sleepError`). 상태 물음에는 `mylauncherSleep.nonce`(한 번용 16바이트)를 담아 답하고, 같은 연결에서 패킷 0x7A로 hex(HMAC-SHA256(열쇠, "mylauncher-wake|"+nonce))가 오면 맞을 때만 포트를 놓고 `run::start`(채널 `WAKE_TX`를 거친다: start→arm→serve→start 비동기 고리를 끊으려고). 그냥 마인크래프트 접속은 "잠자는 중" 안내로 끊는다. 막기: 패킷 1KB·연결 5초·동시 32·IP당 10분에 5번 틀리면 무시. 켜진 뒤 플레이어 0명으로 10분이면 끈다(`idle_due`). `run::start`는 먼저 `disarm`. `home::server::parse_status`는 잠자는 서버를 `online:false, reason:"sleeping"`으로 본다(자동 접속이 들어가지 않게). 링크 `server_wake_link(id, address)` → `mylauncher://wake?server=…&key=…`(주소는 화면이 보이는 playit > 공유기 > 내 IP) → 친구: `packs/invite.rs parse_wake` → `ShareCodeDialog` → `lib/serverWake.offerWakeInvite` 토스트 [저장] → `wake_set` → `<데이터>/server-keys.json`(주소 → 열쇠, 50개). 개요 `pages/instances/WakeCard`: `wake_info(id)`(자동 접속 주소, state online|sleeping|offline) → [서버 켜기] `wake_request`(같은 주소 1분에 한 번, `probe_wake`) → 10초마다 상태 확인 15분까지 → Windows 알림 + `server:woke`(게임이 꺼져 있고 autoJoin이면 `playInstance`). 주인 PC와 런처(트레이)가 켜져 있어야 한다. 시험: HMAC(RFC 4231)·열쇠 모양·실패 막기·10분 규칙·잠자는 상태 해석·진짜 연결(틀린 열쇠 거부/맞는 열쇠 켜기/그냥 접속 안내)·링크 왕복·1분 제한·꺼짐→켜짐.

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
- 받는 주소는 https의 정해진 서버만, 파일 경로는 인스턴스 폴더 밖으로 못 나간다, 지문(sha1) 확인. 예외 하나: 서명된 원격 설정이 가리키는 집 서버(https + 인증서 지문 고정, 서버 모드 목록만, 위 `mods/home.rs`).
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
