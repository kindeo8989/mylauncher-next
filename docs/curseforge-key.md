# CurseForge 열쇠(API key) 관리

## 왜 이 문서가 있나
- 런처는 CurseForge 모드팩·모드를 찾고 받을 때 API 열쇠를 써요.
- 열쇠는 빌드할 때 실행 파일 안에 들어가요(`src-tauri/src/packs/curseforge.rs`의 `option_env!("CURSEFORGE_API_KEY")`).
- 그래서 실행 파일을 뜯어보면 열쇠를 꺼낼 수 있어요. **코드로는 막을 방법이 없어요.**
  모든 데스크톱 런처가 같은 문제를 가지고 있어요.
- 막을 수 없으니, 열쇠가 새거나 막혔을 때 **빨리 바꿔 다시 배포하는 것**이 대책이에요.

## 지킬 것
- 열쇠를 코드·Git·로그·채팅·스크린샷에 넣지 않아요.
- 빌드하는 PC의 환경 변수로만 넣어요. 파일에 적어 두었다면 Git 폴더 밖에 둬요.
- 친구가 직접 쓰는 열쇠 파일(`%APPDATA%\MyLauncher-Web\curseforge-api-key.txt`)은 빌드에 넣은 열쇠가 없을 때만 쓰여요.

## 이럴 때 열쇠를 바꿔요
- 런처에서 "지금은 CurseForge를 쓸 수 없어요" 안내가 모두에게 뜰 때
  (CurseForge가 열쇠를 막았거나 사용량을 넘긴 경우)
- 열쇠가 어딘가에 노출된 것 같을 때
- CurseForge 콘솔에서 이상한 사용량이 보일 때

## 바꾸는 순서
1. https://console.curseforge.com 에 로그인해요.
2. API Keys에서 **새 열쇠를 만들어요.** 옛 열쇠는 아직 지우지 않아요.
   지금 쓰는 사람들의 런처가 바로 끊기지 않게 하려는 거예요.
3. 새 열쇠로 시험해요. PowerShell에서:
   ```powershell
   $env:CURSEFORGE_API_KEY = "새 열쇠"
   npm run tauri dev
   ```
   인스턴스 화면에서 CurseForge 모드팩이 찾아지는지 봐요.
4. 버전을 올리고 패치노트를 써요. 버전은 허락받은 뒤 `npm run version:set -- <버전>`으로 올려요.
5. 같은 PowerShell 창에서 릴리스를 만들어요.
   ```powershell
   npm run release -- <비밀키.pem> stable
   ```
   `scripts/release.mjs`는 `CURSEFORGE_API_KEY`가 없거나 모양이 이상하면 멈춰요.
6. 확인한 뒤 `--publish`로 올려요.
7. 대부분 업데이트를 받은 뒤(며칠 뒤) CurseForge 콘솔에서 **옛 열쇠를 지워요.**
   열쇠가 노출된 경우라면 기다리지 말고 바로 지워요.
   이때 아직 업데이트하지 않은 사람은 CurseForge를 잠깐 못 써요.

## 열쇠가 막혀도 되는 것
- 서버 모드 동기화(GitHub), Modrinth, FTB, 파일 불러오기는 CurseForge 열쇠와 상관없이 그대로 돼요.
