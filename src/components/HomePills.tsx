import { instanceChanged } from '../lib/playFlow';
// 홈 위쪽의 알약들: 서버 상태 알약과 연결 상태 알약, 그리고 연결 진단 목록(설정 > 정보도 같이 쓴다).
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { overlayUsable } from '../lib/skin';
import { getServer, getNet, runNetCheck, subscribeNet, subscribeServer } from '../lib/statusStores';
import { getSettingsData, subscribeSettings } from '../lib/settingsStore';
import { getMods, subscribeMods } from '../lib/modsStore';
import { usePresence } from '../lib/usePresence';

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Json = any;

// 못 간 이유를 마우스를 올리면 보이는 설명으로 보여 준다.
const OFFLINE_REASONS: Record<string, string> = {
  timeout: '서버가 시간 안에 응답하지 않았어요',
  refused: '서버가 접속을 받지 않아요 (꺼져 있을 수 있어요)',
  dns: '서버 주소를 찾지 못했어요 (인터넷 연결을 확인해 보세요)',
  'invalid-response': '서버가 이해할 수 없는 응답을 보냈어요',
};

// ---- 접속자 얼굴: 서버가 알려 준 접속자(sample) 중 처음 3명의 스킨을 받아 8x8 얼굴로 그린다 ----
// 서버가 목록을 숨기면 얼굴 없이 인원 숫자만 보인다. 스킨이 없는(오프라인 UUID 등) 접속자는 사람 모양 아이콘을 쓴다.
const MAX_FACES = 3;
const faceCache = new Map<string, string | null>(); // uuid → 스킨 그림(data URL) 또는 null(스킨 없음). 같은 사람을 다시 받지 않으려고 기억한다.

async function loadFaceImage(uuid: string) {
  if (!faceCache.has(uuid)) {
    let url: string | null = null;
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

function Face({ uuid }: { uuid: string }) {
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  // 먼저 빈 칸(사람 아이콘)을 보여 주고, 스킨이 도착하는 대로 얼굴로 바꾼다.
  useEffect(() => {
    let alive = true;
    setImg(null);
    loadFaceImage(uuid).then((i) => alive && setImg(i));
    return () => {
      alive = false;
    };
  }, [uuid]);
  const draw = (canvas: HTMLCanvasElement | null) => {
    if (!canvas || !img) return;
    const ctx = canvas.getContext('2d')!;
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, 8, 8);
    ctx.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8); // 얼굴
    if (overlayUsable(img)) ctx.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8); // 모자(위층)
  };
  return <span className="player-face">{img ? <canvas width="8" height="8" ref={draw}></canvas> : <span className="icon" aria-hidden="true">{""}</span>}</span>;
}

// ---- 서버 상태 알약: 처음에는 회색 점과 "확인 중"이다. 어느 인스턴스를 골라도 늘 보인다 ----
export function ServerPill() {
  const { status } = useSyncExternalStore(subscribeServer, getServer);
  const meta = useSyncExternalStore(subscribeSettings, getSettingsData);
  const running = useSyncExternalStore(subscribeMods, getMods).download.running; // 게임을 받는 중·실행 중
  const [returning, setReturning] = useState(false);

  // 다른 인스턴스를 고른 동안: 서버로 바로 돌아가는 버튼
  const away = meta?.info.managed === false;
  const returnToServer = async () => {
    if (running) return; // 게임을 받는 중·실행 중에는 바꾸지 않는다
    setReturning(true);
    try {
      const r = await window.launcher.selectInstance('rpg-server');
      if (r && r.ok) await instanceChanged();
    } catch {
      // 못 바꾸면 그대로 둔다. 인스턴스 버튼으로 다시 고를 수 있다
    }
    setReturning(false);
  };

  const online = Boolean(status?.online);
  // 켜져 있으면 응답 속도(ms)도 보여 준다.
  const latency = status && online && Number.isFinite(status.latencyMs) ? ` · ${status.latencyMs}ms` : '';
  // 인원 숫자를 못 받았으면 인원 칸은 숨긴다.
  const hasCount = Boolean(status && online && status.players !== null && status.maxPlayers !== null);
  const shown: { id: string; name: string }[] = hasCount ? (status.sample || []).slice(0, MAX_FACES) : [];
  const title = !status ? '' : online ? (status.version ? `서버 버전: ${status.version}` : '') : OFFLINE_REASONS[status.reason] || '서버에 연결하지 못했어요';

  return (
    <div className="server-pill" id="server-pill" aria-live="polite" title={title || undefined}>
      <span className={`dot${status ? (online ? ' online' : ' offline') : ''}`} id="server-dot" aria-hidden="true"></span>
      <strong id="server-title">{status ? (online ? '서버 켜짐' : '서버 꺼짐') : '서버 확인 중…'}</strong>
      <span className="server-address" id="server-address">{status ? status.address + latency : ''}</span>
      <span className="server-players-box" id="server-players-box" hidden={!hasCount}>
        <span className="player-faces" id="player-faces" aria-hidden="true" title={shown.map((p) => p.name).join(', ')}>
          {shown.map((p) => (
            <Face key={p.id} uuid={p.id} />
          ))}
        </span>
        <span className="server-players" id="server-players" title={hasCount ? `최대 ${status.maxPlayers}명` : undefined}>{hasCount ? `${status.players}명 접속 중` : ''}</span>
      </span>
      <button type="button" className="server-return" id="server-return" hidden={!away} disabled={returning} onClick={returnToServer}>RPG 서버로 바꾸기</button>
    </div>
  );
}

