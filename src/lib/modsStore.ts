import type { ModListResult, ModMeta } from './modTypes';
// 모드 목록 정보를 모아 두는 곳. 모드 화면(React), 사이드바의 새로고침, 옛 홈 화면 코드(src/lib/playFlow.ts)가 같이 쓴다.
// 서버 모드 목록과 내 mods 폴더를 비교한 결과(result)와, 모드 jar 안에서 읽은 이름·설명·로고(meta)를 한 곳에서 받아 둔다.


// 모드를 받는 동안의 홈 플레이 바 상태 (모드 화면의 알약이 받는 중·진행률을 따라가려고 옛 play.ts가 알려 준다)
export interface DownloadState {
  running: boolean;
  phase: string;
  stage: string;
  progress: number | null;
}

export interface ModsState {
  result: ModListResult | null; // 마지막 목록 결과 (아직 못 받았으면 null)
  meta: Record<string, ModMeta>; // 파일 이름 → jar에서 읽은 정보
  version: number; // 결과나 정보가 바뀔 때마다 올라간다 (result 객체를 그 자리에서 고치므로 바뀐 것을 알리는 용도)
  checkedAt: number; // 마지막으로 확인한 시각
  loading: boolean;
  spinning: boolean; // 직접 "확인"을 눌렀을 때만 새로고침 아이콘을 돌린다
  download: DownloadState;
}

let state: ModsState = {
  result: null,
  meta: {},
  version: 0,
  checkedAt: 0,
  loading: false,
  spinning: false,
  download: { running: false, phase: '', stage: '', progress: null },
};
const listeners = new Set<() => void>();
const resultListeners = new Set<(result: ModListResult) => void>();

function set(patch: Partial<ModsState>) {
  state = { ...state, ...patch };
  listeners.forEach((fn) => fn());
}

export function subscribeMods(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const getMods = () => state;

// 목록 결과가 새로 정해질 때마다 알려 준다 (옛 play.ts가 홈의 플레이 버튼과 사이드바 점을 같은 결과로 맞추려고 듣는다)
export function onModResult(fn: (result: ModListResult) => void) {
  resultListeners.add(fn);
  return () => {
    resultListeners.delete(fn);
  };
}

export function setDownloadState(download: DownloadState) {
  const d = state.download;
  if (d.running === download.running && d.phase === download.phase && d.stage === download.stage && d.progress === download.progress) return;
  set({ download });
}

// 모드 jar에서 읽은 정보를 목록의 모드에 합친다: 내가 적어 둔 이름·설명·제작자가 있으면 그것이 먼저고, 없는 칸만 jar의 값으로 채운다.
function applyModMeta(result: ModListResult | null) {
  if (!result || !result.ok) return;
  for (const mod of [...result.required, ...result.optional]) {
    const meta = state.meta[mod.fileName];
    mod.icon = (meta && meta.icon) || null;
    if (!meta) continue;
    if (mod.name === mod.id && meta.name) mod.name = meta.name;
    if (!mod.description && meta.description) {
      mod.description = meta.description;
      mod.descriptionFromJar = true; // 모드 제작자가 쓴 글이라 영어일 수 있다
    }
    if (!mod.author && meta.authors) mod.author = meta.authors;
    // 라이선스·원본 링크: 서버 목록에 적힌 값이 먼저고, 없으면 jar 안의 값을 쓴다
    if (!mod.license && meta.license) mod.license = meta.license;
    if (!mod.link && meta.url) mod.link = meta.url;
  }
}

// 새 목록 결과를 받아 화면에 알린다 (선택 모드 스위치처럼 줄은 그대로이고 상태만 바뀐 경우에도 같다: React가 같은 줄을 다시 쓴다)
export function commitModResult(result: ModListResult) {
  resultListeners.forEach((fn) => fn(result)); // 홈의 플레이 버튼과 사이드바 점도 같은 결과로 맞춘다
  applyModMeta(result);
  set({ result, checkedAt: Date.now(), version: state.version + 1 });
}

// 파일 이름이 바뀌면 아이콘·이름 정보도 새 이름 쪽으로 옮겨 둔다 (모드를 켜고 끌 때 .disabled가 붙고 떨어진다)
export function renameModMeta(oldFile: string, newFile: string) {
  if (!newFile || newFile === oldFile || !state.meta[oldFile]) return;
  const meta = { ...state.meta, [newFile]: state.meta[oldFile] };
  delete meta[oldFile];
  set({ meta });
}

// 두 모드 정보 묶음이 같은지 (바뀐 것이 없으면 다시 그리지 않으려고 비교한다)
function modMetaEqual(a: Record<string, ModMeta>, b: Record<string, ModMeta>) {
  const keys = Object.keys(a);
  if (keys.length !== Object.keys(b).length) return false;
  return keys.every((key) => {
    const x = a[key];
    const y = b[key];
    return y && x.name === y.name && x.description === y.description && x.authors === y.authors && x.license === y.license && x.url === y.url && x.icon === y.icon && x.version === y.version;
  });
}

// jar 안의 이름·설명·로고를 가져온다. 바뀐 것이 있으면 true. 못 읽어도 모드 화면은 그대로 쓴다 (글자 이름과 기본 아이콘).
async function fetchModMeta() {
  try {
    const meta = await window.launcher.getModMeta();
    const next = meta && typeof meta === 'object' ? meta : {};
    const changed = !modMetaEqual(state.meta, next);
    if (changed) set({ meta: next });
    return changed;
  } catch {
    return false;
  }
}

let loading = false;
export async function loadModList(forceRefresh = false) {
  if (loading) return;
  loading = true;
  // 직접 "확인"을 눌렀을 때만 아이콘을 돌린다 (화면을 열 때 하는 조용한 확인은 돌리지 않는다)
  set({ loading: true, spinning: forceRefresh });
  try {
    // 모드 정보(로고·설명)는 같이 가져온다. 이미 기억해 둔 것이면 금방 오니 잠깐(0.3초)만 기다려서 목록을 한 번에 그리고,
    // 처음이라 오래 걸리면 목록을 먼저 그린 뒤 도착했을 때 조용히 다시 그린다.
    const metaDone = fetchModMeta();
    const list = (await window.launcher.getModList(forceRefresh)) as ModListResult;
    await Promise.race([metaDone, new Promise((resolve) => setTimeout(resolve, 300))]);
    const prev = state.result;
    if (list.ok) applyModMeta(list); // 그려 둔 목록에는 모드 정보(아이콘 등)가 붙어 있으니, 새 목록에도 붙여서 비교한다
    // 화면을 열 때마다 하는 조용한 확인: 목록이 그대로면 다시 그리지 않고 확인 시각만 바꾼다
    if (!forceRefresh && prev && prev.ok && list.ok && JSON.stringify(prev) === JSON.stringify(list)) set({ checkedAt: Date.now() });
    else commitModResult(list);
    metaDone.then((changed) => {
      if (!changed || state.result !== list || !list.ok) return;
      applyModMeta(list);
      set({ version: state.version + 1 });
    });
  } catch {
    commitModResult({ ok: false, error: '모드 목록을 불러오는 중 문제가 생겼어요.', others: [] });
  } finally {
    loading = false;
    set({ loading: false, spinning: false });
  }
}
