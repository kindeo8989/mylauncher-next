// 런처 업데이트를 설치하면 런처가 꺼지므로, 게임을 받거나 켜져 있을 때·서버가 켜져 있을 때는 설치를 막고 이유를 보인다.
// (import 없이 유지, 시험이 본다) Rust update/mod.rs도 설치 직전에 켜진 서버를 한 번 더 막는다.
export interface InstallBlockView {
  running: boolean;
  phase: string;
  gamesRunning: number;
}

export function installBlockText(view: InstallBlockView | null, serversRunning: number): string {
  if (view) {
    if (view.running && view.phase !== 'playing') return '게임 받기가 끝나면 설치할 수 있어요';
    if (view.running || view.gamesRunning > 0) return view.gamesRunning > 1 ? '게임을 모두 끄면 설치할 수 있어요' : '게임을 끄면 설치할 수 있어요';
  }
  if (serversRunning > 0) return serversRunning > 1 ? '서버를 모두 끄면 설치할 수 있어요' : '서버를 끄면 설치할 수 있어요';
  return '';
}
