# 릴리스 순서

사용자가 "릴리스해"처럼 말로 시키면 이 순서대로 한다. 채널(`stable`·`test`)과 버전을 말하지 않았으면 물어본다.
릴리스는 GitHub(kindeo8989/mylauncher-releases)에 공개되므로 4단계 전에 반드시 다시 묻는다.

## 열쇠
- 서명 비밀 열쇠(.pem)와 CurseForge 열쇠 파일의 **위치는 Claude 메모리**에 있다(이 문서·Git에는 적지 않는다).
- 두 파일 모두 내용을 읽거나(Read·cat) 화면·로그·파일에 내보내지 않는다. 경로 글자만 명령에 넘긴다.
- 메모리에 위치가 없거나 파일이 없으면 멈추고 사용자에게 묻는다.

## 1. 준비 확인
- `git status`가 깨끗하고 `main`인지, 푸시가 안 된 커밋이 있는지 본다. 어긋나면 알리고 물어본다.
- `package.json` 버전과 채널이 맞는지 본다.
  - 시험판(test): `X.Y.Z-beta.N` / 정식(stable): 숫자만 `X.Y.Z`
  - 같은 숫자를 시험판·정식으로 따로 내면 자동 업데이트가 건너뛴다.
- 버전을 바꿔야 하면 새 버전을 말하고 **허락받은 뒤** `npm run version:set -- <버전>`.

## 2. 패치노트
- `docs/release-notes/release-notes-<버전>.md`가 있는지 본다.
- 없으면 지난 릴리스 이후 `git log`를 보고 초안을 써서 보여 주고, 확인받은 뒤 저장한다.
  모양은 바로 전 패치노트 파일을 따라 한다(사용자가 읽는 쉬운 말, 개발 용어 빼기).

## 3. 파일 만들기 (올리지 않음)
오래 걸리므로(빌드 포함 수 분) 백그라운드로 실행한다. PowerShell 한 명령 안에서 열쇠를 넣고 바로 빌드한다:

```powershell
$env:CURSEFORGE_API_KEY = (Get-Content '<CurseForge 열쇠 파일>' -Raw).Trim(); npm run release -- '<서명 열쇠.pem>' <채널>
```

- 시험(`npm test`)이 여기서 같이 돈다. 실패하면 멈추고 원인을 보고한다.
- 업데이트 목록·원격 설정을 만들 때 지난 파일의 서명을 먼저 확인한다. **"서명이 맞지 않아요"·"서명 파일이 없어요"로 멈추면 올라가 있는 파일이 바뀌었을 수 있으니 임의로 우회하지 말고 사용자에게 보고한다.** "404"로 멈추면 정말 처음일 때만 `MANIFEST_NEW=1`(설정은 `CONFIG_NEW=1`)을 붙인다. 나쁜 항목이 있다고 멈추면 `MANIFEST_REMOVE=<버전>`으로 빼고 다시 한다(사용자 확인 후). 정식 버전을 거둘 때는 GitHub 릴리스도 내려야 한다(사용자 확인 후): 목록을 못 읽는 런처는 릴리스 목록을 보고 그 버전을 받을 수 있다.
- 끝나면 `dist-release/`에 파일이 다 있는지, 버전·채널이 맞는지 보고한다.

## 4. 올리기 (밖으로 공개됨 → 반드시 다시 묻는다)
"v<버전>을 <채널>로 올릴까요?"라고 묻고, **분명한 예**를 받은 뒤에만:

```powershell
$env:CURSEFORGE_API_KEY = (Get-Content '<CurseForge 열쇠 파일>' -Raw).Trim(); npm run release -- '<서명 열쇠.pem>' <채널> --publish --skip-tests
```

3단계에서 시험을 통과했으니 `--skip-tests`를 붙인다(빌드는 다시 한다).

## 5. 올린 뒤 확인
- 몇 분 뒤 `cd src-tauri && cargo test live_manifest -- --ignored --nocapture`로 업데이트 목록을 확인한다(바로는 404일 수 있음).
- 버전·패치노트 변경이 커밋 안 됐으면 알리고, 커밋은 허락받은 뒤 한다(`docs/workflows/push.md`).

## 보고
확인한 것(시험 통과, 파일, 올린 주소, live 시험)과 못 한 것을 나눠서 짧게.

## 설치 프로그램(`MyLauncher-Setup.exe`)을 새로 만들 때
릴리스 스크립트는 설치 프로그램을 만들지 않는다(`npm run setup:build`로 따로 만든다). 새로 만들어 내보내기 전에:
- `installer/src-tauri/src/net.rs`의 `MIN_SEQ`를 **그때 올라가 있는 `latest.json`의 `seq`**로 올린다(공개 주소 `.../releases/download/update-manifest/latest.json`의 `"seq"`). 낮추지 않는다. 이보다 낮은 번호의 목록은 서명이 맞아도 거부한다(옛 목록 되돌리기 막기).
- `MANIFEST_NEW=1`로 목록을 처음부터 다시 시작하면 seq가 1부터라서, `MIN_SEQ`를 올린 설치 프로그램은 모두 "목록이 너무 오래됐어요"로 막힌다. 그럴 일이 생기면 먼저 알린다.
