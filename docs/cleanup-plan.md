# 정리 계획 (2026-12-08)

아직 아무것도 고치지 않았다. 단계마다 허락받고 하나씩 한다. 각 단계 끝에 `npm run typecheck`·`npm test`로 확인한다.

## 지금 상태 (조사한 결과)
- Rust: `cargo check --all-targets` 경고 **0개**. `allow(dead_code)`도 없음. → 손댈 것 거의 없음.
- TypeScript: `noUnusedLocals`가 이미 켜져 있어 안 쓰는 변수는 없음. 대신 **아무도 안 쓰는 export 함수**가 있음.
- CSS: 코드에서 이름이 안 보이는 class가 **67개 후보**(진짜 안 쓰는지는 하나씩 확인 필요 — `is-${x}`처럼 글자를 이어 붙여 만드는 이름이 있어서).
- 큰 파일: `shell.css` 4631줄(혼자 전체의 7%), `import_local.rs` 1166줄, `packs/mod.rs` 951줄.
- 문서: `docs/`에 끝난 계획 문서가 많이 섞여 있음.

## 1단계 — 안 쓰는 코드 지우기 (쉬움, 위험 낮음) ✅ 2026-12-08 끝 (73줄 지움, 타입 검사·화면 시험 통과)
- 하다 보니 `launcherInfo.ts`의 설정 정보 저장 부분(`publishSettingsMeta`·`SettingsMeta`)도 저장만 하고 읽는 곳이 없어 같이 지움.
어디서도 안 쓰는 것 (같은 파일 안에서도 안 씀):
- `lib/instancesStore.ts` `artOf`
- `lib/launcherInfo.ts` `subscribeLauncherInfo`, `getSettingsMetaForReact`
- `lib/modTypes.ts` `ModActionResult` (Rust 쪽 `mods/list.rs`와 같이 확인)
- `lib/modsStore.ts` `renameModMeta`
- `lib/ui.ts` `sleep`
- `pages/mods/helpers.tsx` `ModIconBox`, `NameEl`, `SizeEl`, `isLocalList`

그 밖에 약 60개는 **자기 파일 안에서만 쓰는데 export가 붙은 것** → `export`만 떼면 됨(동작 변화 없음). 급하지 않음.

## 2단계 — 안 쓰는 CSS 지우기 (보통)
- 후보 67개를 하나씩 코드에서 검색해 정말 안 쓰면 지움.
  예: `settings-layout`, `settings-tabs`, `settings-toast`, `java-slot*`, `advanced-*`, `size-chip*` — 예전 설정 화면 흔적으로 보임.
- 지운 뒤 앱을 켜서 설정·인스턴스·찾기 화면을 눈으로 확인.

## 3단계 — 큰 파일 나누기 (보통, 동작 변화 없음)
- `shell.css`를 이미 있는 구역 제목대로 나눔: `topbar.css`, `home.css`, `news.css`, `find.css`, `empty.css` …
  (불러오는 순서는 지금과 똑같이 유지 — 순서가 바뀌면 모양이 바뀔 수 있음)
- Rust `packs/import_local.rs`는 런처별(CurseForge·Modrinth·Prism…) 읽는 부분을 작은 파일로.
- 나눈 뒤 `docs/architecture.md` 같이 고침.

## 4단계 — 문서·파일 정리 (쉬움) ✅ 2026-12-08 끝
- 끝난 계획 9개를 `docs/archive/`로 옮기고, 그 이름을 적은 곳(architecture.md·코드 주석·목업) 경로를 고침.
- `docs/mockup/`은 **그대로 둠**: 설정·소식 화면 코드와 architecture.md가 지금도 디자인 기준으로 가리킨다.
- `server-host-plan.md`는 아직 고치는 중이라, `audit-2026-12.md`는 남은 항목(H1~H3 등)이 있어 그대로 둠.

(처음 계획:)
- 끝난 계획 문서를 `docs/archive/`로 옮김: `rebuild-plan`, `redesign-plan`, `launchers-plan`, `animation-plan`, `settings-plan`, `find-content-plan`, `home-background-plan`, `xmcl-analysis` 등 (옮기기 전에 다 끝났는지 같이 확인).
- `docs/mockup/*.html`(약 320KB)도 `docs/archive/mockup/`으로. 앱은 안 씀.
- `docs/audit-2026-12.md`의 L5("안 쓰는 코드")는 이 계획으로 처리됨 표시.
- 루트의 `app-icon-src.png`·`splash.html`·`remote-config/`는 **쓰는 중이라 그대로 둠**.

## 5단계 — 작은 통일 (선택)
- 시험 파일 중 `tests/theme.test.cjs` 하나만 형식이 다름 → `.mts`로 맞출 수 있음.
- 코드 안 TODO·FIXME 21개를 훑어 끝난 것은 지움.

## 코딩 언어를 바꿔야 하나? → **안 바꾸는 게 좋음**
- 지금 Rust(뒤쪽) + TypeScript·React(화면)는 Tauri의 정석 조합이고, Rust 경고 0개·TS 엄격 검사로 이미 잘 관리됨.
- 바꾸면 수만 줄을 다시 써야 하고, 1.x 사용자 업데이트 연결을 깨뜨릴 위험만 커짐.
- 굳이 꼽자면 바꿀 만한 작은 것만:
  - 스크립트(`scripts/*.mjs`)는 JS 그대로 둬도 됨. 타입이 필요해질 때만 `.mts`로.
  - CSS가 커지는 게 가장 큰 불편이라 **언어 변경보다 3단계 파일 나누기**가 효과가 큼.

## 추천 순서
1단계 → 4단계 → 2단계 → 3단계 → 5단계 (쉽고 안전한 것부터)
