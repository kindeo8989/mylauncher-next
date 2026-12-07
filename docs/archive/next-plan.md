# 다음에 만들 것 (2026-12-02 정리)

이 문서는 **만드는 모델이 그대로 따라 할 수 있게** 쓴 작업 지시서다.
먼저 `CLAUDE.md`를 읽고, 그 규칙(허락 전 커밋 금지, 실제 데이터 대신 `MYLAUNCHER_USER_DATA`, 경로·주소 검사, 색·글자 크기 규칙 등)을 따른다.
한 항목씩 만들고, 항목마다 **시험 → 실제 실행 확인 → 확인한 것/못 한 것 보고** 순서로 끝낸다.

---

## 0. 이미 있는 것 (만들지 않는다)

| 목록의 항목 | 지금 있는 곳 |
|---|---|
| 인스턴스 구조(폴더 하나 + instance.json, 버전·로더·Java·메모리 따로) | `game/instance.rs` (`Instance`, `Overrides`) |
| RPG 서버 인스턴스 + manifest로 바뀐 모드만 동기화 | `mods/sync.rs`, `mods/manifest.rs` |
| 플레이 → 업데이트 → 실행 → 서버 주소 자동 입력 | `game/mod.rs`의 `quick_play_multiplayer`, 설정 `autoConnect` |
| Java 자동 설치 | `game/java.rs` |
| 런처 켤 때 업데이트 확인 | `update/` |
| 튕김 원인 쉬운 말 안내 | `game/report.rs`의 `diagnose` + `dialogs/CrashDialog.tsx` |
| Modrinth·CurseForge 모드팩 찾기·설치, FTB | `packs/` + `pages/FindPage.tsx` |
| 모드 받을 때 필수 의존 모드 자동 설치, 맞지 않는 버전 거부 | `mods/modrinth_find.rs`, `mods/curseforge_find.rs` |
| 모드팩 업데이트 전 월드 백업 | `game/backup.rs` (설정 `backupWorlds`, 처음엔 꺼져 있고 안내 창이 켜기를 권함) |
| 프리즘·MultiMC가 **내보낸 zip** 불러오기 | `packs/mod.rs`의 `parse_mmc` |

## 1. 없는 것 (이 문서에서 만들 것)

| 순서 | 항목 | 크기 |
|---|---|---|
| A | **다른 런처에 이미 설치된 모드팩 가져오기** (CurseForge 앱 · Modrinth 앱 · 프리즘) — 처음 설정 화면·업데이트 후 설정 화면·전체 설정·새 인스턴스 창 | 큼 |
| B | 서버가 **켜져 있을 때만** 자동 접속 | 작음 |
| C | 서버 모드 폴더를 **서버 기준으로 되돌리기** (한 번 누르기) | 중간 |
| D | 모드팩을 **처음 시작할 때 한 번** 메모리 정하는 창 (모든 모드팩) | 작음 |
| E | 직접 넣은 모드 jar의 **버전·로더 불일치 경고** | 작음 |
| F | **모드팩 공유 코드** | 중간 |
| G | (4단계, 나중에) 런처에서 서버 열기 | 매우 큼 — 설계만 |

---

## A. 다른 런처에 설치된 모드팩 가져오기

### A-1. 하는 일
다른 런처(CurseForge 앱, Modrinth 앱, 프리즘 런처)의 인스턴스 폴더를 찾아 목록으로 보이고, 고른 것을 **복사해서** MyLauncher 인스턴스로 만든다.
**원본은 읽기만 한다** (쓰기·옮기기·지우기 금지).

### A-2. 찾는 곳 (Rust가 직접 찾는다, 못 찾으면 사용자가 폴더를 고른다)
| 런처 | 기본 위치 | 인스턴스 정보 파일 |
|---|---|---|
| CurseForge 앱 | `%USERPROFILE%\curseforge\minecraft\Instances\<이름>` | `minecraftinstance.json` |
| Modrinth 앱 | `%APPDATA%\ModrinthApp\profiles\<이름>` | `%APPDATA%\ModrinthApp\app.db`(SQLite, `profiles` 표). 옛 버전은 폴더마다 `profile.json` |
| 프리즘 런처 | `%APPDATA%\PrismLauncher\instances\<이름>` (게임 파일은 `.minecraft` 또는 `minecraft` 하위) | `instance.cfg` + `mmc-pack.json` → 이미 있는 `parse_mmc` 재사용 |

