# 내 서버 열기 (서버 호스팅) 계획

> 참고: GDLauncher Carbon의 Servers(BETA) 화면 — 목록 카드 · New Server 창 · Console/Properties/Players/Settings 칸.
> 이 문서는 **다른 모델이 구현**할 것을 생각해 파일·함수·순서를 자세히 적는다. 코드를 바꾸기 전에 CLAUDE.md를 먼저 읽는다.

## 한 줄 목표
런처 안에서 **내 PC에 마인크래프트 서버를 만들고 켜고 끄고, 콘솔·설정·플레이어를 관리**한다. 친구는 같은 네트워크(또는 사용자가 직접 포트를 연 경우)로 접속한다.

## 하지 않는 것 (1차)
- 방화벽 규칙 자동 추가 (Windows가 처음 켤 때 묻는 창에서 사용자가 허용). ~~포트 열기 자동화(UPnP)~~ → **추가함**(아래 "공유기 포트 자동 열기"). ~~터널(playit)~~ → **추가함**(아래 "어디서나 접속").
- 서버를 런처 밖에서 계속 돌리기(서비스 등록). 런처를 닫으면 서버도 안전하게 끈다.
- ~~플러그인 서버~~ → **추가함**. 1단계: Paper·Purpur·Folia (`game/server/paper.rs`, 로더 버전 = 빌드 번호, 플러그인은 `plugins` 폴더·Modrinth만). 2단계: Spigot·CraftBukkit은 `game/server/buildtools.rs`가 BuildTools(GitHub 릴리스, sha256 확인)를 돌려 PC에서 직접 만든다(처음 5~15분, 만든 jar는 `meta/.mylauncher/buildtools/built`에 캐시, loader_version = 마인크래프트 버전).
- RCON·원격 관리.

---

## 1. 데이터 모양

### 폴더
```
<게임 폴더>/servers/<id>/server.json      런처가 쓰는 정보 (아래)
<게임 폴더>/servers/<id>/…               서버 파일 그대로 (server.jar, libraries, mods, world, server.properties, eula.txt, logs …)
```
- 인스턴스(`instances/`)와 **따로 둔다.** 서버는 meta를 같이 쓰지 않고(서버 jar·라이브러리가 클라이언트와 다름), 칸·설정도 다르다.
- id 규칙·만들기·이름 바꾸기·지우기(휴지통 `system::move_dir_to_trash_warn`)는 `game/instance.rs`의 방식을 그대로 따른다. 최대 개수 50.
- `layout_upgrade.rs`는 건드리지 않는다(새 폴더라 옮길 것이 없다).

### server.json (Rust `game/server/model.rs`의 `ServerInfo`, camelCase)
| 키 | 뜻 |
|---|---|
| id, name | 폴더 이름, 보이는 이름 |
| mcVersion, loader, loaderVersion | 버전 (loader는 `instance::LOADERS`) |
| port | 기본 25565. 만들 때 이미 쓰는 포트면 다음 빈 번호를 제안 |
| maxRam, minRam | MB. 기본 2048 / 1024 (`settings::normalize`의 범위 규칙을 같이 씀) |
| jvmArgs, javaPath | 비면 전체 설정을 따른다. 검사는 인스턴스 Overrides와 같은 규칙 |
| autoRestart | 비정상 종료 시 다시 켜기(1차는 최대 3번/10분) |
| eulaAccepted | 사용자가 **처음 시작할 때 뜨는 EULA 창**에서 직접 동의했을 때만 true (3장·5장). 만들 때는 false |
| installed | 설치를 끝까지 마쳤는지. false면 시작 전에 설치부터 |
| launch | 설치가 정한 실행 방법 `{ kind: "jar", jar } \| { kind: "args", argsFile }` (아래 2장) |
| fromInstance, pack | (2차) 어느 인스턴스·모드팩에서 만들었는지 |
| created, lastStarted, playTime, icon | 목록 표시용 |

화면 쪽 모양은 `src/pages/servers/types.ts`에 같은 이름으로 적는다(`any` 금지, CLAUDE.md 규칙).

---

## 2. 설치 (Rust `game/server/install.rs`)
`server_install(id)` 하나가 로더에 따라 아래 중 하나를 하고 `launch`·`installed`를 적는다.
Java는 클라이언트와 같은 `java::ensure_java`를 쓴다(버전 정보 `javaVersion.component` 기준, `install::ensure_version_json` 재사용).

