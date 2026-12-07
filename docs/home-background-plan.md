# 홈 배경 바꾸기 + 움직이는 배경 + Wallpaper Engine 불러오기 — 만들기 계획

> 2026-12-07 작성. 만드는 사람(다른 모델)이 이 문서만 보고 작업할 수 있게 적었다.
> 작업 전에 `CLAUDE.md`를 먼저 읽는다. 커밋·버전 변경은 사용자 허락 전에는 하지 않는다.

## 한 줄 요약
홈의 사진 무대 배경을 **사진(jpg·png·webp·gif) 또는 동영상(mp4·webm)** 으로 바꿀 수 있게 한다.
전체 기본 배경 하나 + 인스턴스마다 따로 고르기. 그리고 **Wallpaper Engine에 받아 둔 배경 중 "동영상형"을 골라 복사해 온다.**

## Wallpaper Engine 불러오기 — 되는 것 / 안 되는 것
Wallpaper Engine 배경 폴더마다 `project.json`이 있고 `"type"`이 정해져 있다.

| type | 내용 | 이 런처에서 |
|---|---|---|
| `video` | mp4·webm 파일 하나 (`"file"`) | **불러오기 지원** (가장 흔함) |
| `scene` | Wallpaper Engine 전용 형식(`scene.pkg`) | **못 함** — 전용 그림 엔진이 있어야 그려진다. 흐리게 보이고 "장면형은 Wallpaper Engine에서만 움직여요" 안내. `preview.jpg/gif`를 멈춘 사진으로 쓰기는 선택 가능(3단계) |
| `web` | HTML+JS | **안 함** — 남이 만든 스크립트를 런처 안에서 돌리게 되어 위험. 흐리게 + 이유 안내 |
| `application` | exe | **절대 안 함** |

찾을 곳:
1. Steam 경로: 레지스트리 `HKCU\Software\Valve\Steam` 의 `SteamPath`
2. `<Steam>\steamapps\libraryfolders.vdf`에 적힌 다른 라이브러리 폴더들 (간단한 vdf 파서, `"path"` 줄만 읽으면 됨)
3. 각 라이브러리의 `steamapps\workshop\content\431960\<번호>\` (창작마당에서 구독한 것)
4. `steamapps\common\wallpaper_engine\projects\myprojects\` (사용자가 직접 만든 것)
5. 못 찾으면 [폴더 직접 고르기] 버튼

규칙:
- 원본은 **읽기만**. 링크(심볼릭 링크·정션)는 따라가지 않는다 (`import_local.rs`와 같은 방식).
- `project.json`의 `file`은 믿지 않는다: 그 배경 폴더 **안**의 파일인지 canonicalize로 확인, 확장자 mp4·webm만.
- 화면은 경로가 아니라 **스캔 결과의 id**만 보낸다. Rust는 마지막 스캔 목록에 있는 것만 가져온다.
- 가져오면 런처 배경 폴더로 **복사**한다(원본을 계속 가리키지 않는다: Steam에서 구독 취소하면 사라지고, 아무 경로나 보여 주는 통로가 생기면 위험).
- 저작권: 창작마당 배경은 만든 사람 것이다. 사용자 PC 안에서 개인적으로 보는 것만 하고, **내보내기·공유 코드·문제 보고에 절대 넣지 않는다.** 가져오기 창에 한 줄 안내: "Wallpaper Engine에서 받은 배경은 이 PC에서만 써요".

## 1단계 — 내 사진·동영상을 배경으로 (먼저 이것만 만들고 확인받기)

### 저장 위치
- `<게임 폴더>/backgrounds/` (`library::root()` 아래. 동영상은 수백 MB라 Roaming인 데이터 폴더에 두지 않는다)
  - `<id>.<확장자>` 실제 파일, `<id>.poster.jpg` 멈춘 그림(동영상용), `backgrounds.json` 목록
    (`{ id, name, kind: "image"|"video", ext, size, source: "file"|"wallpaper-engine", weId?, added }`)
  - id는 런처가 만든 짧은 글자 `[a-z0-9-]{1,40}`만.
- 게임 폴더 옮기기(`move_library.rs`)가 이 폴더도 같이 옮기는지 확인하고, 아니면 넣는다.
- 용량 칸(`usage.rs`)에 "배경" 줄 추가는 선택.

### Rust (새 파일 `src-tauri/src/home/background.rs` 정도)
명령:
- `bg_list()` → 목록 + 각 항목의 그림 주소(`http://mlbg.localhost/<id>.<ext>`)
- `bg_add_pick()` → 파일 고르기 창(jpg·jpeg·png·webp·gif·mp4·webm) → 검사 → 복사
- `bg_add_paths(paths)` → 끌어다 놓기용(같은 검사)
- `bg_set_poster(id, jpegDataUrl)` → 화면이 동영상 첫 장면을 캔버스로 떠서 보내 줌. 크기 제한(예: 1MB), JPEG 머리 확인
- `bg_rename(id, name)`, `bg_remove(id)` → 휴지통(`system::move_dir_to_trash_warn` 계열)
- 검사: 확장자 + **파일 첫 바이트(매직 넘버)** 확인, 크기 제한(사진 30MB, 동영상 2GB — 넘으면 거부하고 이유 안내), 복사는 `.part`로 받다가 끝나면 이름 바꾸기
- 큰 사진(가로 3840 넘음)은 `image` crate로 줄여 jpg로 저장해도 됨(선택. webp·gif는 그대로)

