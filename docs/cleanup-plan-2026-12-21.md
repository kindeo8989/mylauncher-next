# 파일·코드 정리 계획 + 하위 에이전트 프롬프트 (2026-12-21)

- 기준 커밋: `aedadc4` (작업 중인 변경 없음). 이 커밋에서 `npm run typecheck`·`npm test`(화면 203·그리기 6·Rust 543)·`cargo fmt --check` 통과.
- 만든 방법: Claude가 코드를 조사해 초안을 쓰고, Codex가 두 번 반박함. Codex 주장은 Claude가 코드로 다시 확인함.
- **아직 아무것도 고치지 않았다.** 아래 프롬프트는 하위 에이전트에게 그대로 붙여 넣는 용도다.

## 1. 조사 결과 (한눈에)

코드는 이미 꽤 깨끗하다(12-08에 한 번 정리함). 그래서 이번 정리는 **작고 안전한 것만** 한다.

| 본 것 | 결과 |
|---|---|
| 어디서도 안 쓰는 export / import 안 되는 파일 | 0개 / 0개 |
| Rust 안 쓰는 코드 경고 | 0개 |
| 화면에서 안 부르는 Tauri 명령 | `instance_add_server` 1개 (일부러 남긴 안전망) |
| 이름이 코드에 안 보이는 CSS class | 14개 (대부분 이름을 이어 붙여 만드는 것) |
| 옛 구조에 묶인 CSS 규칙 | 의심됨: `settings.css`는 예전 "왼쪽 탭" 설정 화면용 (점검 3차 보고서도 "안 쓰는 옛 CSS"로 적음) |
| 똑같이 복사된 코드 | 메뉴 닫기 18줄 3곳, 작은 함수 몇 개 |
| 큰 파일 | `lib/play/playFlow.ts` 849줄 (Rust 큰 파일은 대부분 아래쪽 시험이 길어서 큼) |

## 2. 토론 결론

| 항목 | 결론 | 이유 |
|---|---|---|
| 움직임 줄이기 확인 5곳 → `spring.ts` 하나 | **한다** | 다섯 곳 글자까지 같음 |
| `sec`(ms→"1.2초") 2곳 → `format.ts` | **한다** | 같음 |
| 찾기 화면 `TYPE_RANK`·`nums`·`mcDesc` 2벌 → 하나 | **한다** | 같음 |
| 메뉴 닫기 effect 3곳 → `menuKeys.ts` 훅 | **한다** (서버 화면 포함, 부르는 줄만) | 글자까지 같음 |
| `hex2` 2곳 합치기 | **안 함** | 두 파일 모두 시험이 직접 읽는 "import 없는 파일" (Claude가 찾음) |
| `listenNothing`, 설정의 `Switch` 포장 | **안 함** | 얻는 것보다 import 바뀌는 곳이 많음 |
| `ago`·`gb` | **안 함** | 이름만 같고 하는 일이 다름 |
| Rust `safe_rel`·`safe_id`·`mtime_ms` 합치기 | **안 함** | 검사 규칙과 저장 값이 서로 다름 (보안·기억 파일이 바뀜) |
| export만 떼기 63개 | **안 함** | 거의 다 타입, 얻는 게 없음 |
| `playFlow.ts` 나누기 | **한다** (화면 이동 함수만, 순환 import 없이) | 1차 초안의 "재수출 + 순환"은 Codex 반대로 고침 |
| 죽은 CSS 규칙 지우기 | **한다** (의심 목록 → 두 가지 확인 → 지움) | 이름 검사만으로는 못 찾는 옛 규칙 |
| CSS 파일 이름 3개 바꾸기 | **한다** (폴더 이동 없음, 순서 그대로) | 홈·인스턴스·설정 이름이 헷갈림 |
| CSS 폴더 다시 짜기 | **안 함** | 순서가 바뀌면 모양이 바뀌는 위험 > 얻는 것 |
| `src/lib` 32개를 폴더로 묶기 | **안 함** (규칙만 문서에) | import 수십 곳 + 시험이 경로를 직접 씀. 소속이 확실한 파일이 거의 없음 |
| 끝난 문서 보관함으로 | **한다** (완료 근거가 있는 것만) | |
| 서버 기능 파일 | **손대지 않음** | 숨기기·삭제를 아직 안 정함 |