| 로더 | 방법 | 결과 `launch` |
|---|---|---|
| vanilla | 버전 json의 `downloads.server.url`·`sha1`로 `server.jar` 받기 (지문 확인). 서버 jar가 없는 아주 옛 버전은 목록에서 뺀다 | jar `server.jar` |
| fabric | `https://meta.fabricmc.net/v2/versions/loader/{mc}/{loader}/{installer}/server/jar` → `fabric-server-launch.jar`. installer 버전은 `/v2/versions/installer`의 stable 첫 값. 지문이 없으므로 **크기·zip 열림·Main-Class 확인**만 | jar `fabric-server-launch.jar` |
| quilt | quilt-installer jar(maven.quiltmc.org, `.sha1` 확인)로 `java -jar installer install server {mc} {loader} --download-server --install-dir=<폴더>` | jar `quilt-server-launch.jar` |
| forge / neoforge | 클라이언트와 같은 설치 프로그램(`install::installer_url`, `.sha1` 확인)을 `--installServer <폴더>`로 실행. 퍼센트는 `InstallSteps` 재사용 | 1.17+: `libraries/net/minecraftforge/forge/<v>/win_args.txt`(NeoForge는 `net/neoforged/neoforge/<v>/`) → args. 그 이전: 폴더의 `forge-*-universal.jar`/`forge-*.jar` → jar |

- 설치 프로그램이 만든 `run.bat`·`user_jvm_args.txt`는 **쓰지 않는다**(배치 파일 실행 안 함). 인자 파일만 읽어 우리가 명령을 만든다.
- 받기 주소 허용 목록에 `piston-data.mojang.com`(vanilla server.jar), `meta.fabricmc.net`(이미 있음)을 확인·추가. 경로는 서버 폴더 밖으로 못 나간다.
- 진행률 단계 이름("서버 파일 받는 중", "모드 로더 설치 중")은 Rust와 화면 두 곳에 둔다(CLAUDE.md 규칙).
- 아주 옛 Forge(1.12.2 초기 이하)는 클라이언트처럼 "아직 지원하지 않음".

---

## 3. 실행·멈춤·콘솔 (Rust `game/server/run.rs`)

### 상태
- 게임 상태(`game/mod.rs`의 `GameState`)와 **따로 둔다.** 서버를 켠 채로 게임을 켜서 내 서버에 들어갈 수 있어야 한다. `begin_task`도 쓰지 않는다.
- 서버 **여러 개를 동시에** 켤 수 있다. `static RUNNING: Mutex<HashMap<String, RunningServer>>`(id → 켜진 서버).
  - 같은 포트를 쓰는 서버가 이미 켜져 있으면 시작을 거부한다("포트 25565를 'RLCraft'가 쓰고 있어요").
  - 동시 실행 경고는 화면이 띄운다(5장 "여러 개 켜기 경고 창"). Rust는 `server_running_summary()`로 켜진 서버 목록·설정한 maxRam 합과 PC 전체 메모리(`GlobalMemoryStatusEx`)를 알려 준다.
- `RunningServer { id, child, stdin, started, state: Starting|Running|Stopping, players: Vec<String>, log: VecDeque<String>(최대 5000줄) }`.

### 명령 (모두 id를 받는다)
| 명령 | 하는 일 |
|---|---|
| `server_list()` / `server_get(id)` | 목록·정보 + 지금 상태 |
| `server_create(name, mcVersion, loader, loaderVersion, port)` | 폴더·server.json만 만든다. 설치는 시작할 때 또는 바로 `server_install` |
| `server_install(id)` | 2장 |
| `server_accept_eula(id)` | 화면의 EULA 창에서 [동의하고 시작]을 눌렀을 때만 부른다. server.json `eulaAccepted=true` + `eula.txt`에 `eula=true` |
| `server_running_summary()` | 켜진 서버 목록(id·이름·포트·maxRam)과 PC 전체 메모리 |
| `server_start(id)` | `eulaAccepted`가 false면 `{ ok:false, reason:"eula" }`로 거부(화면이 EULA 창을 띄움) → 같은 포트의 서버가 켜져 있으면 `reason:"port"`로 거부 → 설치 안 됐으면 설치 → `eula.txt` 확인 → `server.properties`의 `server-port`를 server.json과 맞춤 → 포트가 이미 쓰이면 거부 → `java -Xmx -Xms [jvmArgs] (-jar X \| @argsFile) nogui`, 작업 폴더 = 서버 폴더, 창 숨김(CREATE_NO_WINDOW) |
| `server_stop(id)` | stdin에 `stop` → 60초 기다림 → 그래도 살아 있으면 kill |
| `server_kill(id)` | 바로 끄기(화면에서 한 번 더 묻는다) |
| `server_command(id, text)` | stdin에 한 줄. 줄바꿈 제거, 길이 256자 제한 |
| `server_log(id)` | 버퍼에 있는 줄(화면을 다시 열었을 때) |
| `server_rename` · `server_delete`(꺼져 있을 때만, 휴지통) · `server_open_folder` | 관리. 목록의 [선택]으로 여러 개를 골라 지우는 것은 새 명령 없이 화면이 `server_delete`를 하나씩 차례로 부르고 끝에 목록을 한 번만 새로 받는다(`lib/useMultiPick.ts`를 인스턴스 목록과 같이 씀, 켜져 있거나 받는 중인 서버는 못 고름) |

