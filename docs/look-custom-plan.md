# 화면 꾸미기 기능 더하기 — 만들기 계획

> 2026-12-15 작성. 12-16 사용자가 고른 기능으로 다시 짜고, **이미 만든 A~F를 빼고 남은 것만** 단계로 정리했다.
> 만드는 사람(다른 모델)이 이 문서만 보고 작업할 수 있게 적었다.
> 작업 전에 `CLAUDE.md`와 `docs/architecture.md`의 "화면 꾸미기"·"홈 배경" 부분을 먼저 읽는다.
> 커밋·버전 변경은 사용자 허락 전에는 하지 않는다. **단계마다** 사용자에게 계획을 말하고 확인을 받은 뒤 만든다.

## 한 줄 요약
CurseForge·Modrinth·Prism 같은 다른 런처에는 없는 **화면 꾸미기** 기능을 더한다.
핵심은 "내 배경·스킨·인스턴스와 어울리는 색이 저절로 맞춰지고, 홈이 살아 움직이는 런처"다.
무엇을 골라도 글자가 안 보이게 망가지지 않아야 한다.

## 이미 만든 것 (2026-12-16 기준, 아직 커밋 전)
다른 세션이 이 계획의 처음 판(A~F)으로 만들었다. 자세한 구조는 `docs/architecture.md`의 "화면 꾸미기". **다시 만들지 말고 여기에 붙인다.**

| 기능 | 무엇이 있나 | 주요 파일 |
|---|---|---|
| D 자유 포인트 색 | 팔레트 `custom`, 최근 색 5개, `deriveAccent`·`fixContrast`(읽기 보장), 바탕 6% 물들이기, 초록·금색에 가까우면 `data-accent-near`로 `--ok`/`--warn` 돌리기 | `public/theme.js`, `theme.css [data-palette='custom']`, `pages/settings/LookPanel.tsx` |
| A 배경에서 색 뽑기 | 팔레트 `fromBg`, `pickAccent`(64×64, 색상 24구간) | `lib/settings/accentFromImage.ts`, `lib/settings/lookSync.ts` |
| B 인스턴스별 분위기 | `instance.json`의 `look { palette?, custom?, theme? }`, `instance_set_look`, 내보내기·공유 코드에는 안 넣음 | Rust `instance.rs`(`Look::cleaned`, `LOOK_PALETTES`), `pages/instances/InstanceLook.tsx` |
| C 시간대 테마 | `lookByTime`·`lookTimes{dawn,day,dusk,night:{bg?,dim?,theme?}}`, 경계 05·08·17·20 고정, 게임 중엔 안 바꿈 | `lib/settings/lookTime.ts`, `timeStore.ts`, `BackgroundCard`의 `TimeCard` |
| E 홈 배치 | 정해진 자리 방식: 소식(right·left·off)·서버 알약·선반·관리(show·off)·플레이(right·left) | `theme.js LOOK_CHOICES`(`launcherHome*`), `shell/02-home.css`, `pages/settings/HomeLayoutCard.tsx` |
| G 보기 편하게 (1단계) | 화면 확대 90·100·110·125%(`zoom_set`, 창 최소 크기도 배율만큼), 색약 모드 `cvd`(--ok·--danger·--warn → 파랑·주황·노랑 + 상태 점 모양), 고대비 모드 `hc`(테두리·흐린 글자 진하게, 유리 불투명, 포인트 글자 7:1) | `theme.js launcherAccess`·`deriveAccent(…, strict)`, `theme.css` 맨 아래, `settings_cmd.rs zoom_set`, `components.css` 맨 아래 |
| K 계절 효과·기념일 (5단계) | 장식·입자·계절 포인트 색·기념일 | `season.ts`, `seasonStore.ts`, `seasonSync.ts`, `HomeParticles.tsx`, `SeasonDeco.tsx`, `SeasonCard.tsx` |
| L 시작 화면 (6단계) | 시작 화면 그림 | `launchLook.ts`, `launchStore.ts`, `LaunchCard.tsx`, `splash.tsx` |
| J 모양 (4단계 일부) | 모서리 둥글기, 유리 효과 세기, 위쪽 메뉴 순서·숨김 | `theme.css :root.radius-*·glass-*`, `theme.js LOOK_CHOICES`, `MenuEditCard.tsx`, `navLayout.ts`, `navStore.ts` |
| I 아이콘 그리기 (3단계 일부) | 16×16 그림판 → 128×128 PNG, 인스턴스 `icon` 칸 | `IconPainterDialog.tsx`, `iconPaint.ts`, `instance.rs instance_set_icon` |
| H 색 출처 (2단계) | 팔레트 `overworld`·`nether`·`end`, `fromSkin`(내 스킨 몸통·팔에서 뽑기) | `theme.css` 블록, `accentFromImage.ts skinBodyPixels`, `lookSync.ts`, `theme.js setSkinAccent` |
| F 테마 공유 코드 | `MLTHEME1-` + base64url(`{v:1,t,p,c,d,l}`), 1024자, 모르는 칸 버림 | `theme.js encodeThemeCode/decodeThemeCode/cleanThemeCode`, `pages/settings/ThemeShareCard.tsx` |

