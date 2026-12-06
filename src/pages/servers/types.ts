// 내 서버 화면이 Rust(game/server)에서 받는 모양. Rust가 보내는 모양과 같이 고친다 (model.rs의 ServerInfo + 지금 상태).
import type { Loader } from '../instances/types';

export type ServerState = 'stopped' | 'starting' | 'running' | 'stopping';

export interface Server {
  id: string;
  name: string;
  mcVersion: string;
  loader: Loader;
  loaderVersion: string;
  port: number;
  maxRam: number;
  minRam: number;
  jvmArgs: string;
  javaPath: string;
  autoRestart: boolean;
  eulaAccepted: boolean;
  installed: boolean;
  created: string;
  lastStarted: string | null;
  playTime: number;
  icon: string | null;
  state: ServerState;
  players: string[];
  installing: boolean;
}

export interface Reply {
  ok: boolean;
  error?: string;
  reason?: string; // 'eula' | 'port'
  canceled?: boolean;
}

export interface ListReply extends Reply {
  servers?: Server[];
  created?: string;
}

export interface Summary extends Reply {
  servers: { id: string; name: string; port: number; maxRam: number }[];
  sumRam: number;
  totalRam: number;
  ramStep: number;
  ramFloor: number;
  ramCeiling: number;
}

// 서버 파일을 받는 모습 (server:install 줄에서 읽는다)
export interface InstallLine {
  text: string; // "서버 파일 받는 중" 같은 단계 이름
  percent: number | null;
  detail: string;
}

export const STATE_LABEL: Record<ServerState, string> = { stopped: '꺼짐', starting: '켜는 중', running: '켜짐', stopping: '끄는 중' };

// 지원하는 서버 종류 (Rust game/server/install.rs의 SUPPORTED와 같이 고친다). paper·purpur·folia는 플러그인 서버: 로더 버전이 빌드 번호
export const SERVER_LOADERS: Loader[] = ['vanilla', 'forge', 'neoforge', 'fabric', 'quilt', 'paper', 'purpur', 'folia', 'spigot', 'craftbukkit'];
