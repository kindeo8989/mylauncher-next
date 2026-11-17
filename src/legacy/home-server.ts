import { overlayUsable } from './account';
import { $, makeEl } from './common';
import type { Json } from './types';
import { iconEl } from './mods';


// ---- 홈: 서버 상태 알약 ----
// 메인 프로세스가 실제 서버에 물어본 결과를 보여 주고, 30초마다 다시 확인한다.
const serverDot = $('server-dot');
const SERVER_CHECK_INTERVAL_MS = 30_000;
// 못 간 이유를 마우스를 올리면 보이는 설명으로 보여 준다.
const OFFLINE_REASONS = {
  timeout: '서버가 시간 안에 응답하지 않았어요',
  refused: '서버가 접속을 받지 않아요 (꺼져 있을 수 있어요)',
  dns: '서버 주소를 찾지 못했어요 (인터넷 연결을 확인해 보세요)',
  'invalid-response': '서버가 이해할 수 없는 응답을 보냈어요',
};

function showServerStatus(status: Json) {
  const pill = $('server-pill'); // id로 찾는다 (.server-pill 첫 번째는 이제 옆의 인스턴스 버튼이다)
  serverDot.classList.toggle('online', status.online);
  serverDot.classList.toggle('offline', !status.online);
  $('server-title').textContent = status.online ? '서버 켜짐' : '서버 꺼짐';
  // 켜져 있으면 응답 속도(ms)도 보여 준다.
  const latency = status.online && Number.isFinite(status.latencyMs) ? ` · ${status.latencyMs}ms` : '';
  $('server-address').textContent = status.address + latency;
  const players = $('server-players');
  // 인원 숫자를 못 받았으면 인원 칸은 숨긴다.
  const hasCount = status.online && status.players !== null && status.maxPlayers !== null;
  $('server-players-box').hidden = !hasCount;
  if (hasCount) {
    players.textContent = `${status.players}명 접속 중`;
    players.title = `최대 ${status.maxPlayers}명`;
  }
  drawPlayerFaces(hasCount ? status.sample || [] : []);
  pill.title = status.online ? (status.version ? `서버 버전: ${status.version}` : '') : OFFLINE_REASONS[status.reason as keyof typeof OFFLINE_REASONS] || '서버에 연결하지 못했어요';
}

// 접속자 얼굴: 서버가 알려 준 접속자(sample) 중 처음 3명의 스킨을 받아 8x8 얼굴로 그린다.
// 서버가 목록을 숨기면 얼굴 없이 인원 숫자만 보인다. 스킨이 없는(오프라인 UUID 등) 접속자는 사람 모양 아이콘을 쓴다.
const MAX_FACES = 3;
const faceCache = new Map(); // uuid → 스킨 그림(data URL) 또는 null(스킨 없음). 같은 사람을 다시 받지 않으려고 기억한다.
let facesRequest = 0;

async function loadFaceImage(uuid: string) {
  if (!faceCache.has(uuid)) {
    let url = null;
    try {
      const result = await window.launcher.getPlayerSkin(uuid);
      if (result.ok && typeof result.dataUrl === 'string' && result.dataUrl.startsWith('data:image/png;base64,')) url = result.dataUrl;
    } catch {
      // 못 받으면 사람 모양 아이콘으로 보여 준다.
    }
    faceCache.set(uuid, url);
  }
  const url = faceCache.get(uuid);
  if (!url) return null;
  const img = new Image();
  img.src = url;
  try {
    await img.decode();
  } catch {
    return null;
  }
  return img;
}

async function drawPlayerFaces(sample: { id: string; name: string }[]) {
  const request = ++facesRequest;
  const box = $('player-faces');
  const shown = sample.slice(0, MAX_FACES);
  box.replaceChildren();
  box.title = shown.map((player) => player.name).join(', ');
  // 먼저 빈 칸(사람 아이콘)을 늘어놓고, 스킨이 도착하는 대로 얼굴로 바꾼다.
  const slots = shown.map(() => {
    const slot = makeEl('span', 'player-face');
    slot.append(iconEl(''));
    box.append(slot);
    return slot;
  });
  const images = await Promise.all(shown.map((player) => loadFaceImage(player.id)));
  if (request !== facesRequest) return; // 그 사이에 새 결과가 왔으면 옛 결과는 버린다
  images.forEach((img, i) => {
    if (!img) return;
    const canvas = document.createElement('canvas');
    canvas.width = 8;
    canvas.height = 8;
    const ctx = canvas.getContext('2d')!;
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8); // 얼굴
    if (overlayUsable(img)) ctx.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8); // 모자(위층)
    slots[i].replaceChildren(canvas);
  });
}

let serverCheckRunning = false;
let lastServerCheckAt = 0;
export async function refreshServerStatus(force = false) {
  // 이미 확인 중이거나 창이 가려져 있으면 건너뛴다. (앱을 켠 직후 첫 확인(force)은 가려져 있어도 한다.)
  if (serverCheckRunning || (document.hidden && !force)) return;
  lastServerCheckAt = Date.now();
  serverCheckRunning = true;
  try {
    showServerStatus(await window.launcher.getServerStatus());
  } catch {
    // 메인 프로세스와 대화가 안 돼도 화면은 멈추지 않고 오프라인으로 보여 준다.
    showServerStatus({ address: '서버', online: false, reason: 'error' });
  } finally {
    serverCheckRunning = false;
  }
}
// 시작할 때 한 번 (src/legacy/index.ts가 모든 파일을 불러온 뒤에 부른다)
export function startHomeServer() {
  refreshServerStatus(true);
  setInterval(() => refreshServerStatus(), SERVER_CHECK_INTERVAL_MS);
}
document.addEventListener('visibilitychange', () => {
  if (!document.hidden && Date.now() - lastServerCheckAt > SERVER_CHECK_INTERVAL_MS) refreshServerStatus();
});
