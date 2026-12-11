// 서버를 "인스턴스" 모양으로 보여 준다. 서버의 모드·받기 화면이 인스턴스의 것을 그대로 쓰려고 (Rust game/server/content.rs의 srv.<id>와 짝).
import type { Instance } from '../instances/types';
import type { Server } from './types';

export const serverAsInstance = (server: Server): Instance => ({
  id: `srv.${server.id}`,
  name: server.name,
  mcVersion: server.mcVersion,
  loader: server.loader,
  loaderVersion: server.loaderVersion,
  managed: null,
  source: null,
  icon: null,
  created: server.created,
  lastPlayed: null,
  playSeconds: 0,
  installed: server.installed,
  locked: false,
  manualCount: 0,
  checkerCount: 0,
});
