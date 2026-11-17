// 인스턴스 화면에서 같이 쓰는 자료 모양(Rust가 돌려주는 값)과 작은 상수·도우미.

export type Loader = 'vanilla' | 'forge' | 'neoforge' | 'fabric' | 'quilt';

export const LOADERS: { id: Loader; label: string }[] = [
  { id: 'vanilla', label: '바닐라' },
  { id: 'forge', label: 'Forge' },
  { id: 'neoforge', label: 'NeoForge' },
  { id: 'fabric', label: 'Fabric' },
  { id: 'quilt', label: 'Quilt' },
];

export const loaderLabel = (id: string) => LOADERS.find((l) => l.id === id)?.label ?? id;

export interface PackSource {
  provider: string;
  projectId: string;
  versionId: string;
  versionName: string;
  title: string;
}

export interface Instance {
  id: string;
  name: string;
  mcVersion: string;
  loader: Loader;
  loaderVersion: string;
  managed: string | null;
  source: PackSource | null;
  icon: string | null;
  installed: boolean;
  locked: boolean;
  manualCount: number;
}

export interface ListResult {
  ok: boolean;
  error?: string;
  active?: string;
  instances?: Instance[];
  created?: string;
}

export interface McVersion {
  id: string;
  type: string;
}

export interface LoaderVersion {
  version: string;
  recommended: boolean;
}

export interface Hit {
  id: string;
  title: string;
  description: string;
  icon: string | null;
  downloads: number;
  author: string | null;
}

export interface PackVersion {
  id: string;
  name: string;
  number: string;
  mc: string[];
  loaders: string[];
  date: string;
}

export interface Manual {
  name: string;
  folder: string;
  url: string | null;
}

export interface PackState {
  state: 'running' | 'done' | 'error';
  error?: string;
  result?: { instanceId: string; name: string; manual: Manual[]; gameNote?: string | null };
  // 받는 중: 어느 인스턴스인지(아직 만들기 전이면 null), 이름, 지금 하는 일, 퍼센트(모르면 null), 속도·남은 시간
  instanceId?: string | null;
  name?: string;
  text?: string;
  percent?: number | null;
  detail?: string;
}

export interface Installing {
  id: string | null;
  name: string;
  text: string;
  percent: number | null;
  detail: string;
}

export interface UpdateInfo {
  ok: boolean;
  tracked?: boolean;
  hasUpdate?: boolean;
  latest?: { id: string; name: string | null; number: string | null };
  error?: string;
  // 서버 인스턴스: 서버 모드 목록과 비교해 새로 받을 모드 수와 크기
  serverCount?: number;
  serverBytes?: number;
}

export const count = (n: number) => (n >= 1_000_000 ? `${(n / 1_000_000).toFixed(1)}M` : n >= 1000 ? `${Math.round(n / 1000)}K` : String(n));

export const PROVIDER_LABEL: Record<string, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', ftb: 'FTB' };
