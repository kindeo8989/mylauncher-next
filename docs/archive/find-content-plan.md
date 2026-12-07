# 찾기 화면에서 모드팩 말고 다른 것도 찾기 — 만들기 계획

> 2026-12-06. 이 문서를 보고 다른 모델이 만든다. 먼저 `CLAUDE.md`를 읽는다.
> 참고 화면: GDLauncher·CurseForge 앱의 찾기 줄 왼쪽 **종류 고르기**(Modpacks ▾ → Mods · Shaders · Resource Packs · Data Packs · Worlds).

## 목표

지금 `모드팩 찾기` 화면(`src/pages/FindPage.tsx`)은 모드팩만 찾는다. 모드·리소스 팩·셰이더 팩은 **인스턴스 화면 안의 받기**(`pages/instances/ContentMarket.tsx`)에서만 찾을 수 있다.
다른 런처처럼 **찾기 화면 하나에서 종류를 바꿔** 찾고, 받을 때 **넣을 인스턴스를 고르게** 한다.

| 종류 | Modrinth `project_type` | CurseForge `classId` | 넣는 곳 |
|---|---|---|---|
| 모드팩 | `modpack` | 4471 | 새 인스턴스 (지금 그대로) |
| 모드 | `mod` | 6 | 고른 인스턴스 `mods/` |
| 리소스 팩 | `resourcepack` | 12 | 고른 인스턴스 `resourcepacks/` |
| 셰이더 팩 | `shader` | 6552 | 고른 인스턴스 `shaderpacks/` |
| 데이터 팩 | `datapack` | 6945 | 고른 인스턴스의 고른 월드 `saves/<월드>/datapacks/` |
| 월드 | 없음 (Modrinth에는 없다) | 17 | 고른 인스턴스 `saves/<새 폴더>/` (zip을 푼다) |

FTB는 모드팩에만 있다. 종류가 모드팩이 아니면 받을 곳에서 FTB를 숨긴다. 월드는 CurseForge만 되므로 받을 곳을 CurseForge로 고정하고, 열쇠가 없으면 "CurseForge를 쓸 수 없어요" 안내만 보인다.
※ classId·project_type 값은 만들 때 `live_` 시험으로 한 번 확인한다 (`cargo test live_ -- --ignored`).

**바꾸지 않는 것**: 인스턴스 화면의 받기(`ContentMarket`)는 그대로 둔다. `playFlow.openFind({ kind: 'mods', id })`처럼 인스턴스를 정해 여는 길은 지금처럼 `ContentMarket`으로 간다. 찾기 화면의 새 기능은 "인스턴스를 아직 안 정한" 사람을 위한 것이다.

---

## 단계 1 — 종류 고르기 + 모드·리소스 팩·셰이더 팩 (먼저 이것만 만들고 확인받는다)

### 1-1. 화면: 종류 드롭다운

- `FindBar`(`pages/find/list.tsx`)의 찾기 칸 **왼쪽**에 종류 드롭다운을 둔다 (그림의 `Modpacks ▾`). 이미 있는 `components/Dropdown`을 쓴다. 아이콘은 `components/Ico.tsx`에서 고른다(없으면 글자만).
  - 항목: 모드팩 · 모드 · 셰이더 팩 · 리소스 팩 · (단계 2) 데이터 팩 · (단계 3) 월드. 아직 안 만든 종류는 넣지 않는다.
  - `FindBar`에 `kindPicker?: ReactNode` 같은 자리 하나만 더한다. `ContentMarket`은 이 자리를 쓰지 않는다(그쪽은 왼쪽의 `fs-kinds` 버튼이 이미 있다).
- `FindPage`에 `kind` 상태(`'modpacks' | 'mods' | 'resourcepacks' | 'shaderpacks' | …`). localStorage `findKind`에 기억(`list.tsx`의 `keep`·`saved`).
- 종류를 바꾸면: 검색어는 두고, 분류(`cats`)·정렬 손댐(`sortTouched`)은 처음으로. 받을 곳이 FTB였는데 모드팩이 아니면 `all`로.
- 위쪽 메뉴 이름 "모드팩 찾기"는 **"찾기"**로 바꾼다(`layout/TopBar.tsx`, `app/pages.ts`의 이름, `QuickFind`의 글자). 화면 id `find`는 그대로.
- 찾기 칸 글자: `모드팩 이름으로 찾기` / `모드 이름으로 찾기` …. 결과 없을 때 `맞는 모드가 없어요`(조사는 `lib/josa.ts`, 이름은 `instances/content.ts`의 `WORD`를 넓혀 쓴다).
- [파일 불러오기] 버튼은 모드팩일 때만 보인다.

### 1-2. 필터