겹치는 순서(이미 있음): `window.launcherLook.setLayer('instance'|'time', {theme?, palette?, custom?} | null)` → **인스턴스 > 시간대 > 전체 설정 > 기본**.
시험(이미 있음): `tests/theme.test.cjs`, `tests/accentFromImage.test.mts`, `tests/lookTime.test.mts`, Rust `look_keeps_only_known_values`.

## 남은 것 / 뺀 것 (2026-12-16 사용자가 정함)

| 묶음 | 남은 것 (만든다) | 뺀다 |
|---|---|---|
| 보기 편하게 | 화면 확대, 색약 모드, 고대비 모드 | — |
| 색 | 차원 테마, 내 스킨에서 색 뽑기 | — |
| 인스턴스 | 꼬리표·폴더 (아이콘 그리기는 만듦) | — |
| 모양 | 모서리 둥글기, 유리 효과 세기, 사이드바(위쪽 메뉴) 편집 (인스턴스 목록 모양은 마지막에 결정) | — |
| 움직임 | 계절 효과(장식 + 은은한 입자 + 설정), 기념일 | 날씨 전부 |
| 연출 | 시작 화면 꾸미기, 게임 켤 때 연출 | 나만의 노란 문구 |
| 홈 | 내 캐릭터 세우기, 배경 음악 | 홈 위젯 전부, 스크린샷 슬라이드쇼, 소리 세트 |
| 나누기 | 공유 코드에 새 값 더하기 | 테마 모음집 |

## 아직 정하지 않은 것 (그 단계에 들어가기 전에 사용자에게 묻는다)
1. 꼬리표·폴더·그린 아이콘을 **모드팩 내보내기에 넣을지** (3단계. 인스턴스 색은 이미 "안 넣음"으로 만들어졌으니 같이 안 넣는 것이 기본안)
2. 기념일 날짜 표 (5단계)
3. ~~배경 음악과 배경 영상 소리가 같이 날 때~~ → 정함: 음악이 켜져 있으면 영상 소리를 자동으로 끈다 (7단계, 캐릭터 기본 꺼짐, 음악 곡당 30MB, 기본 곡 없음)

정해지지 않은 것은 추측해서 만들지 않는다. 이 문서의 "기본안"은 물어볼 때 보여 줄 제안이다.

---

## 지금 구조 (붙일 곳)