### 이벤트
- `server:log` `{ id, line }` — 한 줄씩(화면은 100ms씩 모아서 그림).
- `server:state` `{ id, state, players }`.
- 줄 읽기로 상태 알기: `Done (` → Running, `joined the game` / `left the game` → 플레이어 목록, `Stopping the server` → Stopping. (정규식은 시험 만들기)
- 로그에 비밀 글자는 없지만, 문제 보고에 서버 로그를 넣지는 않는다.

### 런처를 닫을 때
- 서버가 켜져 있으면 "켜진 서버 N개를 끄고 닫을까요?" → **켜진 서버 모두** `server_stop`(동시에) 후 닫기. 트레이로 숨기기 설정이면 숨기기만.
- 런처 업데이트 설치 전에도 서버를 먼저 끈다(`update/`에서 설치 직전 확인).

### 자원 표시(Metrics, 1차는 간단히)
- 메모리·CPU: `windows-sys`의 `GetProcessMemoryInfo`·`GetProcessTimes`로 2초마다(켜져 있을 때·화면이 보는 서버만). 새 크레이트를 넣지 않는다.
- 플레이어 수(위에서 센 것), 켜진 시간.

---

## 4. 서버 설정 파일

### server.properties (`game/server/props.rs`)
- 읽기: `key=value` 줄, `#` 주석과 순서를 **그대로 남기고** 바꾼 줄만 고친다. 이스케이프(`\:` 등)는 Java Properties 규칙.
- 화면에 보일 키와 한국어 이름·설명·종류(선택/스위치/숫자/글자)는 화면 `src/pages/servers/propsSchema.ts` 한 곳에 둔다. 묶음:
  게임(difficulty, gamemode, force-gamemode, hardcore, pvp, spawn-protection, allow-flight) · 월드(level-name, level-seed, level-type, generate-structures, view-distance, simulation-distance) · 접속(max-players, online-mode, white-list, enforce-whitelist, motd) · 기타(enable-command-block, spawn-monsters 등).
- 목록에 없는 키는 "고급"에 원래 글자 그대로 보여 고칠 수 있게.
- `server-port`는 여기서 못 고치고 서버 설정의 포트로만(둘이 어긋나지 않게).
- 켜져 있을 때 바꾸면 저장은 하되 "다시 켜야 적용됩니다" 안내.
- `online-mode=false`로 바꿀 때 경고(정품 확인을 끄면 누구나 다른 이름으로 들어올 수 있음).

### 플레이어 (`game/server/players.rs`)
- 칸 4개: 화이트리스트 `whitelist.json` · 관리자 `ops.json` · 차단 `banned-players.json` · 차단 IP `banned-ips.json`.
- **켜져 있을 때는 명령으로**(`whitelist add 이름`, `op`, `ban`, `ban-ip`, `pardon` …): 서버가 파일을 덮어쓰기 때문. 명령 후 1초 뒤 파일을 다시 읽어 보인다.
- **꺼져 있을 때는 파일을 직접** 고친다. UUID는 `https://api.mojang.com/users/profiles/minecraft/<이름>`로 찾는다(허용 주소 추가, 이름 검사 `^[A-Za-z0-9_]{3,16}$`). online-mode=false면 오프라인 UUID(`OfflinePlayer:<이름>`의 MD5 v3)를 쓴다.
- IP 칸은 IPv4/IPv6 형식 검사.

---

## 5. 화면

### 들어가는 곳 (정함: 위쪽 메뉴 줄)
- **위쪽 메뉴 줄에 "서버"를 "인스턴스" 바로 오른쪽에 넣는다**: 홈 · 인스턴스 · **서버** · 모드팩 찾기 · 소식.
  - `src/layout/TopBar.tsx`의 메뉴 목록(`{ page: 'instances', label: '인스턴스' }` 다음 줄)에 `{ page: 'servers', label: '서버' }`.
  - `src/app/pages.ts`의 `PAGES`에 `'servers'`를 `'instances'` 다음에 넣고, 화면을 그리는 곳(App)에 `pages/ServersPage.tsx` 연결.
  - 켜진 서버가 있으면 메뉴 글자 옆에 작은 초록 점(알림 빨강 `--notice`가 아님, 상태 표시용 색 변수를 `theme.css`에 추가). 뒤로/앞으로·F5·켜진 메뉴 다시 누르기(`mylauncher:back`) 규칙은 다른 화면과 같다.
- 화면 틀은 인스턴스 화면과 같은 모양(왼쪽 이름 목록 + 오른쪽 칸)으로 만들고, 목록·칸 부품은 가능한 한 다시 쓴다.
- `playFlow.openServers(id?, tab?)` → `mylauncher:servers` 이벤트(`{ id, tab }`). 빠른 찾기(Ctrl+K)에도 서버 이름을 넣는다.

