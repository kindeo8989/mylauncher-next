// 모드 목록 결과의 모양. Rust(src-tauri/src/mods/local/list.rs의 build·result)가 json!으로 만들어 보내므로, 거기에 맞춰 여기에 적어 둔다.
// 둘 중 하나가 바뀌면 같이 고친다.

// 받아야 하는 상태: installed(최신) / changed(파일이 다름) / update(옛 이름의 파일이 있음) / missing(없음)
export type ModStatus = 'installed' | 'changed' | 'update' | 'missing';
// 다음 게임 시작 때 할 일: download / delete / own-file(직접 넣은 파일) / null(없음)
export type ModPending = 'download' | 'delete' | 'own-file' | null;

// 서버 모드 목록의 모드 한 줄 (필수·선택 모드). 폴더의 모드(local)도 같은 모양으로 맞춰 쓴다 (pages/mods/helpers.tsx의 localMod).
export interface ModRow {
  id: string;
  name: string;
  description: string;
  fileName: string;
  size: number;
  status: ModStatus;
  optional: boolean;
  own: boolean;
  author: string;
  license: string | null;
  link: string | null;
  enabled?: boolean; // 선택 모드(와 폴더 모드)만
  pending?: ModPending; // 선택 모드만
  // 화면에서 붙이는 값 (modsStore의 applyModMeta, localMod)
  icon?: string | null;
  descriptionFromJar?: boolean;
  version?: string;
  local?: boolean;
}

// 선택 리소스팩·셰이더팩 줄
export interface PackRow {
  path: string;
  kind: 'resourcepack' | 'shaderpack';
  name: string;
  fileName: string;
  size: number;
  status: ModStatus;
  enabled: boolean;
  pending: ModPending;
}

// 다음 시작 때 덮어쓸 설정 파일 줄
export interface ConfigRowData {
  path: string;
  name: string;
  size: number;
  protected: boolean;
  differs: boolean;
  pending: 'keep' | 'overwrite';
}

// 서버 모드와 같은 모드인데 파일 이름이 다른, 내가 넣은 파일
export interface DuplicateRow {
  file: string;
  serverMod: string | null;
}

// 서버 모드로 관리하지 않는 인스턴스의 폴더 모드 한 줄
export interface LocalModItem {
  file: string;
  size: number;
  enabled: boolean;
}

// 목록을 가져왔을 때 (ok: true). 서버 모드로 관리하지 않는 인스턴스는 unmanaged이고 required·optional 등이 비어 있다.
export interface ModListOk {
  ok: true;
  pack: string | null;
  version: string | null;
  installedVersion: string | null;
  minecraft: string | null;
  required: ModRow[];
  optional: ModRow[];
  optionalPacks: PackRow[];
  configs: ConfigRowData[];
  others: string[];
  duplicates: DuplicateRow[];
  channel?: string | null;
  previewMissing?: boolean;
  unmanaged?: boolean;
  localMods?: LocalModItem[];
  localError?: string;
  // 파일 하나를 바꾼 명령(mods_set_enabled·mods_delete·mods_move_duplicate)이 덧붙이는 값
  changed?: string; // 바뀐 파일 이름
  deleted?: string; // 지운 파일 이름
  moved?: string; // mods-disabled로 옮긴 파일 이름
  moveError?: string; // 옮기지 못한 이유
}

// 목록을 가져오지 못했을 때
export interface ModListFailed {
  ok: false;
  error: string;
  others?: string[];
  moveError?: string; // mods_move_duplicate가 목록을 못 읽었을 때는 실패 결과에 이유를 덧붙인다
}

export type ModListResult = ModListOk | ModListFailed;

// 모드 jar 안에서 읽은 정보 (mods/local/meta.rs)
export interface ModMeta {
  name?: string;
  description?: string;
  authors?: string;
  license?: string;
  url?: string;
  icon?: string;
  version?: string;
}

// 서버 목록에 없는 폴더의 모드를 화면이 쓰는 모양으로 만든 것 (서버 모드 줄에서 받는 상태·선택 여부·할 일은 없다)
export type LocalModRow = Omit<ModRow, 'status' | 'optional' | 'own' | 'pending'> & { status?: undefined; optional?: undefined; own?: undefined; pending?: undefined; enabled: boolean; local: true };


// 셰이더팩 목록 결과 (mods/local/shaders.rs의 list_result). 서버 모드로 관리하지 않는 인스턴스는 설치된 셰이더 모드(engine)를 보여 준다.
export interface ShaderPack {
  name: string;
  size: number;
  folder: boolean;
  server: boolean; // 서버가 넣어 준 팩인가
}
export interface ShaderData {
  packs: ShaderPack[];
  selected: string | null;
  running: boolean;
  managed: boolean;
  engine: { kind: string; enabled: boolean; files: string[] } | null;
  error?: string;
  added?: string; // 방금 추가한 팩 이름
}
