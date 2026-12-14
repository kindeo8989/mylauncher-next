// 게임 시작 코드(lib/play/playFlow.ts)가 알게 된 런처 정보를 담아 두는 곳.

let installedModpack: string | null = null; // 마지막으로 끝까지 받은 서버 모드팩 버전 (모드 목록이 알려 준다. 모르면 null)

export const getInstalledModpack = () => installedModpack;
export function setInstalledModpack(value: string | null) {
  installedModpack = value;
}