**파일을 화면에 보여 주는 통로** (가장 중요):
- `data:`로 보내면 동영상은 너무 크다 → Tauri 사용자 정의 프로토콜 `mlbg` 등록
  (`register_asynchronous_uri_scheme_protocol`, 윈도우에서는 `http://mlbg.localhost/...`).
- **이름이 `^[a-z0-9-]{1,40}(\.poster)?\.(jpg|png|webp|gif|mp4|webm)$`인 것만**, `backgrounds/` 폴더 안의 것만 내보낸다. 그 외는 404.
- 동영상 넘기기·반복이 되려면 **Range 요청(206 응답)** 을 꼭 지원한다. Content-Type을 확장자대로.
- 프로토콜 대신 Tauri asset 프로토콜을 쓰지 않는다(허용 범위 관리가 더 넓어짐).

**CSP** (`tauri.conf.json`의 `csp`·`devCsp` 둘 다):
- `img-src`에 `http://mlbg.localhost` 추가
- `media-src 'self' http://mlbg.localhost` 새로 추가 (지금은 없어서 default-src에 막힌다)

### 설정 값
- 전체 설정 파일(`settings.rs`, `normalize`로 검사):
  - `homeBg`: 배경 id 또는 `""`(기본 = 지금처럼)
  - `homeBgDim`: 0~60 (어둡게 %, 기본 20) — 글자가 읽히게
  - `homeBgFit`: `"cover"`|`"contain"` (기본 cover)
  - `homeBgMotion`: `"always"`|`"home"`(홈에서만, 기본)|`"never"`(멈춘 그림만)
  - `homeBgSound`: 켜기/끄기 (기본 **끄기**), `homeBgVolume`: 0~100 (기본 30). 사용자가 고른다.
  - 없는 id면 normalize가 `""`로 돌린다. `defaults`에도 넣는다(설정의 [기본값으로]).
- 인스턴스(`instance.rs`): `background: Option<String>` (없음 = 전체 설정 따르기). `Overrides`가 아니라 인스턴스 정보에 둔다(게임 설정이 아니므로).
  **`instance_export.rs`·`share.rs`가 이 값을 담지 않게** 한다.

### 화면
- `src/lib/background.ts`: 보일 배경 정하기 — **인스턴스 배경 > 전체 배경 > 지금 방식**(RPG는 `HeroSlides`, 나머지는 `usePhoto`). 순서 시험(`*.test.ts`)도.
- `src/components/HomeBackdrop.tsx`: 사진이면 `PhotoFade`, 동영상이면 `<video muted loop playsInline autoplay poster=…>`.
  - 멈춤 조건은 `HeroSlides`의 `active()`와 같게: 홈이 숨겨짐, 창 숨김(`document.hidden`), 게임 중(`game-running`), 움직임 줄이기, `homeBgMotion = never` → `pause()`하고 포스터만.
  - 소리: `homeBgSound`가 켜져 있을 때만 `muted=false`, `volume = homeBgVolume/100`. 홈이 안 보이거나 창이 숨겨지거나 게임이 켜지면 소리도 같이 멈춘다. 처음에는 늘 음소거로 시작하고 설정을 읽은 뒤 켠다(켤 때 갑자기 큰 소리 방지).
  - 재생 실패(코덱 못 읽음, 예: HEVC mp4) → 포스터로 바꾸고 한 번만 `showToast("이 동영상 형식은 재생할 수 없어요 …")`.
  - 어둡게(`homeBgDim`)는 위에 반투명 검정 층. 색은 `theme.css` 변수로.
- `HomePage.tsx` 238~242줄 근처(`HeroSlides`·`PhotoFade`)를 `HomeBackdrop`으로 감싼다. 선반 카드 그림(`useArt`)은 바꾸지 않는다(1단계).
- 전체 설정 → `LauncherSections.tsx`의 `LookSection`(모양) 아래에 **"홈 배경"** `Row`들:
  - 타일 줄: [기본] [내 배경들 …] [+ 파일 추가] [Wallpaper Engine에서(2단계)]. 타일은 포스터/사진 작게, 동영상은 ▶ 표시, 고른 것은 주황 테두리. 타일 ⋯: 이름 바꾸기·지우기.
  - 어둡게 슬라이더, 채우기/맞추기, 움직임(드롭다운), 소리(스위치 + 켜면 음량 슬라이더).
  - 찾기용 `k`: "배경 바탕화면 월페이퍼 동영상 움직이는 wallpaper".
  - 바꾸면 바로 저장 + `saveSettings(changes, { label })`(되돌리기).
  - 타일 칸에 파일 끌어다 놓기.