### 서버 목록 (왼쪽)
- 줄: 아이콘 · 이름 · `1.20.1 · Fabric · :25565` · 상태 점(꺼짐/켜는 중/켜짐(사람 수)). 켜진 서버가 맨 위.
- 맨 아래 [+ 새 서버].
- 서버가 하나도 없으면 오른쪽에 빈 화면 안내 + [새 서버 만들기].

### 새 서버 창 (`src/pages/servers/CreateServerDialog.tsx`)
GD의 New Server 창과 같은 순서: 이름 · 종류(바닐라/Forge/NeoForge/Fabric/Quilt 5개 버튼) · 게임 버전(기존 `VersionPicker` 재사용) · 로더 버전(기존 목록, 기본 추천값) · 포트(기본 25565, 쓰는 중이면 빨간 글) · 메모리(`RamSlider`).
- EULA는 이 창에서 묻지 않는다. **처음 [시작]을 누를 때** 따로 창으로 묻는다(아래 EULA 창).
- [만들기] → 만들고 바로 설치 시작, 오른쪽에 설치 진행(`InstallPane` 모양 재사용).

### EULA 창 (`src/pages/servers/EulaDialog.tsx`) — 처음 시작할 때
GD의 "Accept Minecraft EULA" 창과 같은 모양. `eulaAccepted`가 false인 서버에서 [시작]을 누르면(목록의 바로 시작, 머리의 [시작], [접속하기] 모두) 먼저 이 창을 띄운다.
- 제목 "Minecraft EULA 동의" + 닫기 ×.
- 강조 줄(아이콘 + 경고색 변수, 주황은 쓰지 않음) "Minecraft EULA 동의가 필요해요".
- 설명: "서버를 시작하려면 Minecraft 최종 사용자 사용권 계약(EULA)에 동의해야 해요. 동의하면 Mojang의 EULA를 읽고 동의한 것으로 봐요."
- 링크 [EULA 전체 읽기] → https://aka.ms/MinecraftEULA (`packs_open_link` 허용 목록과 LINK_HOSTS에 추가, 런처 밖 브라우저로 연다).
- 체크칸 "Minecraft EULA를 읽었고 동의합니다" — 기본 꺼짐.
- 버튼: [취소](왼쪽) · [동의하고 시작](오른쪽, 체크 전에는 잠김). 누르면 `server_accept_eula(id)` → 이어서 `server_start(id)`.
- [취소]·×·Esc면 아무것도 쓰지 않는다(eula.txt를 만들지 않음). 한 번 동의한 서버는 다시 묻지 않는다.
- 다른 곳에서 가져온 서버 폴더에 이미 `eula=true`가 있어도, 런처에서 처음 시작할 때는 이 창으로 한 번 묻는다.

### 여러 개 켜기 경고 창 (`src/pages/servers/MultiRunDialog.tsx`)
이미 켜진 서버가 1개 이상일 때 다른 서버를 [시작]하면 띄운다 (EULA 창보다 먼저. 순서: 경고 → EULA → 시작).
- 제목 "서버 여러 개 켜기".
- 내용: "이미 켜진 서버가 N개 있어요: 이름1, 이름2. 하나 더 켜면 PC가 느려지거나 게임이 끊길 수 있어요."
  + 메모리 줄: "서버들이 쓸 메모리 합 X GB / 이 PC 메모리 Y GB" (`server_running_summary`). 합이 PC 메모리의 70%를 넘으면 빨간 글로 "메모리가 모자랄 수 있어요".
- 포트가 겹치면 이 창 대신 "포트가 겹쳐요" 안내(시작 불가, [서버 설정에서 포트 바꾸기]).
- 버튼: [취소] · [그래도 켜기]. "다시 묻지 않기"는 두지 않는다(매번 묻는다).
- 위쪽 메뉴 "서버"의 초록 점 옆에 켜진 수(2개 이상일 때만 숫자)를 보인다.

### 서버 칸 (오른쪽, `src/pages/servers/ServerPane.tsx`)
머리: 사진(기본 사진 `lib/photos.ts`) · 이름 · `버전 · 로더 · 포트` · 상태 알약 · 오른쪽에 **[시작]**(켜져 있으면 [멈추기], ⋯에 [강제 종료]·[다시 시작]) · [접속하기](아래) · ⋯ 메뉴(이름 바꾸기·폴더 열기·지우기).
칸 줄: **콘솔 · 설정(server.properties) · 플레이어 · 서버 설정**. (2차: 모드 · 월드)

1. **콘솔**: 검은 판에 로그(고정폭, 아래로 따라감, 위로 올리면 멈춤, 찾기 칸, 경고/오류 줄 색). 아래 명령 입력줄(꺼져 있으면 잠김, ↑↓로 이전 명령). 오른쪽에 자원 판(메모리·CPU·사람 수·켜진 시간, 꺼져 있으면 "서버를 켜면 보입니다").
   - 처음 켰을 때 한 번 안내: "윈도우 방화벽 창이 뜨면 '개인 네트워크'를 허용하세요".
