// 홈의 직접 고른 배경(사진·동영상). 홈의 다른 배경 겹 위에 얹고, 배경이 없으면(item = null) 서서히 사라진다.
// 홈이 안 보이거나, 창이 숨겨졌거나, 게임이 켜져 있으면 동영상과 소리를 멈춘다 (HeroSlides와 같은 조건).
// "멈춘 그림" 설정이나 "움직임 줄이기"를 켜면, 또는 배터리로 쓸 때(설정) 첫 장면만 보인다.
// 다른 프로그램을 쓸 때는 설정에 따라 일시정지·소리만 끄기·계속. 게임 중에는 동영상을 아예 내려 메모리를 비운다.
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { isMoving, type BgItem } from '../lib/settings/background';
import { PLAY_FAIL_TEXT } from '../lib/settings/backgroundStore';
import { getSettingsNow, subscribeSettings } from '../lib/settings/settingsStore';
import { useTimeLook } from '../lib/settings/timeStore';
import { appWindow } from '../lib/tauri';
import { showToast } from '../lib/toast';
import PhotoFade from './PhotoFade';

const motionQuery = () => window.matchMedia('(prefers-reduced-motion: reduce)');

function readEnv() {
  const root = document.documentElement.classList;
  return `${document.hidden ? 'h' : ''}${root.contains('game-running') ? 'g' : ''}${root.contains('reduce-motion') || motionQuery().matches ? 'r' : ''}`;
}
function subscribeEnv(fn: () => void) {
  const seen = new MutationObserver(fn);
  seen.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  document.addEventListener('visibilitychange', fn);
  const q = motionQuery();
  q.addEventListener('change', fn);
  return () => {
    seen.disconnect();
    document.removeEventListener('visibilitychange', fn);
    q.removeEventListener('change', fn);
  };
}

// 창을 최소화하거나 트레이로 숨겨도 WebView2의 document.hidden은 그대로라서 창에 직접 묻는다 (소리가 계속 나지 않게).
// away = 창이 안 보임, blurred = 보이지만 다른 프로그램을 쓰는 중
export function useWindowState(watch: boolean) {
  const [state, setState] = useState({ away: false, blurred: false });
  useEffect(() => {
    const w = appWindow();
    if (!w || !watch) return;
    let alive = true;
    const check = () =>
      Promise.all([w.isMinimized(), w.isVisible(), w.isFocused()]).then(
        ([minimized, visible, focused]) => {
          const next = { away: minimized || !visible, blurred: !focused };
          if (alive) setState((old) => (old.away === next.away && old.blurred === next.blurred ? old : next));
        },
        () => {},
      );
    check();
    const t = window.setInterval(check, 1000);
    const off = w.onFocusChanged(check); // 돌아오면 바로 다시 움직인다
    return () => {
      alive = false;
      window.clearInterval(t);
      off.then((f) => f()).catch(() => {});
    };
  }, [watch]);
  return state;
}

// 노트북이 전원 없이 배터리로 돌아가는지 (데스크톱은 늘 false)
interface Battery extends EventTarget {
  charging: boolean;
}
export function useOnBattery() {
  const [on, setOn] = useState(false);
  useEffect(() => {
    let battery: Battery | undefined;
    let alive = true;
    const read = () => alive && setOn(battery ? !battery.charging : false);
    (navigator as Navigator & { getBattery?: () => Promise<Battery> })
      .getBattery?.()
      .then((b) => {
        if (!alive) return;
        battery = b;
        b.addEventListener('chargingchange', read);
        read();
      })
      .catch(() => {});
    return () => {
      alive = false;
      battery?.removeEventListener('chargingchange', read);
    };
  }, []);
  return on;
}

const warned = new Set<string>(); // 재생 실패 안내는 한 번만

function Video({ item, play, still, sound, volume, onReady }: { item: BgItem; play: boolean; still: boolean; sound: boolean; volume: number; onReady: () => void }) {
  const ref = useRef<HTMLVideoElement>(null);
  const [broken, setBroken] = useState(false);
  const showStill = broken || (still && Boolean(item.poster));

  const fail = () => {
    setBroken(true);
    if (!item.poster) onReady(); // 보일 것이 없다
    if (!warned.has(item.id)) {
      warned.add(item.id);
      showToast(PLAY_FAIL_TEXT, true);
    }
  };

  useEffect(() => {
    const v = ref.current;
    if (!v) return;
    v.volume = volume / 100;
    v.muted = !(sound && play); // 늘 음소거로 시작하고, 설정을 읽은 뒤에 켠다
    if (!play) return v.pause();
    v.play().catch((e: DOMException) => {
      if (e.name !== 'NotAllowedError') return;
      v.muted = true; // 소리 있는 재생을 막으면 소리 없이라도 움직인다
      v.play().catch(() => {});
    });
  }, [play, sound, volume, showStill]);

  // 화면에서 뺀 동영상은 파일도 놓아 메모리를 바로 비운다
  useEffect(() => {
    const v = ref.current;
    return () => {
      if (!v || v.isConnected) return;
      v.removeAttribute('src');
      v.load();
    };
  }, [showStill]);

  if (showStill) return item.poster ? <img className="bg-media" src={item.poster} alt="" draggable={false} onLoad={onReady} onError={onReady} /> : null;
  return (
    <video
      ref={ref}
      className="bg-media"
      src={item.url}
      poster={item.poster ?? undefined}
      loop
      muted
      playsInline
      preload="auto"
      onError={fail}
      onLoadedData={onReady} // 첫 장면이 준비됐다
      onLoadedMetadata={(e) => !e.currentTarget.videoWidth && fail()} // 소리만 읽히고 화면은 못 읽는 코덱
    />
  );
}