- 받을 곳: 모두 · Modrinth · CurseForge (+ 모드팩만 FTB).
- 마인크래프트 버전: 모든 종류에 보인다.
- 모드 로더: **모드팩·모드에만** 보인다. (셰이더·리소스·데이터 팩·월드는 숨기고 값도 보내지 않는다.)
- 분류: 종류마다 다르다. 모드팩은 지금처럼 `packs_categories`, 나머지는 이미 있는 `inst_find_categories(provider, kind)`(인스턴스가 필요 없는 명령)를 쓴다. 분류 목록은 `종류+받을 곳`마다 따로 기억한다(종류를 오갈 때 다시 받지 않게).
- 분류 한국어는 `pages/find/labels.ts`의 `CATEGORY_LABEL`에 없는 것만 더한다.

### 1-3. Rust: 인스턴스 없이 찾기

지금 `inst_find_search`는 인스턴스 id를 받아 그 인스턴스의 버전·로더로 거른다. 찾기 화면은 인스턴스가 없으니 **필터 값으로 거르는** 명령을 새로 둔다.

- 새 명령 `find_search(provider, kind, query, offset, sort, mc, loader, categories)` → `{ ok, hits, total }` (모양은 `packs_search`·`inst_find_search`와 같게: `id·title·description·icon·downloads·author·follows·tags·updated`).
  - 파일: `src-tauri/src/mods/modrinth_find.rs`와 `curseforge_find.rs`의 `search` 본문에서 **facet/params 만드는 부분을 함수로 떼어** 둘이 같이 쓴다:
    `fn search_params(kind, mc: Option<&str>, loaders: Option<Vec<&str>>, …)`. `inst_find_search`는 인스턴스에서 mc·loader를 꺼내 이 함수를 부르고, `find_search`는 화면 필터 값을 넣는다. 결과를 JSON으로 바꾸는 부분도 같이 쓴다.
  - 모드는 지금처럼 `client_side:required|optional`을 붙인다.
  - 값 검사: `mc`·`loader`·`sort`·`categories`는 `packs/mod.rs`의 `clean_filters`(모드팩 찾기와 같은 규칙)로 검사한다. kind는 `Kind::parse`.
  - `kind == "modpacks"`는 이 명령이 받지 않는다(화면이 `packs_search`를 그대로 부른다).
- 새 명령 `find_versions(provider, kind, projectId, mc, loader)` → `{ ok, versions }` (`inst_find_versions`와 같은 모양 `ModVersion`). mc·loader가 비어 있으면 거르지 않고 최근 50개.
- 둘 다 `main.rs`의 `invoke_handler`에 등록.
- 시험: 떼어 낸 `search_params`에 대한 단위 시험(인스턴스 쪽과 찾기 쪽이 같은 facet을 만드는지, 로더를 안 보내는 종류), `live_find_content`(ignored) 하나.

### 1-4. 상세

- `PackDetail`은 이미 `packs_detail`·`packs_changelog`로 아무 프로젝트나 읽는다(Modrinth `/project/{id}`, CurseForge `/mods/{id}`). 모드 id로도 되는지 **먼저 확인**하고, 안 되면 그 함수만 고친다.
- `PackDetail`에 `kind` prop을 더한다. `content`(인스턴스가 정해진 경우)가 없고 `kind !== 'modpacks'`이면:
  - '들어 있는 것' 칸을 숨긴다.
  - 버전 칸은 `find_versions`(찾기 화면의 mc·loader 필터를 넘긴다)로 보인다. 필터가 있으면 "1.20.1 · Forge에 맞는 버전만 보여요 [모두 보기]".
  - [받기] 버튼 → 아래 **넣을 곳 고르기 창**을 연다(고른 버전 id를 같이 넘긴다).

### 1-5. 넣을 곳 고르기 창 (새 파일 `src/pages/find/TargetDialog.tsx`)

받기를 누르면 뜬다. 다른 창(`dialogs/`)과 같은 모양·초점 규칙(Esc 닫기, 닫으면 누른 버튼으로 초점 돌아감).

- 목록: `lib/instancesStore.ts`의 `useInstances()`. 줄마다 그림·이름·`1.20.1 · Forge`.
- 줄마다 **넣을 수 있는지** 바로 보인다. 안 되는 줄은 흐리게 + 이유 한 줄, 누를 수 없다:
  - 모드: 서버 인스턴스(`managed`) → "서버가 모드를 정해요", 바닐라 → "모드 로더가 없어요" (`instances/content.ts`의 `marketOk`를 그대로 쓴다).
  - 맞는 버전이 없음 → "이 버전에 맞는 파일이 없어요". 이것은 창을 열 때 인스턴스마다 `inst_find_versions`를 부르면 느리니, **창을 열 때 `find_versions`(필터 없이) 한 번**으로 버전 목록을 받아 화면에서 `mc`·`loaders`로 맞춰 본다 (Quilt는 Fabric도 맞음 — Rust `loaders_of`와 같은 규칙을 `content.ts`에 함수로 둔다).
  - 특정 버전을 골라 열었으면 그 버전에 맞는 인스턴스만 누를 수 있다.
  - 이미 들어 있으면 "이미 있어요" 표시(누를 수는 있다).