2. **설정**: 찾기 칸 + 묶음별 줄(`settingsParts.tsx`의 `Sec`·`Row` 재사용, 바꾸면 바로 저장 + `showToast`). 
3. **플레이어**: 작은 칸 4개 + 이름 입력 + [추가], 목록 줄 끝에 휴지통. "화이트리스트 켜기" 스위치를 위에 같이(white-list 키).
4. **서버 설정**: 이름 · 포트 · 메모리 최대/최소 · Java · JVM 인자(접기) · 자동 다시 켜기 · 관리([다시 설치] = 서버 파일만 다시 받기, 월드 그대로 · [지우기]).
   - "친구가 들어오려면" 안내 상자: 내 PC의 내부 IP(같은 와이파이 친구용, `내부IP:포트`) 복사 버튼.
   - **공유기 포트 자동 열기(UPnP)** `game/server/upnp.rs`: 서버 설정 `upnp`(기본 꺼짐, 사용자가 켠 서버만). 서버 프로세스가 뜨면 공유기를 찾아(6초) TCP 포트를 이 PC로 연다(기간 1시간, 켜 있는 동안 20분마다 다시 열기, 기간을 받지 않는 공유기는 기간 없이). 외부 주소는 공유기에게만 묻는다(밖의 서비스 호출 X). 사설·CGNAT(100.64/10) 주소면 "밖에서 닿지 않음"으로 알린다. 서버가 꺼질 때·설정에서 끌 때·런처를 닫을 때(`stop_all`) 닫는다. 결과는 이벤트 `server:upnp {id,status}`와 `server_list`의 `upnpStatus`(`types.ts`의 `UpnpStatus`와 같이 고친다). 화면에 "누구나 들어올 수 있으니 화이트리스트" 안내. 실제 공유기 시험: `cargo test live_upnp -- --ignored --nocapture`(찾기만, 포트는 안 연다).
   - **어디서나 접속(playit.gg 터널)** `game/server/playit.rs`: 서버 설정 `playit`(기본 꺼짐). playit 공식 프로그램 v2.1.0(BSD-2) `playitd`·`playit` CLI의 서명판 exe를 GitHub 릴리스에서 받아 sha256·크기 확인(값은 코드에 고정, 버전 올리면 같이 바꿈) → `<데이터>/playit/bin/<버전>`(옮길 수 있는 게임 폴더에 두지 않고, 파일을 잡은 채 지문을 확인해 켠다. 한 서버만 playit을 끄면 그 포트의 터널을 `/tunnels/enable`로 꺼 두고, 열 때 다시 켠다). 설치·서비스 등록은 하지 않고 런처 전용으로 켠다(`--secret`, 통신 이름 `\.\pipe\mylauncher-playit`, 로그 `<데이터>/playit/playitd.log`).
     연결: [playit 연결하기] → CLI `claim generate`(16진 10글자) → 런처가 만든 `https://playit.gg/claim/<코드>`를 브라우저로 → CLI `claim exchange --wait 600`의 마지막 열쇠 줄 → DPAPI로 잠가 `<데이터>/playit/secret.bin`(열쇠는 로그·화면·이벤트에 넣지 않음). 끊기는 이 파일만 바로 지운다(비밀이라 휴지통 X).
     켜기: 서버 프로세스가 뜨면 playitd 하나를 켜고(여러 서버가 같이 씀), `api.playit.gg`(`Authorization: Agent-Key <열쇠>`)의 `/v1/agents/rundata`에서 이 포트(127.0.0.1)의 `minecraft-java` 터널을 찾고 없으면 `/tunnels/create`(이름 `MyLauncher <포트>`). `display_address`가 친구 주소(SRV 레코드로 포트가 붙는다). 이메일 미인증 계정은 막힌다. playit을 쓰는 서버가 모두 꺼지면 playitd도 끈다. 터널은 계정에 남겨 다음에도 같은 주소. 이벤트 `server:playit {id,status}`·`server:playit-link {linked,linking,error}`, `server_list`의 `playitStatus`.
     실제 시험: `MYLAUNCHER_USER_DATA=임시폴더 PLAYIT_TEST_KEY=열쇠파일 cargo test live_playit -- --ignored --nocapture`.

### [접속하기] (우리 런처만의 장점)
- 서버가 켜져 있을 때, 같은 버전·로더의 인스턴스를 골라(없으면 만들기 제안) `localhost:포트`로 자동 접속해 게임을 켠다. 기존 자동 접속(`game/autoconnect.rs`, 1.20+)과 `game_start`를 재사용. 1.20 미만이면 "멀티플레이에서 localhost로 들어가세요" 안내.