## 3. 순서

```
0단계 (메인)  기준 확인
    │
    ├─ A 화면 작은 함수   ┐
    ├─ B playFlow 나누기  │  동시에 (서로 다른 파일만 맡음)
    ├─ C CSS              │
    └─ D 문서             ┘
    │
F단계 (메인)  합치기·architecture.md·전체 시험·앱 눈으로 확인
```

**파일 담당표** (한 파일은 한 에이전트만):

| 에이전트 | 고치는 파일 |
|---|---|
| A | `lib/spring.ts`, `lib/format.ts`, `lib/menuKeys.ts`, `components/HeroSlides.tsx`, `components/Switch.tsx`, `components/TabIndicator.tsx`, `components/PlayButton.tsx`, `pages/SettingsPage.tsx`, `pages/instances/cards/LoadTimeCard.tsx`, `pages/instances/cards/PerfPanel.tsx`, `pages/find/VersionPickDialog.tsx`, `pages/find/detailTypes.ts`, `pages/instances/InstanceMenu.tsx`, `pages/servers/ServerPane.tsx`(메뉴 effect 자리만) |
| B | `lib/play/playFlow.ts`, 새 파일 `lib/play/navigate.ts`, 새 파일 `lib/play/playState.ts` |
| C | `src/styles/css/*.css`, `src/styles/css/shell/*.css`(`servers.css` 빼고), `src/main.tsx`(CSS import 줄과 그 위 주석만) |
| D | `docs/` 안의 파일 (`architecture.md`, `docs/mockup/`, `docs/workflows/`, `docs/release-notes/`, 이 문서 빼고) |
| F(메인) | `docs/architecture.md`, `CLAUDE.md`, `docs/mockup/*.html`의 CSS 링크, 다른 에이전트가 "남은 곳"으로 보고한 주석 |

---

## 4. 모든 프롬프트 앞에 붙는 공통 규칙

아래 각 프롬프트에 이미 들어 있다. (따로 붙일 필요 없음)

```
[공통 규칙]
- 프로젝트: C:\Users\user\source\repos\MyLauncher - rust(v2) (Tauri 2 + React + Rust 마인크래프트 런처). 기준 커밋 aedadc4.
- 먼저 CLAUDE.md를 읽고, docs/architecture.md에서 맡은 파일과 관련된 부분을 Grep으로 찾아 읽는다.
- 목표는 "동작은 그대로, 코드만 정리". 화면 모양·글자·값·순서·보안 검사가 하나라도 바뀌면 안 된다.
- **아래 '고치는 파일'에 적힌 파일만 고친다.** 다른 파일을 고쳐야 할 것 같으면 고치지 말고 보고에 "남은 곳"으로 적는다.
  (다른 에이전트가 동시에 다른 파일을 고치고 있다. git checkout·git stash·git reset·포맷터 전체 실행처럼 남의 파일을 건드리는 명령은 쓰지 않는다.)
- docs/architecture.md와 CLAUDE.md는 고치지 않는다(마지막에 메인이 모아서 고친다). 바꿔야 할 줄을 보고에 적는다.
- 서버 기능(src-tauri/src/game/server/*, src/pages/servers/*, ServersPage.tsx, lib/play/server*.ts, servers.css, docs/server-host-plan.md)은 손대지 않는다. (예외는 프롬프트에 따로 적힌 것만)
- "import 없이 유지"라고 적힌 파일(시험이 node로 직접 읽는 파일: lib/settings/season.ts·launchLook.ts·lookTime.ts, lib/news/serverNotes.ts, lib/instances/iconPaint.ts, lib/settings/accentFromImage.ts 등 tests/*.test.*가 '../src/...ts'로 읽는 파일)에는 import를 더하지 않는다.
- 커밋·푸시·버전 변경을 하지 않는다. 지울 파일은 그냥 지운다(git이 기억한다).
- 끝나면 확인: npm run typecheck, npm run lint, npm run test:ui (Rust를 안 고쳤으면 cargo test는 메인이 마지막에 한 번 돌린다).
- 보고는 한국어로 짧게: ① 바꾼 것(파일별 한 줄) ② 일부러 안 바꾼 것과 이유 ③ 돌린 시험과 결과 ④ 확인 못 한 것 ⑤ 남은 곳(다른 담당 파일·architecture.md에서 고칠 줄).
```