- 맞는 인스턴스를 위로, 그 안에서는 마지막으로 고른 것(localStorage `findTarget`) → 최근 플레이 순.
- 게임이 켜져 있거나 받는 중이면 맨 위에 안내 + 받기 막음(Rust도 거부한다).
- 인스턴스가 하나도 없을 수 있다 → "인스턴스가 없어요 [새 인스턴스 만들기]"(`playFlow.openNewInstance()`).
- 고르면: 버전 id가 없으면 `inst_find_versions(provider, id, kind, projectId)`로 그 인스턴스에 맞는 가장 새 정식 버전 → `inst_find_install(...)`. 이미 있는 명령이라 의존 모드·지문·허용 서버·막힌 파일 처리가 그대로 된다.
  - 결과 토스트는 `ContentMarket.run`과 같은 글자. 공통 함수로 빼서(`pages/instances/contentInstall.ts` 같은 곳) 둘이 같이 쓴다.
  - 끝나면 `mylauncher:inst-files` 이벤트(인스턴스 화면 목록 새로 고침).
  - 토스트에 [보기] → `playFlow.openInstanceManage(id, kind)`. (`showToast`가 버튼을 못 받으면 글자만.)
- 줄의 [받기](목록에서 바로)도 같은 창을 연다. 모드팩의 [설치]는 지금 그대로.

### 1-6. 화면 이동

- `playFlow.openFind({ kind: 'mods' })`처럼 **id 없이** 부르고 고른 인스턴스도 없으면 찾기 화면을 그 종류로 연다(`mylauncher:find`의 detail.kind를 `FindPage`가 받아 `setKind`). id가 있으면 지금처럼 `ContentMarket`.
- 빠른 찾기(`QuickFind`)에 "모드 찾기(모든 인스턴스)" 같은 항목은 넣지 않아도 된다 — 넣으면 `openFind({ kind })`만.

### 1-7. 단계 1 확인할 것

- `npm run typecheck`, `npm test` 통과.
- 개발판(`MYLAUNCHER_USER_DATA=임시폴더`)에서: 종류 바꾸기 → 모드 찾기(모두/Modrinth/CurseForge) → 상세 → 받기 → 인스턴스 고르기 → 그 인스턴스 모드 칸에 들어왔는지. 서버·바닐라 인스턴스가 흐리게 나오는지. 셰이더·리소스 팩도 한 번씩.
- 모드팩 찾기가 예전과 똑같이 되는지(설치·버전 고르기·FTB·파일 불러오기).

---

## 단계 2 — 데이터 팩

- Rust `Kind`(`modrinth_find.rs`)에 `Data` 추가: `parse("datapacks")`, project_type `datapack`, CurseForge classId 6945, 파일은 `.zip`만, 최대 크기는 리소스 팩과 같게.
  - Modrinth 데이터 팩 버전의 loaders에는 `datapack`이 들어 있다. 버전을 거를 때 로더 조건을 넣지 않는다(리소스 팩처럼 마인크래프트 버전만).
  - 모드로도 나오는 데이터 팩(로더가 `forge`·`fabric` 등인 파일)은 받지 않고 `datapack` 파일만 고른다.
- **넣는 곳이 월드**라서 `inst_find_install`에 `world: Option<String>`을 더한다. 데이터 팩이면 필수.
  - 월드 이름은 화면을 믿지 않는다: `game/instance_files.rs`의 `list_worlds(saves)` 목록에 있는 이름만 허용하고, 폴더는 `saves/<이름>/datapacks`(없으면 만든다). 경로가 인스턴스 폴더 밖으로 나가지 않는지 기존 검사를 쓴다.
- 넣을 곳 고르기 창: 인스턴스를 고르면 그 아래에 월드 목록(`inst_worlds_list`)을 펼쳐 월드까지 고르게 한다. 월드가 없으면 "월드를 먼저 만들어야 해요(게임에서 한 번 만들고 오세요)".
- 인스턴스 화면 쪽(`ContentMarket`의 KINDS)에는 데이터 팩을 **넣지 않는다**(월드 칸에서 월드마다 넣는 기능은 나중 일).
- 시험: `Kind::Data`의 파일 고르기, 없는 월드 이름 거부.

---