// 겹쳐 놓은 배경 하나. 준비되면(ready) 아래 것 위로 1.3초 동안 나타난다
interface Slot {
  n: number;
  item: BgItem;
  ready: boolean;
}
const MAX_SLOTS = 4; // 빠르게 넘길 때 쌓이는 수
const WAIT_MS = 3000; // 준비됐다는 신호가 안 와도 이만큼 뒤에는 보인다
const FADE_MS = 1400; // --motion-normal(1.3초)보다 조금 길게

export default function HomeBackdrop({ item, active }: { item: BgItem | null; active: boolean }) {
  const s = useSyncExternalStore(subscribeSettings, getSettingsNow);
  const env = useSyncExternalStore(subscribeEnv, readEnv);
  const time = useTimeLook(); // 시간대별 분위기가 켜져 있으면 그 시간대의 어둡기
  // 새 배경은 옛 배경 위에 얹고, 첫 장면이 준비된 뒤에 나타나게 한다 (그전에 보이면 까만 화면이 비친다)
  const [slots, setSlots] = useState<Slot[]>(() => (item ? [{ n: 0, item, ready: false }] : []));
  const [on, setOn] = useState(false); // 이 겹 전체가 보이는지: 처음 배경이 준비되면 켜고, 배경이 없어지면 끈다
  const top = slots.at(-1);
  if (item && top?.item !== item) {
    // 목록을 다시 읽어 같은 배경의 정보만 바뀌었으면 얹지 않는다
    setSlots(top?.item.id === item.id ? [...slots.slice(0, -1), { ...top, item }] : [...slots, { n: top ? top.n + 1 : 0, item, ready: false }].slice(-MAX_SLOTS));
  }
  const show = Boolean(item && top?.item.id === item.id && top.ready);
  if (show && !on) setOn(true);
  if (!item && on) setOn(false);
  const ready = useCallback((n: number) => setSlots((l) => (l.some((x) => x.n === n && !x.ready) ? l.map((x) => (x.n === n ? { ...x, ready: true } : x)) : l)), []);
  // 투명한 모습이 한 번 그려진 뒤에 켠다. 바로 켜면 흐려지지 않고 툭 나타난다
  const seen = (n: number) => requestAnimationFrame(() => requestAnimationFrame(() => ready(n)));
  const topN = top?.n;
  useEffect(() => {
    if (topN === undefined || show) return;
    const t = window.setTimeout(() => ready(topN), WAIT_MS);
    return () => window.clearTimeout(t);
  }, [topN, show, ready]);
  // 다 덮었으면 아래 것을, 배경을 없앴으면 다 사라진 뒤에 모두 치운다
  useEffect(() => {
    if (item && !show) return;
    const t = window.setTimeout(() => setSlots((l) => (item ? l.slice(-1) : [])), FADE_MS);
    return () => window.clearTimeout(t);
  }, [item, show, topN]);
  const { away, blurred } = useWindowState(active && Boolean(item) && isMoving(item!));
  const onBattery = useOnBattery();
  if (!slots.length) return null;

  const mode = s?.homeBgAway ?? 'pause';
  const inGame = env.includes('g');
  const still = !(s?.homeBgMotion ?? true) || env.includes('r') || (onBattery && (s?.homeBgBattery ?? true));
  const stopped = away || env.includes('h') || inGame || (blurred && mode === 'pause'); // 창이 안 보이거나 게임 중
  const play = Boolean(item) && active && !still && !stopped;
  const sound = (s?.homeBgSound ?? false) && !(blurred && mode !== 'play');
  return (
    <div className={`hm-layer hm-custom${on && item ? ' on' : ''}${s?.homeBgFit === 'contain' ? ' contain' : ''}`}>
      {slots.map(({ n, item: bg, ready: isReady }) => (
        <div key={n} className={`bg-slot${isReady ? ' in' : ''}`}>
          {bg.kind === 'video' ? (
            <Video item={bg} play={play} still={still || inGame} sound={sound && n === topN} volume={s?.homeBgVolume ?? 30} onReady={() => seen(n)} />
          ) : (
            // gif는 멈출 수 없어서 멈춰야 할 때 첫 장면 그림으로 바꾼다
            <PhotoFade src={bg.ext === 'gif' && (still || stopped) && bg.poster ? bg.poster : bg.url} onReady={() => seen(n)} />
          )}
        </div>
      ))}
      <div className="hm-dim" style={{ opacity: (time.dim ?? s?.homeBgDim ?? 20) / 100 }} />
    </div>
  );
}