| 무엇 | 어디 | 저장 |
|---|---|---|
| 밝게·어둡게·시스템 | `theme.js` `window.launcherTheme` → `<html data-theme>` | localStorage `theme` |
| 포인트 색 | `theme.js` `window.launcherPalette`, `PALETTES = torch·forest·gold·custom·fromBg` → `<html data-palette>`. 색 값은 `theme.css [data-palette=…]` 블록(어두움·밝음 따로, 블록마다 변수 약 50개) | localStorage `palette`·`paletteCustom`·`paletteRecent`·`paletteBgAccent` |
| 팔레트 목록이 있는 곳 (새 팔레트를 더하면 모두 고친다) | `theme.js PALETTES`, `pages/settings/LookPanel.tsx PALETTES`, Rust `instance.rs LOOK_PALETTES`, `pages/instances/types.ts`, `theme.css` 블록·`--swatch-*` | — |
| 지금만 덮어쓰기 | `theme.js` `window.launcherLook.setLayer` (`'instance'`·`'time'`), `lib/settings/lookSync.ts` | 저장 안 함 |
| 움직임 줄이기 | `theme.js` `window.launcherMotion` → `<html class="reduce-motion">` | localStorage `reduceMotion` |
| 모양·배치 고르기 | `theme.js LOOK_CHOICES` (제목 줄·사이드바·아래 바·알약·소식 모양 + `launcherHome*` 배치) → `<html class>`, 한꺼번에 `window.launcherLookChoices`(`getAll`·`setAll`·`resetLayout`) | localStorage |
| 설정 화면 | `pages/settings/LauncherSections.tsx`의 **`s-look` "화면"**(밝기·포인트 색·테마 공유)과 **`s-home` "홈"**(배경·시간대·배치). 묶음 부품은 `settings/sheet.tsx` | — |
| 모서리 변수 | `theme.css --radius-control 6 / -card 8 / -panel 10 / -pill 6`. 단 CSS에 숫자로 직접 쓴 곳도 있다(`4px` 28곳, `6px` 10곳, `2px` 10곳) | — |
| 홈 배경 | Rust `home/background.rs`(`<게임 폴더>/backgrounds`, `mlbg` 통로), `components/HomeBackdrop.tsx`, `lib/settings/background.ts`·`backgroundStore.ts` | 설정 `homeBg*` |
| 인스턴스 아이콘 | `instance.json icon`, Rust `valid_icon()`: https 주소 또는 `data:image/png|jpeg|webp;base64` 150KB 미만 | instance.json |
| 스킨 3D | `components/SkinModel.tsx`(CSS 3D), Rust `account/skin.rs`, `lib/skin.ts`, `lib/accountStore.ts` | — |
| 시작 화면 | 별도 창 `splash.html` → `src/splash.tsx`, `splash.css`, Rust `main.rs open_splash()` (업데이트 진행도 여기서 보여 줌) | — |
| 게임 켜기 진행 | `lib/play/playFlow.ts`(단계 이름은 Rust와 같아야 함), `components/StepProgress.tsx` | — |

메모:
- `theme.js`는 첫 화면 전에 실행되는 일반 JS(모듈 아님). 새 모양 설정도 **여기서 먼저 적용**해야 번쩍이지 않는다. 순수 함수는 `module.exports`로 내보내 `tests/theme.test.cjs`에서 시험.
- 실제 빌드 CSP는 `style-src 'self'`. CSS 변수는 `style.setProperty()`(CSSOM)로 넣는다(`setAttribute('style')`·`<style>` 태그는 막힘).
- `media-src`는 `'self' http://mlbg.localhost`뿐. 배경 음악도 `mlbg` 통로를 쓰면 CSP를 안 바꿔도 된다.
- 대비를 재는 바탕 값 `SURFACES`(theme.js)는 theme.css와 같아야 한다(시험이 확인). 바탕 변수를 바꾸는 기능(고대비 등)은 이 값도 같이 본다.

## 꼭 지킬 규칙 (프로젝트 규칙 + 이 기능 전용)
- 색은 `theme.css` 변수에서만. 사용자가 고른 색도 **변수 값만 바꾸고**, 다른 CSS 파일에 색 코드를 쓰지 않는다.
- 글자 굵기 600 이하, 글자 크기 12·13·14·16·20·24·32·34, 간격 4px 눈금(2px 허용)은 **꾸미기로 바꿀 수 없게** 한다. 화면 확대는 전체를 같은 비율로 키우는 것이라 이 규칙과 부딪히지 않는다.
- 유리 효과는 홈 사진 위에만.
- **읽기 보장**: 새 색 출처(차원·스킨·계절)도 `deriveAccent`/`fixContrast`를 거친다.
- `--ok`(정상)·`--danger`(오류)는 사용자 색으로 바꾸지 않는다(색약 모드만 바꾼다).
- 움직이는 것(입자·캐릭터·연출)은 **움직임 줄이기·배터리(`homeBgBattery`)·게임 중**이면 멈추거나 뺀다. 다른 프로그램을 쓸 때는 `homeBgAway`를 따른다. 창이 안 보이면 멈춘다.
- 배경·음악 파일은 내보내기·공유 코드·문제 보고에 넣지 않는다.
- 사용자 파일(음악 등)은 `<게임 폴더>` 아래로 **복사**해 쓰고, 지우기는 휴지통. 화면에서 온 이름은 믿지 않고 목록의 id만. 링크(심볼릭·정션)는 따라가지 않는다(`background.rs`와 같은 방식).
- 바깥에서 온 값(공유 코드, instance.json, localStorage)은 믿지 않는다. 정해진 목록·모양만 받고 나머지는 기본값.
- Rust가 보내는 JSON은 받는 쪽 타입을 적는다(`any` 금지). instance.json·설정 칸을 늘리면 Rust ↔ TS를 같이.
- 게임이 켜져 있거나 받는 중이면 instance.json을 바꾸는 명령은 거부.
- 마인크래프트의 소리·그림 파일(Mojang 것)을 런처에 넣지 않는다. 입자·장식·아이콘 견본은 코드로 그리거나 직접 만든 것만.
- 구조를 바꾸면 `docs/architecture.md`의 "화면 꾸미기"도 같이 고친다. 두 곳을 같이 고칠 것이 새로 생기면 `CLAUDE.md`에 한 줄.