---

## 5. 프롬프트 A — 화면 작은 함수 합치기

```
너는 MyLauncher 정리 작업 A 담당이다. 겹치는 작은 함수를 하나로 합친다.

[공통 규칙]
- 프로젝트: C:\Users\user\source\repos\MyLauncher - rust(v2) (Tauri 2 + React + Rust 마인크래프트 런처). 기준 커밋 aedadc4.
- 먼저 CLAUDE.md를 읽고, docs/architecture.md에서 맡은 파일과 관련된 부분을 Grep으로 찾아 읽는다.
- 목표는 "동작은 그대로, 코드만 정리". 화면 모양·글자·값·순서·보안 검사가 하나라도 바뀌면 안 된다.
- 아래 '고치는 파일'에 적힌 파일만 고친다. 다른 파일을 고쳐야 할 것 같으면 고치지 말고 보고에 "남은 곳"으로 적는다. (다른 에이전트가 동시에 다른 파일을 고치고 있다. git checkout·git stash·git reset·포맷터 전체 실행처럼 남의 파일을 건드리는 명령은 쓰지 않는다.)
- docs/architecture.md와 CLAUDE.md는 고치지 않는다. 바꿔야 할 줄을 보고에 적는다.
- "import 없이 유지" 파일(tests/*.test.*가 '../src/...ts'로 직접 읽는 파일)에는 import를 더하지 않는다.
- 커밋·푸시·버전 변경을 하지 않는다.
- 끝나면 확인: npm run typecheck, npm run lint, npm run test:ui
- 보고: ① 바꾼 것 ② 일부러 안 바꾼 것과 이유 ③ 시험 결과 ④ 확인 못 한 것 ⑤ 남은 곳

[고치는 파일 — 이것만]
src/lib/spring.ts, src/lib/format.ts, src/lib/menuKeys.ts,
src/components/HeroSlides.tsx, src/components/Switch.tsx, src/components/TabIndicator.tsx, src/components/PlayButton.tsx,
src/pages/SettingsPage.tsx, src/pages/instances/cards/LoadTimeCard.tsx, src/pages/instances/cards/PerfPanel.tsx,
src/pages/find/VersionPickDialog.tsx, src/pages/find/detailTypes.ts, src/pages/instances/InstanceMenu.tsx,
src/pages/servers/ServerPane.tsx (메뉴 effect 자리와 import 한 줄만. 그 밖은 서버 기능이라 손대지 않는다)

[할 일]
1. 움직임 줄이기 확인 하나로:
   src/lib/spring.ts에 이미 `export function reducedMotion()`이 있다. 아래 네 곳의 같은 한 줄 함수를 지우고 spring.ts의 것을 import해서 쓴다.
   - components/HeroSlides.tsx:9 `const reducedMotion = ...`
   - components/Switch.tsx:26 `const reduced = ...` (이 파일의 25줄 `clamp`도 spring.ts의 export `clamp`로)
   - components/TabIndicator.tsx:23 `const reduced = ...`
   - pages/SettingsPage.tsx:72 `const reduced = ...` (이 파일은 이 한 줄과 import만 고친다)
   바꾸기 전에 네 곳 본문이 spring.ts와 글자까지 같은지 확인한다. 하나라도 다르면 그곳은 그대로 두고 보고한다.
   spring.ts가 다른 파일을 import하지 않는지 확인한다(순환이 생기면 안 된다).
2. ms 표시 하나로:
   pages/instances/cards/LoadTimeCard.tsx:9와 PerfPanel.tsx:36의
   `const sec = (ms: number) => (ms >= 1000 ? \`${(ms / 1000).toFixed(1)}초\` : \`${ms}ms\`)`를
   src/lib/format.ts에 이름을 붙여(예: `formatMs`, 이미 있는 이름과 겹치지 않게) 하나 두고 두 곳이 import한다.
3. 찾기 화면 버전 정렬 하나로:
   pages/find/VersionPickDialog.tsx:28~37의 지역 `TYPE_RANK`·`nums`·`mcDesc`를 지우고 pages/find/detailTypes.ts:80~89의 export를 import한다.
   두 곳 본문이 글자까지 같은지 먼저 확인한다. VersionPickDialog의 `mcLine`은 detailTypes에 없으니 그대로 둔다.
4. 메뉴 닫기 훅:
   PlayButton.tsx:42, InstanceMenu.tsx:66, ServerPane.tsx:55에 아래 effect가 글자까지 똑같이 있다.
     useEffect(() => { if (!open) return; focusFirstItem(menu.current);
       바깥 mousedown(menu·toggle 밖) → setOpen(false) / Escape → setOpen(false) + toggle.current?.focus() / scroll(capture) → setOpen(false)
       정리할 때 세 리스너 모두 제거 }, [open]);
   src/lib/menuKeys.ts에 `useMenuDismiss(open, setOpen, menu, toggle)` 훅을 만들고 세 곳이 그 훅을 부르게 한다.
   - 먼저 세 곳이 정말 같은지(ref 이름·타입, deps가 [open]인지, scroll의 capture true) 확인한다. 다르면 같은 곳만 바꾼다.
   - 훅 안의 동작·순서·deps를 그대로 유지한다(포커스 이동 → 리스너 등록, 정리 때 제거). setOpen은 deps에 안 넣어도 되는지 eslint(react-hooks)가 뭐라 하는지 보고, 원래처럼 [open]만 다시 등록되게 한다.
   - 각 파일에서 더는 안 쓰는 import(focusFirstItem 등)를 지운다.

[하지 않는 것]
- hex2(iconPaint.ts·accentFromImage.ts): 둘 다 시험이 직접 읽는 import 없는 파일이라 합치지 않는다.
- listenNothing, pages/settings/parts.tsx의 Switch 포장, ago, gb(이름만 같고 하는 일이 다름), Rust 함수.

[확인]
npm run typecheck, npm run lint, npm run test:ui. 그리고 바뀐 화면을 직접 본다:
npm run dev(vite, Tauri 없이)로 띄우고 Playwright(이미 설치됨, require('playwright'))로
- 홈의 플레이 버튼 옆 메뉴, 인스턴스 메뉴를 열고 → 바깥 클릭·Escape·스크롤로 닫히는지, Escape 뒤 포커스가 여는 버튼으로 돌아가는지
- 설정 화면의 스위치를 눌러 움직임이 그대로인지
를 본다. Tauri가 없어서 안 열리는 화면은 "확인 못 함"으로 적는다. 띄운 개발 서버는 끝나면 끈다.
```

---

## 6. 프롬프트 B — playFlow.ts에서 화면 이동 함수 나누기

```
너는 MyLauncher 정리 작업 B 담당이다. src/lib/play/playFlow.ts(849줄)에서 "화면 이동만 하는 짧은 함수"를 다른 파일로 옮긴다.

[공통 규칙]
- 프로젝트: C:\Users\user\source\repos\MyLauncher - rust(v2) (Tauri 2 + React + Rust 마인크래프트 런처). 기준 커밋 aedadc4.
- 먼저 CLAUDE.md를 읽고, docs/architecture.md에서 playFlow·play 관련 부분을 Grep으로 찾아 읽는다.
- 목표는 "동작은 그대로, 코드만 정리". 화면 모양·글자·값·순서가 하나라도 바뀌면 안 된다.
- 아래 '고치는 파일'만 고친다. 다른 파일을 고쳐야 할 것 같으면 고치지 말고 보고에 적는다. (다른 에이전트가 동시에 다른 파일을 고치고 있다. git checkout·git stash·git reset·포맷터 전체 실행 금지.)
- docs/architecture.md와 CLAUDE.md는 고치지 않는다. 바꿔야 할 줄을 보고에 적는다.
- 커밋·푸시·버전 변경을 하지 않는다.
- 끝나면 확인: npm run typecheck, npm run lint, npm run test:ui
- 보고: ① 바꾼 것 ② 일부러 안 바꾼 것과 이유 ③ 시험 결과 ④ 확인 못 한 것 ⑤ 남은 곳

[고치는 파일 — 이것만]
src/lib/play/playFlow.ts, 새 파일 src/lib/play/navigate.ts, 새 파일 src/lib/play/playState.ts

[할 일]
1. 먼저 지도를 그린다(고치기 전): playFlow.ts의 모듈 변수(let/const: settingsMeta, lastSettings, holds, showPage 등)와
   각 함수가 어떤 모듈 변수·같은 파일의 다른 함수를 쓰는지 표로 만든다. 특히 755줄 아래 open* 함수들
   (openFind, packStarted, openShareInstall, openRestoreServer, openImportLocal, openLogs, openPackDetail,
    backToInstances, openNewInstance, openInstanceManage, openInstance 등)이 무엇을 쓰는지.
2. 옮기는 규칙:
   - navigate.ts로는 "playFlow 안의 다른 함수를 부르지 않고, 모듈 변수는 읽기만 하는" 화면 이동 함수만 옮긴다.
     selectInstance·instanceChanged처럼 playFlow 안의 함수를 부르는 것(openInstance, openInstanceManage 등)은 playFlow에 남긴다.
   - **순환 import 금지**: navigate.ts는 playFlow.ts를 import하지 않는다.
   - navigate가 필요한 공유 것(showPage, 지금 인스턴스 id 읽기)은 playState.ts로 옮긴다.
     settingsMeta는 playFlow가 여러 곳에서 바꾸므로, playState.ts에 값과 get/set 함수를 두고 playFlow는 그 함수로 읽고 쓴다.
     (값을 두 곳에 복사해 두면 안 된다. 한 곳에만 있어야 한다.)
     playState.ts는 playFlow.ts와 navigate.ts 어느 쪽도 import하지 않는다.
   - 다른 파일의 import 줄을 바꾸지 않도록, playFlow.ts에서 옮긴 함수를 `export { openFind, ... } from './navigate';`로 다시 내보낸다.
     (이렇게 하면 playFlow → navigate → playState, playFlow → playState 방향만 있고 순환이 없다.)
   - 옮긴 함수의 본문·주석·이름·순서는 그대로. 정리 말고 "더 좋게 고치기"는 하지 않는다.
   - renderPlay(165줄)·startGame 같은 시작·취소 흐름은 이번에 옮기지 않는다.
3. 끝나고 import 방향을 grep으로 확인해 보고에 적는다(navigate.ts·playState.ts의 import 목록).
4. "진행 단계 이름: Rust ↔ src/lib/play/playFlow.ts" 짝(CLAUDE.md)이 깨지지 않았는지 본다(단계 이름 상수가 옮겨지면 안 된다).

[확인]
npm run typecheck, npm run lint, npm run test:ui.
npm run dev(Tauri 없이) + Playwright로 홈 → 찾기, 인스턴스 → 새 인스턴스, 로그 열기처럼 옮긴 함수가 하는 화면 이동을 눌러 본다.
첫 화면이 오류 없이 뜨는지(브라우저 콘솔에 ReferenceError·초기화 오류가 없는지) 꼭 본다. Tauri가 없어서 못 보는 것은 "확인 못 함". 개발 서버는 끝나면 끈다.
```

---

## 7. 프롬프트 C — CSS: 죽은 규칙 지우기 + 파일 이름 3개

```
너는 MyLauncher 정리 작업 C 담당이다. CSS에서 안 쓰는 옛 규칙을 지우고, 헷갈리는 파일 이름 3개를 바꾼다.

[공통 규칙]
- 프로젝트: C:\Users\user\source\repos\MyLauncher - rust(v2) (Tauri 2 + React + Rust 마인크래프트 런처). 기준 커밋 aedadc4.
- 먼저 CLAUDE.md(특히 "화면 규칙"과 "두 곳을 같이 고칠 것"의 CSS 관련 줄)를 읽고, docs/architecture.md에서 CSS·styles 부분을 Grep으로 찾아 읽는다.
- 목표는 "동작은 그대로, 코드만 정리". 화면 모양이 하나라도 바뀌면 안 된다.
- 아래 '고치는 파일'만 고친다. tsx·ts 파일은 고치지 않는다(다른 에이전트 담당). git checkout·git stash·git reset·포맷터 전체 실행 금지.
- docs/architecture.md, CLAUDE.md, docs/mockup은 고치지 않는다. 바꿔야 할 줄을 보고에 적는다.
- servers.css와 서버 화면 규칙은 손대지 않는다.
- 커밋·푸시·버전 변경을 하지 않는다.
- 끝나면 확인: npm run typecheck, npm run lint, npm run test:ui
- 보고: ① 바꾼 것 ② 일부러 안 바꾼 것과 이유 ③ 시험 결과 ④ 확인 못 한 것 ⑤ 남은 곳

[고치는 파일 — 이것만]
src/styles/css/*.css, src/styles/css/shell/*.css (servers.css 빼고), src/styles/theme.css(죽은 규칙이 있을 때만),
src/main.tsx (CSS import 줄과 그 바로 위 주석만)

[0. 기준 만들기 — 고치기 전에]
npx vite build --outDir <스크래치 폴더>/css-before --emptyOutDir 로 빌드하고 나온 CSS 파일을 보관한다.
(프로젝트의 dist에 빌드하지 않는다. 다른 에이전트와 겹치지 않게 스크래치 폴더를 쓴다.)

[1. 죽은 규칙 찾기 → 지우기]
- 의심 목록 만들기:
  (a) 이름 검사: 선택자 안의 class 이름이 src(tsx·ts), index.html, splash.html, public/theme.js 어디에도 없는 것.
      알려진 후보: `ip-`(servers.css라 제외), `version-row`(settings.css). `swatch-*`, `prov-*`, `season-*`는 이름을 이어 붙여 만드니 남긴다.
  (b) 구조 검사: 이름은 다른 데 있어도 **선택자 전체가 지금 JSX에서 맞을 수 없는 규칙**.
      특히 settings.css는 머리 주석이 "설정 화면: 왼쪽 탭 + 오른쪽 내용"(예전 탭 화면)이고, 지금 설정 화면은
      `<section className="page sp" data-page="settings">`에 sp- 이름을 쓴다(settings-page.css). docs/audit-2026-12-18.md 107줄에도
      "안 쓰는 옛 CSS(#versions-status, glass-panel, settings.css …)"가 적혀 있다.
      `[data-page="settings"]`에 묶인 규칙, 예전 탭·`.card`·`.row` 구조에 묶인 규칙을 하나씩 JSX와 대조한다.
  (c) 참고용: npm run dev + Playwright의 CSS coverage(chromium)로 홈·인스턴스·찾기·소식·설정·로그 화면을 돌며 한 번도 안 쓰인 규칙 목록.
      창·오류·빈 화면·마우스 올림 같은 상태는 안 나오므로 (c)는 **의심 목록일 뿐, 지워도 된다는 증거가 아니다.**
- 지우는 기준: (a) 또는 (b)로 "지금 코드에서 맞을 수 없다"가 확인된 규칙만. 동적 class(`is-${x}`, 템플릿 문자열, classList.add/toggle), 
  dialog·포털, :hover·:focus 같은 상태, html 위의 class(game-running, reduce-motion, radius-*, glass-* 등)를 쓰는 경우를 꼭 grep으로 확인한다.
  애매하면 지우지 않고 보고한다.
- 지운 규칙 목록(파일·선택자·근거)을 보고에 표로 적는다.

[2. 파일 이름 3개 바꾸기 — 폴더 이동 없음]
- ihome.css → instance-home.css, isettings.css → instance-settings.css.
- settings.css는 1번 뒤에 남은 내용을 보고 이름을 정한다(예: 설정 부품만 남으면 settings-parts.css). 남은 게 거의 없으면 이름을 바꾸지 말고 보고한다.
- main.tsx의 import 줄 **이름만** 바꾸고 **줄 순서는 절대 바꾸지 않는다.**
- CSS 파일 안의 머리 주석에 다른 CSS 파일 이름이 적혀 있으면 같이 고친다. tsx 주석·docs/mockup의 <link>는 고치지 말고 "남은 곳"에 적는다
  (알려진 곳: docs/mockup/launchers.html 18·23줄, components/EmptyState.tsx 1줄 주석, docs/architecture.md).
- main.tsx의 CSS import 위에 짧은 지도 주석을 단다: 파일마다 맡은 화면 한 줄, 그리고 "뒤에 오는 파일이 이긴다(순서를 바꾸면 모양이 바뀐다)".

[3. 확인]
- 이름 바꾸기만 따로 확인: 1번을 끝낸 상태로 한 번 빌드(css-mid), 2번 뒤 빌드(css-after). css-mid와 css-after의 CSS가 **바이트까지 같아야** 한다
  (주석은 빌드에서 빠지는지 먼저 확인. 안 빠지면 주석 차이만 있는지 diff로 보인다).
- 1번은 css-before와 css-mid의 차이가 "지운 규칙"뿐인지 diff로 확인한다.
- npm run dev + Playwright로 홈·인스턴스(새 홈·설정 탭)·찾기·소식·설정 화면 스크린샷을 고치기 전·후로 찍어 비교한다(deviceScaleFactor 1).
  Tauri 값이 없어서 안 보이는 부분은 "확인 못 함". 개발 서버는 끝나면 끈다.
- npm run typecheck, npm run lint, npm run test:ui.
```

---

## 8. 프롬프트 D — 문서 정리

```
너는 MyLauncher 정리 작업 D 담당이다. docs/에서 끝난 계획·보고서를 docs/archive/로 옮긴다.

[공통 규칙]
- 프로젝트: C:\Users\user\source\repos\MyLauncher - rust(v2). 기준 커밋 aedadc4.
- 먼저 CLAUDE.md와 docs/archive/README.md를 읽는다. archive는 "코드에 다 들어간 계획"만 두는 곳이다.
- 코드 파일(src, src-tauri, tests, scripts, public)은 하나도 고치지 않는다.
- docs/architecture.md, CLAUDE.md, docs/mockup/, docs/workflows/, docs/release-notes/, docs/server-host-plan.md, docs/curseforge-key.md,
  docs/nsis-template.md, docs/launcher-features.md, docs/cleanup-plan-2026-12-21.md는 고치지도 옮기지도 않는다.
- 커밋·푸시하지 않는다. 옮기기는 git mv를 쓴다(다른 파일을 건드리지 않는 명령만).
- 보고: ① 옮긴 것 ② 남긴 것과 이유 ③ 확인 못 한 것 ④ 남은 곳(architecture.md·코드 주석·다른 담당 파일에서 고칠 링크)

[볼 문서]
docs/audit-2026-12.md, docs/audit-2026-12-17.md, docs/audit-2026-12-18.md, docs/audit-bug-2026-12-20.md, docs/audit-bug-prompt-2026-12.md,
docs/audit-security-2026-12.md, docs/look-custom-plan.md, docs/next-plan.md, docs/settings-layout-plan.md

[할 일]
1. 문서마다 "남은 일"이 있는지 **코드와 대조해서** 판단한다. 문서에 적힌 말만 믿지 않는다.
   - 계획 문서(next-plan A~AK, look-custom-plan 단계, settings-layout-plan 2차)는 항목마다 해당 기능의 파일·명령·화면이 코드에 있는지 Grep으로 본다.
   - 점검 보고서는 항목마다 "고침/안 고침/일부러 안 고침" 표시가 있는지, 안 고친 것이 남았는지 본다.
   - 메모리·다른 문서에 "완료"라고 적혀 있어도 코드로 확인한다(예: look-custom-plan은 "1~8단계 완료"라는 기록이 있지만 확인 필요).
2. 다 끝난 문서만 docs/archive/로 git mv 한다. 하나라도 남은 일이 있으면 옮기지 않는다.
   점검 프롬프트(audit-bug-prompt-2026-12.md)는 그 보고서(audit-bug-2026-12-20.md)와 같이 움직인다.
3. 옮긴 문서를 가리키는 링크를 찾는다: git grep으로 문서 파일 이름을 저장소 전체에서 검색.
   - docs/ 안에서 내가 고칠 수 있는 문서(위 금지 목록 밖, archive 포함)의 링크는 고친다.
   - architecture.md·CLAUDE.md·코드 주석(src, src-tauri)·mockup의 링크는 고치지 말고 "남은 곳"에 파일:줄로 적는다.
4. docs/archive/README.md의 "2026-12-08 확인" 문장에 이번 날짜와 옮긴 문서를 한 줄 더한다.
5. 보고에 표를 넣는다: | 문서 | 판단(옮김/남김) | 근거(코드에서 본 것, 남은 항목 이름) |
```

---

## 9. F단계 — 메인(Claude)이 할 일

1. A·B·C·D 보고를 받고 `git diff`로 실제로 바뀐 것을 본다(보고만 믿지 않음).
2. "남은 곳"을 고친다: `docs/architecture.md`(playFlow 나눈 것, CSS 파일 이름·지도, lib 폴더 규칙 한 줄 "기능이 분명한 것만 하위 폴더에, 나머지는 lib 바로 아래"), `docs/mockup/launchers.html` CSS 링크, `components/EmptyState.tsx` 주석, `CLAUDE.md`에 바뀐 파일 이름이 있으면.
3. 전체 시험: `npm run typecheck`, `npm run lint`, `npm test`, `cd src-tauri && cargo fmt --check`.
4. `npm run tauri dev`(시험용 `MYLAUNCHER_USER_DATA` 폴더)로 앱을 켜서 홈·인스턴스·찾기·소식·설정·로그 화면과 메뉴 열고 닫기를 눈으로 본다.
5. 사용자에게 확인한 것 / 못 한 것을 나눠 보고하고, 커밋은 허락받은 뒤 한다.

## 10. 이번에 하지 않는 것 (다음에 다시 볼 것)

- 서버 기능 정리: 숨기기·삭제·친구랑 하기를 정한 뒤 (`game/server/run.rs` 1070줄 나누기도 그때).
- `src/lib` 폴더 묶기, CSS 폴더 다시 짜기.
- Rust 작은 함수 합치기, `malware.rs` 시험 안의 반복.
- 가게(store) 모양(listeners·subscribe·emit 반복 11곳 이상)을 공용 함수로 — 동작은 같아 보이지만 파일이 많아 따로 계획이 필요.