- 인스턴스 설정(`InstanceSettings.tsx`) 정보 묶음에 "홈 배경" 줄: [전체 설정 따르기 ▾ / 배경 목록] + 주황 점·[되돌리기] 규칙 그대로.
- 홈 오른쪽 아래 등에 작은 "배경 바꾸기" 버튼은 선택(사진 위라 유리 효과 규칙 지킴).
- 글자 크기·굵기·간격 규칙(CLAUDE.md 주의)을 지킨다.

### 1단계 확인
- `npm test`, `npm run typecheck`
- Rust 시험: 이름 규칙·경로 탈출(`../`, 절대 경로, 링크)·Range 응답(앞·중간·끝)·매직 넘버·normalize(없는 id)
- `MYLAUNCHER_USER_DATA=임시폴더`로 켜서 CDP로: 사진 고르기 → 홈에 보임, mp4 고르기 → 재생, 다른 화면 갔다 오면 멈췄다 다시 재생, 움직임 줄이기 켜면 멈춤, 인스턴스별 배경이 전체보다 우선
- 작업 관리자로 동영상 재생 중 CPU/GPU 사용량 한 번 보고 보고서에 적기

## 2단계 — Wallpaper Engine에서 가져오기
- Rust `home/wallpaper_engine.rs`:
  - `bg_we_scan()` → `[{ id(스캔 안의 번호), title, type, supported, reason?, preview(작은 data URL, 최대 1장 300KB), size }]`
    - `project.json`은 크기 제한(1MB) 두고 읽기, JSON 실패는 건너뛰기, 개수 제한(예: 2000)
    - `preview.gif/jpg/png`는 `image`로 줄여 jpeg data URL (gif는 첫 장면). 크면 생략.
  - `bg_we_import(ids)` → 하나씩 복사(진행률 이벤트), 포스터는 WE의 preview를 jpg로 바꿔 저장. 이름은 `title`(길이 자르기, 제어 문자 빼기)
  - `bg_we_pick_folder()` → 자동으로 못 찾을 때
  - 레지스트리 읽기는 `windows-sys`의 `Win32_System_Registry` 기능 추가 또는 `reg query` 대신 API 사용(명령 실행은 피함)
- 화면 `dialogs/WallpaperImportDialog.tsx`: 미리보기 격자 + 찾기칸 + 종류 표시(동영상/장면/웹). 지원 안 되는 것은 흐리게 + 이유. 여러 개 골라 [가져오기] → 진행 → 끝나면 하나 골랐으면 바로 배경으로 할지 묻기. 이미 가져온 것(`weId` 같음)은 "가져옴" 표시.
- WE가 없으면: "Wallpaper Engine을 찾지 못했어요" + [폴더 고르기].
- 확인: 가짜 WE 폴더(시험용 project.json 3종 + 작은 webm)를 임시 폴더에 만들어 Rust 시험, 실제 PC에 WE가 있으면 CDP로 한 번.

## 3단계 — 있으면 좋은 것 (나중에, 사용자가 고르기)
- 장면형(scene)은 `preview.gif`를 움직이는 작은 그림으로 쓰기(화질 낮음 안내)
- 내 배경 여러 개를 슬라이드쇼로(`HeroSlides` 방식 재사용)
- 노트북 배터리 모드일 때 동영상 멈춤(`navigator.getBattery`는 WebView2에서 확인 필요)
- 처음 설정 화면(`SetupWizard`)의 외관 단계에 배경 고르기

## 손대는 파일 (예상)
- Rust: `home/background.rs`(새), `home/wallpaper_engine.rs`(새, 2단계), `home/mod.rs`, `main.rs`(명령·프로토콜 등록), `game/settings.rs`(값·normalize·defaults), `game/instance.rs`(background), `game/instance_export.rs`·`packs/share.rs`(빼기 확인), `game/move_library.rs`(확인), `Cargo.toml`(레지스트리 기능), `tauri.conf.json`(CSP 둘 다)
- 화면: `lib/background.ts`(새), `components/HomeBackdrop.tsx`(새), `pages/HomePage.tsx`, `pages/settings/LauncherSections.tsx`, `pages/instances/InstanceSettings.tsx`, `dialogs/WallpaperImportDialog.tsx`(새, 2단계), `lib/settingsStore.ts`·`pages/instances/types.ts`(모양), `styles/css/home.css`·`settings-page.css`
- `CLAUDE.md`의 구조 설명에 한 단락 추가

## 정한 것 (2026-12-07 사용자 답)
1. 배경은 **전체 하나 + 인스턴스마다 따로** 둘 다 된다.
2. 동영상 크기 제한: **2GB** (보통 배경 동영상은 20~300MB, 4K 긴 것까지 받으려고 2GB로 정함). 넘으면 이유를 말하고 거부.
3. 소리는 **사용자가 고른다** (기본 끄기, 전체 설정의 소리 스위치 + 음량).