---

## 단계 (남은 것만. 바탕이 되는 것 → 어려운 것)

### 1단계 — 보기 편하게 (화면 확대 · 색약 · 고대비) ✅ 다 만듦 (2026-12-16, 아직 커밋 전)
> 계획과 다르게 한 것: 색약 모드의 ✓·!·✕ 글자 대신 **점 모양**(오류=마름모, 주의=삼각형)으로 바꿨다(점이 12px이라 글자가 안 읽힌다). 화면 확대는 CSS `zoom`이 아니라 창 자체 확대(`set_zoom`)이고 창 최소 크기를 배율만큼 키운다. 켤 때 저장된 확대를 보내므로 아주 잠깐 100%로 보일 수 있다. 공유 코드에는 8단계에서 넣는다.
먼저 하는 이유: 뒤 단계의 색이 고대비·색약 모드 위에서도 맞아야 한다. 설정 위치: **설정 › 화면**.
- **화면 확대** 90·100·110·125%: Tauri 2 `WebviewWindow::set_zoom` 또는 CSS `zoom`. localStorage `uiZoom`, 첫 화면 전에 적용.
  - ⚠️ 위쪽 줄 높이(`--titlebar-height` 44 ↔ `main.rs TITLEBAR_HEIGHT`)와 윈도우 기본 버튼 위치가 어긋나지 않는지 꼭 확인. 어긋나면 제목 줄은 확대에서 빼는 방법을 찾는다.
  - 창 최소 크기에서 125%로 홈·설정이 깨지지 않는지.
- **색약 모드**: `<html class="cvd">` → `theme.css`에서 `--ok`·`--danger`·`--warn`을 파랑·주황 계열로(모든 팔레트 × 밝게/어둡게, `data-accent-near`가 바꾼 `--ok`보다 먼저). 색만으로 구분하던 곳(상태 점 등)에 모양(✓·!·✕)도 붙인다 — 먼저 Grep으로 찾는다.
- **고대비 모드**: `<html class="hc">` → `--border`, `--field-border`, `--text-muted`를 진하게, `--glass-*` 투명도 낮추기. 모든 팔레트(torch·forest·gold·custom·fromBg + 2단계 차원) × 밝게/어둡게. 고대비일 때 `fixContrast` 기준을 올릴지(본문 7:1) 같이 본다.
- 이 셋은 인스턴스·시간대 덮어쓰기와 상관없이 항상 적용.
- 시험: 저장 값 이상할 때 기본, 고대비에서 모든 팔레트 대비 기준(theme.test.cjs).