- **만들기 전에 실제 파일 모양을 확인한다.** 위 경로·필드 이름은 조사 기준이며, 이 PC에 해당 런처가 있으면 읽기만 해서 확인하고, 없으면 각 런처의 공개 소스(GitHub)로 확인한다. 다르면 이 문서를 고친다.
- CurseForge 앱의 다른 폴더 설정, Modrinth 앱의 다른 폴더 설정을 찾을 수 있으면 같이 본다. 못 찾으면 **[폴더 직접 고르기]**로 대신한다.
- CurseForge `minecraftinstance.json`에서 읽을 것: `name`, `gameVersion`, `baseModLoader.name`(예: `forge-47.2.0`, `neoforge-20.4.1`, `fabric-0.15.7-1.20.1`) → 로더·로더 버전으로 나눈다, 모드팩이면 `projectID`·`fileID`(또는 `installedModpack`), 모드 수는 `installedAddons` 길이.
- Modrinth `app.db`: `rusqlite`(features `bundled`)를 Cargo.toml에 더한다. **잠겨 있을 수 있으니 임시 폴더로 복사한 뒤 읽기 전용으로 연다.** 읽을 것: path, name, game_version, mod_loader, mod_loader_version, linked_project_id, linked_version_id. (새 의존성을 더하는 것이므로 만들기 전에 사용자에게 한 번 알린다.)
- 버전·로더 글자는 `instance::safe_version`, 로더는 `LOADERS` 안의 것만. 알 수 없으면 그 후보는 "버전을 알 수 없음"으로 보이고 가져오기를 막는다.

### A-3. Rust (새 파일 `src-tauri/src/packs/import_local.rs`)
명령:
- `import_scan() -> { items: [Candidate], failed: [ { source, reason } ] }`
  - `Candidate`: `key`(경로의 sha1 앞 16자, 화면이 경로를 보내지 않게), `source`(`curseforge`|`modrinth`|`prism`), `name`, `mc`, `loader`, `loaderVersion`, `modCount`, `bytes`(대략, 너무 오래 걸리면 `saves` 제외 크기), `pack`(모드팩 이름이 있으면), `already`(이미 가져온 적 있음), `ok`(가져올 수 있음), `why`(못 하는 이유).
  - 찾은 경로 목록은 Rust 메모리(`Mutex<HashMap<key, PathBuf>>`)에 둔다.
- `import_pick_folder() -> 같은 모양` : 폴더 고르기 창 → 그 폴더가 인스턴스 하나이거나, 인스턴스들이 든 폴더면 모두 후보로.
- `import_run(keys: Vec<String>, withSaves: bool) -> { started: [instanceId] }`
  - 하나씩 차례로. 인스턴스 id·이름은 기존 새 인스턴스 만들기와 같은 규칙(`clean_name`, 겹치면 뒤에 숫자).
  - `instance.json`: mc·loader·loader_version을 적고 `version_id`는 비워 둔다 → 첫 플레이 때 기존 설치 흐름이 본체·로더를 받는다.
  - `Instance`에 새 필드 `origin: Option<String>`(원본 경로)를 더한다(`serde default`). `already` 판단에 쓴다.
  - CurseForge·Modrinth 모드팩이면 `source`(PackSource)를 채운다 → 모드팩 업데이트 확인이 된다.
    - `.mylauncher-pack.json`(모드팩이 넣은 파일 목록)은 그 모드팩 버전의 목록을 받아 만든다(`packs/detail.rs`의 들어 있는 것 읽기 재사용). 실패하면 `source`만 적고, 모드팩 업데이트 때 "예전 파일을 지우지 못할 수 있어요" 안내를 한 번 보인다.
  - 복사: 게임 폴더의 내용을 새 인스턴스 폴더로. **뺄 것**: `logs`, `crash-reports`, `.cache`, `minecraftinstance.json`, `profileImage`, 런처 전용 파일, 그리고 `withSaves=false`면 `saves`.
    - 링크(심볼릭·정션)는 따라가지 않고 건너뛴다(`mods/sync.rs`의 `assert_no_link` 방식).
    - 시작 전에 빈 공간 확인(필요 크기 + 여유 500MB). 모자라면 시작하지 않고 쉬운 말로 알린다.
    - 취소 가능(`CancellationToken`). 취소·실패하면 만들던 인스턴스 폴더를 지운다(휴지통 아님: 새로 만든 복사본이므로).
    - 진행은 기존 모드팩 설치와 같은 이벤트·단계 이름("파일 복사 중")으로 보낸다 → `InstallPane`·`TasksButton`이 그대로 보인다. **단계 이름은 Rust와 `src/lib/playFlow.ts` 두 곳에 더한다.**
  - 게임이 켜져 있거나 다른 설치 중이면 거부.
