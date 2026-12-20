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
  upnp: boolean; // 켤 때 공유기 포트 자동 열기
  upnpStatus: OpenStatus | null; // 켜져 있는 동안의 결과 (upnp.rs의 Status)
  playit: boolean; // 켤 때 playit 터널로 열기
  playitStatus: OpenStatus | null; // (playit.rs, 모양은 upnp.rs의 Status)
  remoteStart: boolean; // 친구가 켤 수 있게 (Rust game/server/sleep.rs)
  remoteKey: string; // 친구에게 줄 링크의 열쇠 (화면에 보이지 않는다)
  sleeping: boolean; // 꺼져 있는 동안 런처가 포트를 지키는 중
  sleepError: string | null; // 포트를 지키지 못한 이유
  eulaAccepted: boolean;
  installed: boolean;
  packPending: boolean; // 모드팩 모드를 아직 다 받지 못함 (다시 받기·켜기가 모드팩부터 이어서 한다)
  created: string;
  lastStarted: string | null;
  playTime: number;
  icon: string | null;
  state: ServerState;
  players: string[];
  installing: boolean;
}

// 공유기 포트 자동 열기·playit 결과 (Rust game/server/upnp.rs의 Status와 같이 고친다)
export interface OpenStatus {
  state: 'opening' | 'open' | 'failed';
  address: string | null; // 밖의 친구가 들어올 주소 (열렸을 때만)
  message: string;
}

// playit 연결 상태 (playit.rs의 info·server:playit-link)
export interface PlayitLink {
  linked: boolean;
  linking: boolean;
  error?: string | null;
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