### 2단계 — 색 출처 늘리기 (차원 테마 · 스킨에서 뽑기) ✅ 다 만듦 (2026-12-16, 아직 커밋 전)
> 계획과 다르게 한 것: 오버월드는 "잔디 초록" 포인트가 숲과 헷갈려 **하늘 파랑 포인트**로 했고 정상(--ok)이 잔디 초록이다. "기본 스킨이면 타일을 흐리게"는 Mojang 기본 스킨 그림을 넣을 수 없어서 "스킨이 없을 때(Rust가 noSkin)"만 회색으로 한다(스킨을 안 바꾼 계정은 기본 캐릭터 색이 나온다).
- **차원 테마**: `theme.css`에 팔레트 3개를 forest·gold와 같은 방식(어두움·밝음 블록)으로. "팔레트 목록이 있는 곳" 다섯 곳을 모두 고친다(Rust `LOOK_PALETTES` 포함 → 인스턴스 색으로도 고를 수 있게, 공유 코드도 자동으로 받음).
  - `overworld`: 잔디 초록·하늘 파랑 (`--ok`는 forest처럼 청록)
  - `nether`: 붉은 네더랙·용암 주황 (`--danger`와 구분되게 포인트는 주황 쪽)
  - `end`: 짙은 보라·엔드석 연노랑
- **스킨에서 뽑기**: 팔레트 `fromSkin`. 이미 있는 `pickAccent`를 스킨 그림의 몸·팔 칸(얼굴·투명 칸 제외)에 쓴다. 스킨은 `lib/accountStore.ts`·`lib/skin.ts`에서 받는 것. `fromBg`처럼 마지막 색을 localStorage(`paletteSkinAccent`)에 둬 첫 화면부터 쓴다. 계정이 없거나 기본 스킨이면 타일을 흐리게, 고른 상태면 torch로.
  - `fromBg`와 같은 길(`lookSync.ts`, `launcherPalette.setBgAccent` 같은 함수 `setSkinAccent`)로 만든다.
- 시험: 투명한 스킨 칸 무시, 회색 스킨 → 기본 색, 새 팔레트 이름이 Rust·TS·theme.js 목록에서 같은지.

### 3단계 — 인스턴스 쪽 (꼬리표·폴더 · 아이콘 그리기) — 아이콘 그리기만 ✅ 만듦 (2026-12-16, 아직 커밋 전). 꼬리표·폴더는 아직 안 만듦(마지막에 결정)
Rust `instance.rs` ↔ `pages/instances/types.ts` 같이.
- **instance.json 칸 기본안**: `tags?: string[]`(최대 5개, 각 20자), `group?: string`(40자). Rust에서 길이·모양 검사, 이상하면 버림. 내보내기에 넣을지는 "정하지 않은 것" 1번.
- **꼬리표·폴더**: 꼬리표 색은 정해진 8색(`theme.css --tag-1`~`--tag-8`, 밝게/어둡게)에서 고른다. 색 연결 `{이름: 색번호}`는 전체 설정(Rust `settings.rs` ↔ `settingsStore.ts`). 인스턴스 목록(`InstancesPage.tsx`, 이미 있는 여러 개 고르기 `useMultiPick`과 같이 동작)·홈 선반에서 폴더별 묶어 보기·꼬리표로 거르기.
- **아이콘 그리기**: 16×16 픽셀 그림판 대화 상자(`dialogs/IconPainterDialog.tsx` 새 파일). 연필·지우개·채우기·스포이트, 기본 16색 + 직접. 저장은 PNG를 키워서(128×128, 이웃 픽셀 그대로) `data:image/png;base64`로 기존 `icon` 칸에 — `valid_icon()` 150KB 안. 지금 아이콘 불러와 고치기도.
- 시험: Rust 칸 검사(긴 이름, 꼬리표 10개), 그림판 PNG 크기.
- **만든 것(아이콘 그리기)**: Rust `instance_set_icon`(PNG data 주소만, 150KB 안, 게임 켜짐·받는 중 거부, null이면 지움) + `lib/instances/iconPaint.ts`(칠하기·선·채우기·128px 키우기, 시험 `tests/iconPaint.test.mts`) + `IconPainterDialog.tsx`. 입구는 인스턴스 설정 › 정보의 "아이콘" 줄([그리기]·[지우기]). 새 인스턴스 만들기 창에는 넣지 않음. 모드팩 내보내기·공유 코드에는 안 들어감(마지막에 결정).