- 시험(`#[cfg(test)]`): 임시 폴더에 가짜 CurseForge·Modrinth(profile.json)·프리즘 인스턴스를 만들어 읽기, `baseModLoader` 나누기, 뺄 폴더, 링크 건너뛰기, 이름 겹침, 원본이 그대로인지(파일 수·수정 시각).

### A-4. 화면 (같이 쓰는 부품 하나)
`src/components/ImportLocal.tsx` — 목록(체크칸 · 런처 표시 · 이름 · `1.20.1 · Forge` · 모드 N개 · 크기), "월드도 가져오기" 체크칸(기본 켜짐), [폴더 직접 고르기], [가져오기 N개].
`already`는 회색 + "이미 가져옴", `ok=false`는 체크 못 함 + `why`.
Rust 모양은 `src/pages/instances/types.ts`에 적는다(`any` 금지).

넣을 곳:
1. **처음 설정 화면 (처음 쓰는 사람, `full`)** `pages/SetupWizard.tsx`
   - 단계: 외관 → 게임 폴더 → 계정 → **가져오기**. 가져오기 단계는 `import_scan` 결과가 1개 이상일 때만 넣는다(게임 폴더를 정한 뒤 복사해야 하므로 폴더 뒤).
   - 기본은 모두 체크. [가져오기]를 누르면 `import_run`만 시작하고 설정 화면은 끝낸다(복사는 뒤에서, 위쪽 ↓ 버튼에 보임). [건너뛰기]도 있다.
   - 문구 예: "다른 런처에서 쓰던 모드팩을 찾았어요" / "복사해서 가져와요. 원래 런처의 파일은 그대로 둬요."
2. **업데이트한 사람 (`look`, 색 정하는 화면)**: 단계 외관 → **가져오기**(찾은 게 있을 때만). 1과 같은 부품.
3. **이미 2.x를 쓰던 사람**(설정 화면이 다시 안 뜨는 사람): `first-run.json`에 `importAsked`를 더해, 한 번도 묻지 않았고 찾은 게 있으면 홈에서 **한 번만** 작은 창(`dialogs/ImportDialog.tsx`, 같은 부품)을 띄운다. 1·2에서 보였으면 `importAsked=true`. `core/first_run.rs`에 함수 추가.
4. **전체 설정**: `pages/settings/FoldersPanel.tsx`에 카드 "다른 런처에서 가져오기" + [찾아보기] → 같은 작은 창.
5. **새 인스턴스 창** `pages/instances/CreateDialog.tsx`의 "파일 불러오기" 옆에 "다른 런처에서 가져오기".
6. **빈 홈** `pages/EmptyHome.tsx`의 추천 카드에 하나 더(찾은 게 있을 때만).
7. **빠른 찾기**(Ctrl+K)에 "다른 런처에서 가져오기".

### A-5. 끝난 기준
- `npm test`, `npm run typecheck` 통과.
- `MYLAUNCHER_USER_DATA=임시폴더`로 켜서: 가짜 인스턴스 폴더(또는 실제 CurseForge 폴더를 **읽기만**)가 목록에 보이고, 가져온 인스턴스로 플레이하면 로더 설치 후 게임이 켜지는지. 원본 폴더가 바뀌지 않았는지.
- 처음 설정(`full`), 업데이트(`look`), 홈 한 번 창, 설정·새 인스턴스 창 다섯 곳 모두 실제로 열어 확인.