### 모양 규칙
CLAUDE.md의 화면 규칙을 따른다: 색은 `theme.css` 변수만, 글자 크기 12·13·14·16·20·24·32·34, 굵기 600 이하, 4px 눈금, 켜기 버튼만 주황, 유리 효과 금지. CSS는 `styles/css/servers.css`를 새로 만들어 `main.tsx`에서 `shell/*.css` 앞에 불러온다.

---

## 5-2. 모드팩 찾기에서 [서버 받기] (GD의 Download Server)

**목표**: 모드팩 찾기 화면에서 서버로 쓸 수 있는 모드팩 줄에 서버 버튼이 보이고, 누르면 **바로 서버 목록에 추가되고 받기가 시작**된다. 화면은 찾기에 그대로 머문다.

### 어떤 모드팩에 버튼을 보이나 (Rust 검색 결과에 `server: bool` 추가)
| 받을 곳 | "서버로 쓸 수 있음" 판단 | 받는 것 |
|---|---|---|
| CurseForge | 검색 결과 `latestFiles[]` 중 `serverPackFileId`가 있는 파일이 하나라도 있으면 true (`packs/curseforge.rs`의 `search`에서 계산) | 만든 사람이 올린 **서버팩 zip** (`/mods/{modId}/files/{serverPackFileId}`) |
| Modrinth | 검색 결과의 `server_side`가 `"unsupported"`가 아니면 true (`packs/modrinth.rs`의 `search` hit에 추가) | 보통 .mrpack을 받아 **서버용 파일만** 고른다 |
| FTB | 1차는 false (버튼 없음). FTB API의 `serveronly/clientonly` 표시로 나중에 | — |

- 화면의 결과 모양 `Found`(`pages/instances/types.ts`)에 `server?: boolean` 추가. Rust와 같이 고친다.
- 받을 곳 "모두"로 섞을 때도 그대로 붙는다(`useFindSearch.ts`).

### 버튼 위치 (보내 주신 2번 사진처럼)
1. **찾기 목록 줄**: 마우스를 올리면 나오는 `fr-acts`(`pages/find/list.tsx`)의 [설치] · [버전 고르기] 옆에 **서버 아이콘 버튼 `fr-srv`** (title·툴팁 "서버 받기", aria-label `"{제목} 서버 받기"`). `h.server`가 true일 때만. 카드 보기에도 같이.
   - `ResultsProps`에 `onServer?: (h) => void`, `server?: (h) => RowGet`을 더한다. 받기 화면(`ContentMarket`)은 이 둘을 주지 않으므로 버튼이 안 보인다.
2. **모드팩 상세**(`find/PackDetail.tsx`) 머리의 [설치] 오른쪽에 같은 모양 버튼(GD처럼 붙은 버튼 한 묶음: [⬇ 설치 | 서버 아이콘]).
3. **상세의 버전 칸**: 버전 줄마다 [서버] 작은 버튼. CurseForge는 그 파일에 `serverPackFileId`가 있을 때만, Modrinth는 모든 버전.

버튼 상태(`RowGet`과 같은 방식): 기본 "서버 받기" → 누르면 "서버 받는 중"(busy, 마우스를 치워도 보임) → 끝나면 "서버 있음"(누르면 서버 화면으로 이동). 같은 모드팩의 서버가 이미 있어도 하나 더 만들 수는 있다(이름 뒤에 " (2)").

### 누르면 일어나는 일
1. 화면 `playFlow.serverPackStart(h, versionId?)` → Rust `packs_server_install(provider, projectId, versionId?, title, icon)`.
2. Rust는 **먼저 서버 항목을 만든다**(`servers/<id>/server.json`, `installed: false`, `pack` 정보, 이름=모드팩 제목, 포트=비어 있는 다음 번호(25565부터), 메모리=모드팩 권장값 또는 4096MB) → `{ ok: true, id }`를 바로 돌려준다. 그 뒤 받기는 뒤에서.
3. 화면은 토스트 "'{제목}' 서버를 받고 있어요" + [서버에서 보기](`playFlow.openServers(id)`). 위쪽 메뉴 "서버"와 ↓ 받기 버튼(`TasksButton`)에 진행이 보인다. 서버 화면의 그 서버 줄에도 진행 막대.
4. 버전 고르기: versionId가 없으면 찾기 필터(마인크래프트 버전·로더)에 맞는 **가장 새 정식 버전 중 서버팩이 있는 것**(CurseForge) / 가장 새 정식 버전(Modrinth).
5. 끝나면 `installed: true`, 토스트 "서버 준비 완료 · [서버에서 보기]". 처음 [시작]할 때 EULA 창은 그대로 뜬다(받기가 대신 동의하지 않는다).
6. 실패·취소: 서버 줄에 "받기 실패 · [다시 시도] [지우기]". 만들다 만 파일은 지우고 server.json만 남긴다.