### 4단계 — 모양 (모서리 · 유리 세기 · 목록 모양 · 사이드바 편집) — 목록 모양만 빼고 ✅ 만듦 (2026-12-16, 아직 커밋 전). 목록 모양(큰 그림·목록·격자)은 마지막에 폴더·꼬리표와 같이 결정
> 만든 것: 모서리·유리 세기는 설정 › 화면, "사이드바"는 실제로 위쪽 메뉴 줄이라 설정 › 화면 › 위쪽 메뉴에서 편집(끌기 대신 [↑][↓] 버튼, 모두 전체 설정만, 인스턴스별 값 없음). 유리 세기는 계획의 "설정 › 홈"이 아니라 모서리와 같이 화면 묶음에 뒀다(화면 [기본값으로]가 같이 돌린다). 메뉴 순서·숨김은 공유 코드에 안 넣는다.
- **모서리 둥글기** 3단계(각지게·기본·둥글게), 설정 › 화면: 먼저 CSS에 숫자로 쓴 `border-radius`(4px·6px·2px)를 변수로 바꾼다(`50%` 동그라미는 그대로). 그 뒤 `<html data-radius>`로 `--radius-*` 값만 바꾼다.
- **유리 효과 세기**(약하게·기본·강하게), 설정 › 홈: `--glass-*` 투명도와 흐림 정도. 홈 사진 위에만. 고대비 모드면 아래 한계.
- **인스턴스 목록 모양**(큰 그림·목록·격자): `InstancesPage.tsx`, `shell/03-instances.css`. 3단계 폴더 묶기와 같이 동작.
- **사이드바 편집**(순서 바꾸기: 끌기 + 키보드 ↑↓, 숨기기): 홈·설정은 숨길 수 없게. 빠른 찾기(`QuickFind`)로는 숨긴 화면도 갈 수 있게.
- 저장은 `LOOK_CHOICES`처럼 localStorage + 첫 화면 전 적용. 각 항목 "기본으로", 설정 묶음의 [기본값으로]에도 포함.
- 확인: 창 최소·최대 크기, 화면 확대 125%에서 겹침 없음.

### 5단계 — 움직임 (계절 효과 · 기념일) ✅ 만듦 (2026-12-16, 아직 커밋 전)
> 만든 것: 계획대로(장식·입자·세기 3단계·계절 포인트 색·기념일, 설정 › 홈, [기본값으로] 포함). 기념일 날짜는 기본안 그대로(새해 12/31~1/2·크리스마스 12/20~26·할로윈 10/25~31)로 만들었고 `season.ts HOLIDAYS` 한 곳에서 고친다. 장식은 봄·가을·새해·크리스마스·할로윈에 구석 그림, 겨울은 소식 카드 윗변의 눈, 여름은 입자(반딧불)만. 입자 CPU는 아직 측정 못 함.
보여 주는 순서는 **기념일 > 계절 > 기본** (사용자가 정함). 날씨는 없다. 설정 위치: **설정 › 홈**에 "계절 효과" 묶음.

- **계절 효과 = 가장자리 장식 + 은은한 입자** (사용자가 미리보기로 고름)

  | 계절 | 장식 (움직이지 않음) | 입자 |
  |---|---|---|
  | 봄 3~5월 | 구석에 벚꽃잎 몇 장 | 벚꽃잎 |
  | 여름 6~8월 | 없음 또는 풀잎 몇 개 | 반딧불 (저녁·밤에만 — `lookTime.ts periodOf`의 dusk·night, 깜빡임) |
  | 가을 9~11월 | 구석에 단풍 몇 장 | 낙엽 |
  | 겨울 12~2월 | 카드·패널 윗변에 눈이 쌓인 모양 | 눈 |

  - **장식**: 홈 카드(소식 카드·아래 바 등) 윗변과 홈 구석에 붙는 정지 그림. CSS `::before`/`::after` 또는 코드로 그린 작은 SVG(이미지 파일 없음). 색은 `theme.css --season-*` 새 변수(밝게/어둡게). 글자·버튼을 가리지 않게 카드 바깥쪽 위·구석에만. E 홈 배치(소식 left·off 등)가 바뀌어도 따라가게.
  - **입자**: 홈 배경 위·글자 아래 `<canvas>` 하나(`components/HomeParticles.tsx` 새 파일). 코드로 그린 작은 원·타원.
    - 세기별 시작값(화면에서 보고 조정): **은은하게** 동시에 15개쯤·반지름 1~3px·반투명 약 55%·느리게, **보통** 35개쯤, **많이** 80개쯤.
    - `requestAnimationFrame`, 창이 안 보이면 멈춤. 홈이 아닌 화면·게임 중·움직임 줄이기·배터리면 끔. CPU 사용을 확인(개발자 도구 성능 탭)하고 보고.
  - 계절 경계는 위 표(남반구 고려 안 함).
