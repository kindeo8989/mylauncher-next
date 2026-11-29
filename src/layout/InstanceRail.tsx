// 왼쪽 줄의 인스턴스 목록 (디스코드 서버 목록처럼). 아이콘을 누르면 그 인스턴스를 고르고 홈을 연다: "보고 있는 것 = 플레이할 것".
// RPG 서버(서버 모드로 관리하는 인스턴스)는 늘 맨 위. 아래 ＋는 새 인스턴스 메뉴.
// 목록이 길면 이 칸만 스크롤된다. 스크롤 칸 안에서는 CSS 말풍선(.nav-item::after)이 잘리므로, 말풍선은 body에 고정 위치로 따로 그린다.
import { createPortal } from 'react-dom';
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { PageName } from '../app/pages';
import { inTauri, invoke } from '../lib/tauri';
import { openFind, openInstance, openNewInstance, type NewInstanceKind } from '../lib/playFlow';
import { serverDotVisible, subscribePlay } from '../lib/playStore';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { usePresence } from '../lib/usePresence';

interface RailInstance {
  id: string;
  name: string;
  icon: string | null;
  managed: string | null;
  mcVersion: string;
  loader: string;
}
const LOADER_NAME: Record<string, string> = { vanilla: '바닐라', forge: 'Forge', neoforge: 'NeoForge', fabric: 'Fabric', quilt: 'Quilt' };

interface Tip {
  text: string;
  sub?: string;
  top: number;
  bad?: boolean;
}

function RailIcon({ inst }: { inst: RailInstance }) {
  const src = inst.icon ?? (inst.managed ? 'images/home/1.webp' : null);
  if (src) return <img className="rail-icon" src={src} alt="" draggable={false} />;
  return (
    <span className="rail-icon rail-letter" aria-hidden="true">
      {inst.name.trim().charAt(0).toUpperCase() || '?'}
    </span>
  );
}

const NEW_ITEMS: { kind: NewInstanceKind | 'pack'; label: string }[] = [
  { kind: 'pack', label: '모드팩 찾아서 설치' },
  { kind: 'create', label: '직접 만들기 (버전·모드 로더 고르기)' },
  { kind: 'import', label: '모드팩 파일 불러오기' },
  { kind: 'list', label: '모든 인스턴스 보기' },
];