## 단계 3 — 월드 (CurseForge만)

- Rust: 새 함수 `curseforge_find::install_world(id, project_id, file_id)` (또는 `Kind::World`). 받는 곳·지문·막힌 파일 처리는 `install`과 같은 길을 쓴다.
- 받은 zip을 **임시 폴더에 풀고** 검사한 뒤 `saves/`로 옮긴다:
  - zip 안 경로 검사(`..`·절대 경로·링크 거부), 풀었을 때 전체 크기 제한(예: 4GB)·파일 수 제한.
  - `level.dat`이 있는 폴더를 월드로 본다. zip 맨 위에 바로 있으면 그 zip 이름으로, 한 단계 안에 있으면 그 폴더 이름으로. `level.dat`이 없으면 실패("월드 파일이 아니에요").
  - 같은 이름의 월드가 이미 있으면 덮어쓰지 않고 `이름 (2)`로.
  - 실패·취소하면 임시 폴더를 지운다.
  - 기존 모드팩 zip 푸는 코드(`packs/` 쪽)에 안전하게 푸는 함수가 있으면 그것을 쓴다.
- 게임 실행 중이면 거부(`editable`).
- 화면: 종류 "월드"를 고르면 받을 곳은 CurseForge 하나(라디오 숨김), 모드 로더 필터 숨김. 넣을 곳 고르기 창은 인스턴스만 고른다.
- **버전 규칙** (2026-12-06 사용자와 정함). 월드의 마인크래프트 버전 = 고른 파일의 버전(파일에 버전이 여럿이면 가장 새 것). 비교는 `src/lib/version.ts`·`core/version.rs`의 규칙을 쓴다.
  - 인스턴스와 **같은 버전**: 그냥 넣는다. 목록 맨 위.
  - 인스턴스가 **더 새 버전**: 넣을 수 있다. 누르면 먼저 "이 월드는 {월드 버전}용이에요. 열면 {인스턴스 버전}으로 바뀌고, 그 뒤에는 옛 버전에서 열 수 없어요. 맵의 장치가 다르게 움직일 수 있어요." 확인을 받는다.
  - 인스턴스가 **더 옛 버전**: 막는다. 줄을 흐리게 하고 "이 월드보다 옛 버전이에요"(마인크래프트가 새 버전 월드를 제대로 열지 못해 블록이 사라지거나 망가질 수 있다).
  - 버전을 알 수 없는 파일: 경고와 함께 넣을 수 있게 한다("버전을 알 수 없어요").
  - Rust도 같은 규칙으로 더 옛 버전 인스턴스에는 거부한다(화면을 믿지 않는다).
- **모드로 만든 월드**: CurseForge 파일 정보에 모드 로더가 있거나(gameVersions에 forge·fabric 등) 풀어 본 월드에 모드 흔적이 있으면, 버전과 상관없이 "모드로 만든 월드예요. 같은 모드가 없으면 모드 블록이 사라져요" 경고를 보인다. 막지는 않는다.
- 끝나면 토스트 + [보기] → `openInstanceManage(id, 'worlds')`.
- 시험: 나쁜 zip(경로 탈출, level.dat 없음, 이름 겹침) 단위 시험.

---

## 같이 고칠 곳 (잊기 쉬운 것)

- `CLAUDE.md`의 "모드팩 찾기" 설명과 구조 목록(새 명령·새 파일·종류 드롭다운).
- `pages/instances/types.ts`: Rust가 보내는 새 모양(`find_versions` 결과 등)을 적는다. `any` 금지.
- 이름이 "모드팩 찾기"로 적힌 곳: `TopBar`, `pages.ts`, `QuickFind`, `EmptyHome`(버튼 글자는 "모드팩 찾기" 그대로 두고 `openFind({ kind: 'modpacks' })`), `CreateDialog`.
- 디자인 규칙(CLAUDE.md): 글자 크기 12·13·14·16·20·24·32·34, 굵기 600 이하, 간격 4px 눈금, 색은 `theme.css` 변수만, 주황은 플레이·고른 것에만. 새 모양은 `styles/css/` 기존 파일(찾기 화면은 `shell.css`/`find` 쪽)에.
- 사진 서버(CSP img-src·`IMAGE_HOSTS`)는 Modrinth·CurseForge 그대로라 바꿀 것 없음 — 새 사진 주소가 안 뜨면 그때 확인.
- 허락 전에는 커밋·버전 변경 안 함.

## 순서와 보고

1. 단계 1을 만들고 위 "확인할 것"을 직접 실행해 본 뒤, **확인한 것 / 못 한 것**을 나눠 보고하고 다음 단계 허락을 받는다.
2. 단계 2, 3도 같은 방식으로 하나씩.