- **설정** (사용자가 정함)
  - `계절 장식` 켜기/끄기 (기본 켬)
  - `계절 입자` 켜기/끄기 (기본 켬)
  - `입자 세기`: 은은하게(기본) · 보통 · 많이 — 입자가 꺼져 있으면 흐리게
  - `계절 포인트 색` 켜기/끄기 (**기본 끔** — 끄면 고른 포인트 색 그대로)
    - 켜면 계절 색을 `deriveAccent()`로(읽기 보장 그대로). 기본안 색: 봄 벚꽃 분홍, 여름 잎 초록(`data-accent-near`로 `--ok` 돌리기), 가을 단풍 주황, 겨울 눈 파랑. 기념일 기간엔 기념일 색이 있으면 그 색.
    - 순서: **인스턴스 색 > 계절 포인트 색 > 시간대 > 전체 설정의 포인트 색**. `launcherLook.setLayer`에 `'season'` 층을 더하는 방식으로(지금은 `'instance'`·`'time'`만 받음). 시간대 층은 밝기만 바꾸므로 포인트 색과 부딪히지 않는지 확인.
    - 바탕(`--bg` 등)은 custom 팔레트처럼 6%만 물든다(이미 있는 규칙).
  - `기념일 장식` 켜기/끄기 (`holidayDeco`, 기본 켬)
  - 저장: localStorage(`seasonDeco` `on|off`, `seasonParticles` `on|off`, `particleLevel` `1|2|3`, `seasonAccent` `on|off`, `holidayDeco` `on|off`), 이상한 값은 기본값. 설정 › 홈 [기본값으로]에 포함.
- **기념일**: 날짜 표(기본안: 새해 12/31~1/2, 크리스마스 12/20~12/26, 할로윈 10/25~10/31 — "정하지 않은 것" 2번). 그 기간엔 계절 대신 기념일 장식·입자(예: 크리스마스 = 눈 + 작은 장식). 위의 켜기/끄기·세기를 그대로 따른다.
- 시험: 날짜 → 계절·기념일(연말연초 넘는 기간), 설정 값 이상할 때 기본값 — 순수 함수로(`lib/settings/season.ts` 새 파일 + `tests/season.test.mts`).

### 6단계 — 시작 화면 · 게임 켤 때 연출 ✅ 만듦 (2026-12-16, 아직 커밋 전) (진행 모양·팁은 2026-12-16에 뺌, 시작 화면 그림만 남음)
> 만든 것: 진행 모양 3가지, 팁(기본 8개 + 내 팁), 시작 화면에 홈 배경 멈춘 그림 깔기(기본 끔). 시작 화면의 포인트 색은 theme.js가 이미 따라서 따로 옵션을 만들지 않았다. 게임 켤 때 진행 모양은 플레이 버튼 안의 진행 표시 한 곳만 바꿨다.
- **시작 화면 꾸미기**: `splash.tsx`/`splash.css`. 고를 것: 그림(기본 / 지금 홈 배경의 멈춘 그림), 포인트 색 따르기. 시작 화면은 메인 창보다 먼저 뜨고 **업데이트 진행도 보여 주므로**, 값이 없거나 깨져도 기본 모양으로 바로 떠야 한다. 같은 출처라 localStorage를 읽을 수 있는지 먼저 확인. 큰 동영상은 안 씀.
- **게임 켤 때 연출**: 진행 모양(막대·원·블록 쌓기)과 팁 문구(런처 기본 팁 + 내가 쓴 팁, 끌 수 있음). 진행 단계 **이름과 순서는 바꾸지 않는다**(`playFlow.ts` ↔ Rust). 보여 주는 모양만. 오류는 지금처럼 바로 보여야 한다.