---

## B. 서버가 켜져 있을 때만 자동 접속

- 지금: `game/mod.rs`에서 `autoConnect`가 켜져 있으면 항상 `quick_play_multiplayer`를 넣는다.
- 바꿀 것: 넣기 직전에 서버 상태를 확인(`home/server.rs`의 상태 확인 재사용, **최대 3초**). 꺼져 있거나 확인 실패면 넣지 않고 기록에 "서버가 꺼져 있어 메인 화면으로 시작해요", 화면에 `showToast` 한 번.
- 인스턴스의 자동 접속 주소(서버 인스턴스가 아닌 것)도 같은 규칙. 그 주소의 상태 확인이 가능한지 `home/server.rs` 함수가 주소를 받게 넓힌다.
- 스위치: 인스턴스 설정의 서버 칸(RPG) / 게임 창 칸(다른 인스턴스)에 "서버가 켜져 있을 때만 접속"(기본 켜짐). 전체 설정 키 `autoConnectOnlyOnline`, 인스턴스는 `Overrides`에 같은 이름. `settings.rs` 기본값·`normalize`, `settingsStore.ts` 같이 고친다.
- 시험: 상태 확인을 바꿔 끼울 수 있게(함수 인자) 해서 켜짐/꺼짐/시간 초과 세 경우.

## C. 서버 모드 폴더를 서버 기준으로 되돌리기

- 지금: 동기화는 목록에 없는 모드를 **지우지 않고** 알리기만 한다(`mods/sync.rs` 501행 근처 `unknown`).
- 만들 것: 명령 `mods_restore_server(dry_run: bool)` (기본 인스턴스 전용, 게임 중·받는 중 거부)
  - `dry_run=true`: 바뀔 것 목록(휴지통으로 갈 직접 넣은 모드, 다시 받을 서버 모드, 꺼진 필수 모드 다시 켜기). **골라 쓰는 모드(optional) 선택은 유지.**
  - `dry_run=false`: 직접 넣은 모드는 **휴지통**으로, 그다음 `verify=true`로 동기화.
  - config 폴더는 건드리지 않는다(이번 범위 밖, 문서에 적어 둠).
- 화면: `pages/ModsPage.tsx`의 서버 상태 줄 옆 [서버 기준으로 되돌리기] → 확인 창(바뀔 것 목록) → 실행. 튕김 창(`CrashDialog`)의 원인이 "모드 문제"일 때도 이 버튼.
- 시험: 가짜 manifest·mods 폴더로 dry_run 결과, 선택 모드 유지.

## D. 모드팩을 처음 시작할 때 메모리 정하기 (한 번만)

원하는 동작: **모드팩을 받고 처음 [플레이]를 누르면, 게임을 켜기 전에 메모리를 정하는 창을 꼭 한 번 띄운다.** 그 뒤로는 띄우지 않는다.

- 지금 다른 점:
  - 창(`dialogs/MemoryDialog.tsx`, `settings::memory_advice`)은 지금 메모리가 권장값보다 **적을 때만** 뜬다. 충분하면 안 뜬다.
  - 권장값(`recommended_ram`)은 FTB만 있다 → Modrinth·CurseForge·가져온 모드팩은 아예 안 뜬다.
  - "그대로 시작"은 런처를 끌 때까지만 다시 묻지 않는다(파일에 남지 않음).