export default function InstanceRail({ page }: { page: PageName }) {
  const [list, setList] = useState<RailInstance[]>([]);
  const [active, setActive] = useState('');
  const [tip, setTip] = useState<Tip | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [menuTop, setMenuTop] = useState(0);
  const serverDot = useSyncExternalStore(subscribePlay, serverDotVisible);
  const plus = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const { hidden, closing } = usePresence(menuOpen, menu);
  const errTimer = useRef(0);

  const reload = useCallback(async () => {
    if (!inTauri) return;
    try {
      const r = await invoke<{ ok: boolean; active?: string; instances?: RailInstance[] }>('instances_list');
      if (!r.ok) return;
      const all = r.instances ?? [];
      setList([...all.filter((i) => i.managed), ...all.filter((i) => !i.managed)]); // 서버 인스턴스를 맨 위로
      setActive(r.active ?? '');
    } catch {
      // 못 읽으면 예전 목록을 그대로 둔다
    }
  }, []);

  // 고른 인스턴스가 바뀔 때(mylauncher:instance)와 목록이 바뀔 때(만들기·지우기·이름 바꾸기: mylauncher:instances) 다시 읽는다
  useEffect(() => {
    reload();
    window.addEventListener('mylauncher:instance', reload);
    window.addEventListener('mylauncher:instances', reload);
    return () => {
      window.removeEventListener('mylauncher:instance', reload);
      window.removeEventListener('mylauncher:instances', reload);
    };
  }, [reload]);

  // ＋ 메뉴: 바깥을 누르거나 Esc를 누르면 닫는다
  useEffect(() => {
    if (!menuOpen) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!menu.current?.contains(e.target as Node) && !plus.current?.contains(e.target as Node)) setMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setMenuOpen(false);
      plus.current?.focus();
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  const showTip = (el: HTMLElement, text: string, sub?: string) => {
    const r = el.getBoundingClientRect();
    setTip({ text, sub, top: r.top + r.height / 2 });
  };
  const hideTip = () => setTip((t) => (t?.bad ? t : null));

  const pick = async (inst: RailInstance, el: HTMLElement) => {
    const err = await openInstance(inst.id);
    if (!err) return;
    // 바꾸지 못했으면 아이콘 옆에 이유를 잠깐 보여 준다
    const r = el.getBoundingClientRect();
    setTip({ text: err, top: r.top + r.height / 2, bad: true });
    window.clearTimeout(errTimer.current);
    errTimer.current = window.setTimeout(() => setTip(null), 3500);
  };

  // 홈(= 고른 인스턴스 화면)을 보고 있을 때만 "지금 화면" 표시. 다른 화면에서는 고른 인스턴스에 작은 표시만 남긴다.
  const onHome = page === 'home';
  return (
    <>
      <ul className="rail-list" aria-label="인스턴스">
        {list.map((i) => {
          const selected = i.id === active;
          const sub = `${i.mcVersion} · ${LOADER_NAME[i.loader] ?? i.loader}${selected ? ' · 고른 인스턴스' : ''}`;
          return (
            <li key={i.id}>
              <button
                type="button"
                className={`rail-item${selected ? ' selected' : ''}${selected && onHome ? ' active' : ''}`}
                aria-label={`${i.name} (${sub})`}
                aria-current={selected && onHome ? 'page' : undefined}
                onClick={(e) => pick(i, e.currentTarget)}
                onMouseEnter={(e) => showTip(e.currentTarget, i.name, sub)}
                onMouseLeave={hideTip}
                onFocus={(e) => showTip(e.currentTarget, i.name, sub)}
                onBlur={hideTip}
              >
                <RailIcon inst={i} />
                {i.managed && serverDot && <span className="nav-dot" aria-hidden="true"></span>}
              </button>
            </li>
          );
        })}
      </ul>
      <div className="rail-add-wrap">
        <button
          ref={plus}
          type="button"
          className={`nav-item rail-add${page === 'instances' ? ' active' : ''}`}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          aria-label="새 인스턴스"
          data-tip="새 인스턴스"
          onClick={(e) => {
            setMenuTop(e.currentTarget.getBoundingClientRect().top);
            setMenuOpen(!menuOpen);
          }}
        >
          <span className="icon" aria-hidden="true">{''}</span>
        </button>
        {createPortal(
          <div ref={menu} className={`pop-menu rail-menu${closing ? ' closing' : ''}`} style={{ top: menuTop }} role="menu" hidden={hidden} onKeyDown={onMenuKeyDown}>
            {NEW_ITEMS.map((m) => (
              <button
                key={m.kind}
                type="button"
                role="menuitem"
                onClick={() => {
                  setMenuOpen(false);
                  if (m.kind === 'pack') openFind({ kind: 'modpacks' });
                  else openNewInstance(m.kind);
                }}
              >
                {m.label}
              </button>
            ))}
          </div>,
          document.body, // 말풍선과 같은 이유로 사이드바 바깥에 그린다 (흐림 효과가 겹치면 메뉴 바탕이 흐려지지 않는다)
        )}
      </div>
      {tip &&
        createPortal(
          <div className={`rail-tip${tip.bad ? ' bad' : ''}`} style={{ top: tip.top }} role={tip.bad ? 'alert' : undefined} aria-hidden={tip.bad ? undefined : true}>
            <strong>{tip.text}</strong>
            {tip.sub && <small>{tip.sub}</small>}
          </div>,
          document.body, // 사이드바의 흐림 효과 안에서는 고정 위치가 사이드바 폭에 갇히므로 바깥에 그린다
        )}
    </>
  );
}