### 7단계 — 홈 캐릭터 · 배경 음악 ❌ 만들었다가 뺌 (2026-12-16, 사용자 요청). 아래는 옛 계획
- **홈에 내 캐릭터**: `SkinModel.tsx`를 홈 한쪽에 — `LOOK_CHOICES`에 `launcherHomeChar`(right·left·off 같은 정해진 자리, 기본 off 또는 물어봄) 더하기, `HomeLayoutCard`에 줄 하나. 포즈(서기·손 흔들기·앉기 — 팔·다리 상자 회전만), 마우스를 따라 고개(각도 제한). 계정이 없으면 숨김. 움직임 줄이기면 서기만, 게임 중엔 빼기.
- **홈 배경 음악**: Rust `home/music.rs`(새 파일) — `background.rs`와 같은 방식. 설정 › 홈.
  - mp3·ogg·m4a를 `<게임 폴더>/music`에 복사(파일당 30MB 제한 기본안, 확장자·첫 바이트 확인), 목록 id로만, 지우기는 휴지통, 링크 안 따라감.
  - 화면에는 `mlbg` 통로(새 경로 하나) → CSP 안 바꿈.
  - 재생 목록 순서·섞기·음량. 배경 영상 소리와 겹칠 때는 "정하지 않은 것" 3번.
  - 게임을 켜면 멈추고, 끄면 다시(선택). 다른 프로그램을 쓸 때는 `homeBgAway`.
  - 내보내기·공유 코드·문제 보고에 넣지 않는다.
- 시험: Rust 복사·검사(이상한 확장자, 큰 파일, 링크), 목록에 없는 id 거부.

### 8단계 — 공유 코드에 새 값 더하기 ✅ 만듦 (2026-12-16, 아직 커밋 전). 계절·진행 모양은 v2 칸으로, 보기 편하게·메뉴·팁은 안 담음(결정)
이미 있는 `MLTHEME1` 코드(`{v:1,t,p,c,d,l}`)를 넓힌다.
- 새 팔레트(차원·`fromSkin`)는 `PALETTES`에 들어가면 자동으로 받는다 — 시험만 더한다.
- 새로 담을 것: 보기 편하게 3가지, 모서리·유리 세기·목록 모양·사이드바, 계절·기념일 설정, 캐릭터 자리. 대부분 `LOOK_CHOICES`에 들어가면 `l` 칸으로 같이 간다 — `LOOK_CHOICES`에 안 들어간 값만 새 칸.
- 칸 모양이 바뀌면 `v: 2`. **v1 코드도 계속 읽는다**(옛 코드 시험).
- 넣지 않는 것: 배경·음악 파일, id, 경로, 꼬리표·폴더·그린 아이콘(인스턴스 것).
- 1024자를 넘지 않는지 시험(모든 칸을 채운 코드).

---

## 각 단계 끝에 할 것
1. `npm run typecheck`, `npm test` (Rust를 고쳤으면 Rust 시험도)
2. `npm run tauri dev`(`MYLAUNCHER_USER_DATA=임시폴더`)로 실제로 띄워 확인 — 밝게/어둡게, 고대비·색약 켠 상태, 홈·설정·찾기·인스턴스·대화 상자, 껐다 켰을 때 번쩍임 없음
3. `docs/architecture.md` "화면 꾸미기" 고치기, 새로 "두 곳을 같이" 고칠 것이 생기면 `CLAUDE.md`에 한 줄
4. 이 문서의 "이미 만든 것" 표에 한 줄 더하고 그 단계를 "다 만듦"으로 표시
5. 사용자에게 "확인한 것 / 못 한 것"을 나눠 보고. 커밋은 허락받은 뒤 `docs/workflows/push.md` 순서대로

## 하지 않는 것
- 사용자 CSS 직접 넣기(아무 CSS) — 화면 규칙이 깨지고 위험하다.
- 글꼴·글자 크기·굵기 바꾸기 (대신 화면 확대).
- 남이 만든 스크립트가 도는 테마, 테마 모음집 받기.
- 공유 코드에 배경·음악 파일 넣기.
- 홈 위젯(플레이 기록·메모·즐겨찾는 서버), 스크린샷 슬라이드쇼, 노란 문구, 소리 세트 — 사용자가 뺌.
- 날씨 효과 전부(실제 날씨·게임 속 날씨·무작위 날씨) — 사용자가 뺌. 위치를 쓰거나 밖으로 보내는 기능도 만들지 않는다.