- 바꿀 것:
  - `Instance`에 `ram_asked: bool`(serde default false)을 더한다. **모드팩으로 만든 인스턴스**(`source`가 있는 것, A로 가져온 것 포함)이고 `ram_asked=false`면, 처음 플레이 때 지금 메모리와 상관없이 창을 띄운다.
  - 창 내용: 추천값을 미리 채운 메모리 막대(`components/RamSlider`) + 버튼 [추천값으로 시작](기본, 첫 버튼) · [이대로 시작] · 닫기(×: 시작 취소, 다음에 다시 물음).
  - [추천값으로 시작] 또는 막대를 옮긴 뒤 [이대로 시작] → 그 값을 **이 인스턴스만의 메모리**(`Overrides`의 maxRam)로 저장하고 `ram_asked=true`, 그다음 받기·실행을 이어 간다. 받을 게 있어도 창은 받기 **전에** 띄운다(오래 기다린 뒤에 창이 뜨지 않게).
  - 이미 인스턴스 설정에서 메모리를 직접 정한 인스턴스는 묻지 않고 `ram_asked=true`로 둔다.
  - 추천값: 모드팩이 알려 주면(FTB) 그 값, 아니면 **모드 수로 추정**. 추정 기준은 화면의 `ramForMods`(`InstanceSettings.tsx`)를 Rust `settings.rs` 한 곳으로 옮기고 화면은 Rust 값을 쓴다. PC 상한(`ram_ceiling`)을 넘지 않는다. 추정이면 "모드 N개 기준 추정값"이라고 적는다.
  - RPG 서버 인스턴스·직접 만든 인스턴스는 지금처럼(부족할 때만 안내) 둔다.
  - 언제 띄울지는 `lib/playFlow.ts`가 `lib/playDialogs.ts`로 요청하는 기존 방식을 따른다.
- 시험: 추정 함수 경계값, `ram_asked` 없음/있음/직접 정함 세 경우, 창을 닫으면 다음에 다시 묻는지.
- 실제 확인: 임시 데이터 폴더로 Modrinth 모드팩을 받아 첫 플레이 → 창이 뜸 → 값 저장 → 두 번째 플레이 → 안 뜸.

## E. 직접 넣은 모드 jar 불일치 경고

- 지금: `inst_mods_add`·`inst_mods_add_paths`(파일 추가·끌어다 놓기)는 jar의 로더·마인크래프트 버전을 보지 않는다.
- 바꿀 것: 복사 전에 `mods/meta.rs`로 jar를 읽어 로더가 다르거나(예: Fabric jar → Forge 인스턴스) 마인크래프트 버전 범위가 맞지 않으면 결과에 `warnings`를 담는다. **막지는 않고** 화면이 "이 인스턴스와 맞지 않을 수 있어요: 파일 이름 — 이유"를 보이고 [그래도 넣기]/[취소]. 두 단계로: `check` → `add`.
- 버전 범위 비교는 `core/version.rs` 사용(새 규칙을 만들면 `src/lib/version.ts`도 같이).
- 시험: Forge `mods.toml`의 `versionRange`, Fabric `fabric.mod.json`의 `depends.minecraft`.

## F. 모드팩 공유 코드

- 대상(1차): Modrinth·CurseForge·FTB에서 설치한 모드팩 인스턴스만(`source`가 있는 것). 직접 만든 인스턴스는 기존 "내보내기"(.mrpack 등)를 쓰라고 안내.
- 코드 모양: `ML1-` + base32(`provider 한 글자 | project_id | version_id`)를 짧게. 예: `ML1-MR-AANOBBMI-4F2K…`. 런처 밖으로 보내는 곳 없음(서버 불필요).
- 만들기: 인스턴스 ⋯ 메뉴 "공유 코드 복사" → 클립보드 + 토스트.
- 넣기: 새 인스턴스 창에 "공유 코드로 설치" 칸 → Rust `packs_decode_share(code)`가 검사(글자·길이·provider·id 모양) 후 모드팩 이름·버전을 API로 확인해 보여 주고 [설치] → 기존 `packs_install`.
- 시험: 인코딩·디코딩 왕복, 깨진 코드 거부.
- 2차(나중): 직접 만든 인스턴스는 Modrinth 모드만 id 목록으로 담는 긴 코드 — 지금은 만들지 않는다.

## G. (4단계, 나중) 런처에서 서버 열기 — 설계 메모만

- Forge·NeoForge 서버는 설치 프로그램 `--installServer`, Fabric은 서버 jar. 클라이언트 전용 모드는 jar의 `side`/`environment`와 Modrinth `server_side`로 거른다.
- 터널(playit.gg 등)은 외부 프로그램을 받아 실행해야 하므로 보안 검토(서명·지문·받는 곳)가 먼저다. **이번에는 만들지 않는다.**

---

## 만드는 순서 (권장)
A(가져오기, 사용자가 가장 원함) → B → D → E → C → F. G는 하지 않는다.
각 항목은 따로 끝내고 보고한다. 커밋·버전 변경은 사용자 허락 후.