### 받기 방법 (Rust `packs/server_pack.rs`, 새 파일)
**CurseForge 서버팩 zip**
- 주소는 API가 준 `downloadUrl`만(edge.forgecdn.net 등 기존 허용 목록). 주소가 없으면(만든 사람이 외부 받기를 막음) 기존 `packs/blocked.rs` 순서를 따르되, 끝내 못 받으면 "Modrinth 방식(아래)처럼 클라이언트 모드팩에서 서버 만들기"로 넘어갈지 묻지 않고 **실패로 보여 준다**(1차).
- 지문: API의 `hashes`(sha1)로 확인. 크기 제한 4GB, 파일 수 제한 `MAX_FILES`.
- 풀기: 모든 경로를 `safe_rel`로 검사(폴더 밖 금지). zip 안이 폴더 하나로 감싸져 있으면(`Pack-1.0/…`) 그 안을 뿌리로 본다.
- **스크립트는 실행하지 않는다**: `*.bat`·`*.sh`·`*.ps1`·`*.cmd`는 풀기는 하되 쓰지 않는다. `user_jvm_args.txt`·`variables.txt`의 메모리 값은 읽기만 해서 권장 메모리로 쓴다(그 밖의 인자는 무시).
- 모드 로더: 클라이언트 파일 정보(`gameVersions`)로 mc·loader·loaderVersion을 알고, zip 안에 이미 서버 jar·`libraries`가 있어도 **우리 방식(2장)으로 서버 로더를 다시 설치**한다(지문 확인된 것만 쓰기 위해). 이미 있는 mods·config·world는 덮어쓰지 않는다.
- zip 안에 mods 폴더가 없고 "시작할 때 받는" 방식(ServerStarter 등 설정 파일만 있음)이면 실패로 보이고 안내: "이 서버팩은 직접 받는 방식이라 지원하지 않아요".

**Modrinth .mrpack**
- 지금 모드팩 설치(`modrinth.rs`의 plan)와 같지만 반대로 고른다: `env.server == "unsupported"`인 파일은 **빼고**, 나머지(서버 필수·선택)는 받는다. `env`가 없으면 받는다.
- 덮어쓰기 폴더는 `overrides/` + `server-overrides/` (`client-overrides/`는 쓰지 않는다).
- 그 뒤 2장 방식으로 서버 로더 설치. 받는 주소·지문 규칙은 지금 모드팩과 같다.
- plan 함수에 `side: Client | Server` 인자를 더해 한 곳에서 고른다(코드 복사 금지). 기존 클라이언트 시험이 그대로 통과해야 한다.

**공통**
- 받기는 게임 작업(`begin_task`)을 쓰지 않는다 → 서버를 받는 중에도 게임을 할 수 있다. 서버 받기끼리는 한 번에 하나씩 줄 세운다(`server_tasks` 줄).
- 진행 단계 이름 "서버팩 받는 중"·"서버 파일 푸는 중"은 Rust와 `playFlow.ts` 두 곳.
- 받은 모드팩 정보는 server.json `pack: { provider, projectId, versionId, versionName, title, serverFileId }`에 적는다(나중에 서버팩 업데이트용, 1차는 업데이트 없음).
- 모드팩이 넣은 파일 목록은 서버 폴더의 `.mylauncher-pack.json`에(인스턴스와 같은 모양).

---

## 6. 단계 (한 단계씩 끝내고 확인받기)

### 1단계 — 바닐라·Fabric 서버 (뼈대)
1. Rust `game/server/{mod,model,install,run,props,players}.rs`, `main.rs`에 명령 등록.
2. 바닐라·Fabric 설치, 시작·멈춤·콘솔·명령·상태 이벤트, 여러 개 동시 실행(포트 겹침 거부), 닫을 때 모두 끄기.
3. 화면: 위쪽 메뉴 "서버"(인스턴스 오른쪽) + `ServersPage`, 목록, 새 서버 창, EULA 창, 여러 개 켜기 경고 창, 콘솔 칸, 서버 설정 칸.
4. 시험: 아래 7장.
5. **여기서 멈춘다.** 확인한 것·못 한 것을 나눠 보고하고, 사용자가 직접 써 보고 괜찮다고 한 뒤에 2단계로 간다.

### 2단계 — 설정·플레이어·Forge/NeoForge/Quilt
1. server.properties 칸, 플레이어 칸(켜짐=명령 / 꺼짐=파일).
2. Forge·NeoForge(`--installServer` + args 파일), Quilt 설치.
3. 자원 표시, 자동 다시 켜기, [접속하기].