// ---- 연결 진단 목록 (항목 한 줄씩). 홈 알약의 메뉴와 설정 > 정보의 연결 상태 카드가 같이 쓴다 ----
export function NetList({ result }: { result: Json }) {
  if (!result) return <p className="versions">아직 확인하지 못했어요.</p>;
  return (
    <>
      {(result.items as Json[]).map((item, index) => (
        // --stagger-index: 메뉴가 열릴 때 위에서부터 하나씩 내려오는 순서 (motion.css)
        <div className="net-item" key={item.label} style={{ '--stagger-index': String(index) } as React.CSSProperties}>
          <span className={`dot ${item.ok ? 'online' : 'offline'}`}></span>
          <span className="net-text">
            <span>{item.label}</span>
            {!item.ok && <span className="net-reason">{item.reason}</span>}
          </span>
          {item.ok && <span className="net-ms">{`${item.ms}ms`}</span>}
        </div>
      ))}
      {result.internetDown && <p className="net-reason net-note">모든 곳에 닿지 않아요. 인터넷 연결이나 방화벽을 먼저 확인해 보세요.</p>}
    </>
  );
}

const NET_TITLES: Record<string, string> = { ok: '연결 정상', warn: '일부 연결 문제', bad: '인터넷 연결 안 됨' };

// ---- 연결 상태 알약: 문제가 있거나 확인을 못 했을 때만 보인다. 누르면 아래로 목록이 펼쳐진다 ----
// (확인 중·정상이면 숨김. 자세한 결과는 설정 > 정보와 로그 화면에 있다)
export function NetPill() {
  const { result, checking } = useSyncExternalStore(subscribeNet, getNet);
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  const quiet = checking || (result !== null && result.overall === 'ok');
  const isOpen = open && !quiet;
  // 확인을 다시 하는 동안 알약이 사라지면 메뉴도 닫아 둔다 (결과가 오면 알약만 다시 나타나고, 메뉴는 다시 눌러야 열린다)
  useEffect(() => {
    if (quiet) setOpen(false);
  }, [quiet]);
  const { hidden, closing } = usePresence(isOpen, menu); // 닫을 때도 부드럽게 접히도록, 애니메이션이 끝난 뒤에 숨긴다

  // 바깥을 누르거나 Esc를 누르면 닫는다
  useEffect(() => {
    if (!isOpen) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      trigger.current?.focus(); // 닫으면 연 버튼으로 돌아간다
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [isOpen]);

  // 알약의 점 색: 모두 정상 = 초록, 일부만 문제 = 노랑, 모두 안 됨(인터넷 문제) = 빨강, 확인 중 = 회색
  const overall = !checking && result ? result.overall : '';
  const title = checking ? '연결 확인 중…' : result ? NET_TITLES[result.overall] : '연결 확인 못 함';

  return (
    <div className="net-wrap" id="net-wrap" ref={wrap} hidden={quiet}>
      <button ref={trigger} className="server-pill net-pill" id="net-pill" type="button" aria-haspopup="menu" aria-expanded={isOpen} aria-live="polite" onClick={() => setOpen(!isOpen)}>
        <span className={`dot${overall === 'ok' ? ' online' : ''}${overall === 'warn' ? ' warn' : ''}${overall === 'bad' ? ' offline' : ''}`} id="net-dot" aria-hidden="true"></span>
        <strong id="net-title">{title}</strong>
        <span className="icon chev" aria-hidden="true">{""}</span>
      </button>
      <div ref={menu} className={`pop-menu net-menu${closing ? ' closing' : ''}`} id="net-menu" role="menu" hidden={hidden || quiet} onKeyDown={onMenuKeyDown}>
        <div id="net-list">
          <NetList result={result} />
        </div>
        <button type="button" id="net-recheck" disabled={checking} onClick={() => runNetCheck()}>다시 확인</button>
      </div>
    </div>
  );
}