### 3단계 — 모드·모드팩 서버
1. 서버의 모드 칸: 기존 `ContentView`·`ContentMarket` 재사용(서버 폴더 기준). Modrinth의 `server_side == unsupported`인 모드는 숨김.
2. "이 인스턴스로 서버 만들기"(인스턴스 ⋯ 메뉴): 같은 버전·로더로 서버를 만들고 mods를 복사하되, 클라이언트 전용 모드(Modrinth 지문 조회의 `server_side: unsupported`)는 빼고 목록을 보여 고르게 함.
3. 모드팩 찾기의 [서버 받기] — **5-2장 전체** (검색 결과 `server` 표시, 목록·상세·버전 칸 버튼, 누르면 서버 목록에 바로 추가 + 뒤에서 받기, CurseForge 서버팩 zip / Modrinth .mrpack 서버 파일). FTB는 나중.
   - Forge·NeoForge 서버 설치(2단계)가 끝나야 대부분의 모드팩이 동작하므로 2단계 뒤에 한다.
4. 월드 칸(백업·지우기, `instance_files.rs` 방식 재사용).

---

## 7. 시험

### Rust 시험 (`cargo test`)
- server.properties: 주석·순서 보존, 이스케이프, 없는 키 추가.
- 로그 줄 → 상태(Done, joined/left, Stopping) 정규식.
- 오프라인 UUID 계산(알려진 값과 비교), 플레이어 이름·IP 검사.
- 포트 검사(1024~65535), 명령 글자 정리(줄바꿈 제거·길이).
- Forge args 파일 위치 찾기, 경로가 서버 폴더 밖으로 못 나감.
- 서버 id 규칙·지우기(꺼져 있을 때만).
- 서버팩: 검색 결과 `server` 계산(CurseForge `serverPackFileId`, Modrinth `server_side`), mrpack 서버 쪽 고르기(`env.server` unsupported 빠짐, `server-overrides` 사용, `client-overrides` 안 씀), zip 감싼 폴더 벗기기, `../` 경로 거부, 스크립트 파일 미사용, 기존 클라이언트 mrpack 시험 그대로 통과.

### 실제 확인 (`MYLAUNCHER_USER_DATA=임시폴더`)
- 바닐라 최신 버전 서버 만들기 → 켜기 → "Done" → 콘솔에 `say hi` → 같은 PC의 게임으로 `localhost` 접속 → 멈추기.
- Fabric 1.20.1 같은 흐름.
- 런처를 서버 켠 채로 닫기 → 서버가 정상 종료(월드 저장 로그)되는지.
- 포트 겹침(서버 두 개 같은 포트) 거부.
- 서로 다른 포트 서버 두 개 → 두 번째 [시작]에서 경고 창 → [그래도 켜기] → 둘 다 "Done" → 런처 닫기로 둘 다 정상 종료.
- 새 서버 첫 [시작] → EULA 창 → 체크 전 [동의하고 시작] 잠김 → [취소]면 eula.txt가 생기지 않음 → 동의하면 켜지고, 두 번째부터는 창이 안 뜸.
- 모드팩 찾기에서 CurseForge 서버팩 있는 모드팩(예: RLCraft) 줄에 서버 버튼 → 누르면 서버 화면 목록에 바로 생기고 진행 → 끝나면 [시작] → EULA 창 → "Done" → 게임으로 접속.
- Modrinth 모드팩(`server_side`가 required/optional인 것. Fabulously Optimized 같은 클라이언트 전용 팩은 버튼이 없어야 한다) 같은 흐름. 클라이언트 전용 모드가 mods에 없어야 한다.
- 서버팩 받는 중에 게임 플레이가 막히지 않는지.
- 실제 서버 확인 시험(평소 건너뜀): `live_server_` — vanilla server.jar 주소·Fabric server jar 주소가 살아 있는지, CurseForge 검색 결과에 `serverPackFileId`가 오는지.

---

## 8. 정할 것 (사용자에게 확인)
1. ~~들어가는 곳~~ → **정함: 위쪽 메뉴 줄, "인스턴스" 오른쪽에 "서버"** (5장).
2. ~~동시 실행~~ → **정함: 여러 개 동시에 켤 수 있고, 이미 켜진 서버가 있을 때 하나 더 켜면 경고 창** (5장).
   ~~EULA~~ → **정함: 처음 만들고 [시작]할 때 EULA 창으로 동의** (5장).
3. ~~1단계 로더 범위~~ → **정함: 1단계는 바닐라·Fabric만.** 1단계를 실제로 켜 보고 잘 동작하는지 사용자가 확인한 뒤에 2단계(Forge·NeoForge·Quilt 등)를 시작한다.

## 주의 (구현하는 모델에게)
- 기존 이름·식별자·데이터 폴더·서명은 건드리지 않는다. 커밋·버전 변경은 허락 전에 하지 않는다.
- 런처가 대신 EULA에 동의하지 않는다(`eula=true`는 EULA 창에서 사용자가 체크하고 [동의하고 시작]을 눌렀을 때만).
- `run.bat` 같은 배치 파일·설치 프로그램이 만든 스크립트를 실행하지 않는다. 명령은 우리가 만든다.
- 사용자가 적은 JVM 인자는 인스턴스와 같은 검사(`settings::normalize`)를 거친다.
- 실제로 켜 보지 않은 것은 완료라고 보고하지 않는다.
