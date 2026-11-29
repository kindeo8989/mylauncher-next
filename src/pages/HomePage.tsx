import { instanceChanged } from '../lib/playFlow';
// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 
import PlayBar from '../components/PlayBar';
import UpdatePill from '../components/UpdatePill';
import HeroSlides from '../components/HeroSlides';
import { NetPill, ServerPill } from '../components/HomePills';
import NewsPanel from '../components/NewsPanel';
import { memo, useCallback, useEffect, useRef, useState } from 'react';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { usePresence } from '../lib/usePresence';

// 홈에서 바로 인스턴스를 바꾸는 알약 (새로 만든 부분, React가 직접 그린다). 누르면 목록이 펼쳐진다.
interface HomeInstance {
  id: string;
  name: string;
  mcVersion: string;
  loader: string;
  loaderVersion: string;
}
const LOADER_NAME: Record<string, string> = { vanilla: '바닐라', forge: 'Forge', neoforge: 'NeoForge', fabric: 'Fabric', quilt: 'Quilt' };

function InstancePill() {
  const { showPage } = useApp();
  const [list, setList] = useState<HomeInstance[]>([]);
  const [active, setActive] = useState('');
  const [open, setOpen] = useState(false);
  const [error, setError] = useState('');
  const wrap = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const { hidden, closing } = usePresence(open, menu); // 닫을 때도 부드럽게 접히도록, 애니메이션이 끝난 뒤에 숨긴다

  const reload = useCallback(async () => {
    if (!inTauri) return;
    try {
      const r = await invoke<{ ok: boolean; active?: string; instances?: HomeInstance[] }>('instances_list');
      if (r.ok) {
        setList(r.instances ?? []);
        setActive(r.active ?? '');
      }
    } catch {
      // 못 읽으면 예전 목록을 그대로 둔다
    }
  }, []);

  // 처음 한 번, 그리고 다른 화면에서 인스턴스가 바뀌었을 때(기존 화면 코드가 알려 준다) 다시 읽는다
  useEffect(() => {
    reload();
    window.addEventListener('mylauncher:instance', reload);
    return () => window.removeEventListener('mylauncher:instance', reload);
  }, [reload]);

  // 바깥을 누르거나 Esc를 누르면 닫는다
  useEffect(() => {
    if (!open) return;
    focusFirstItem(menu.current); // 열리면 지금 고른 인스턴스로 포커스 (화살표로 옮겨 다닐 수 있게)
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
  }, [open]);

  const toggle = () => {
    setError('');
    if (!open) reload();
    setOpen(!open);
  };

  const pick = async (id: string) => {
    if (id === active) return setOpen(false);
    const r = await invoke<{ ok: boolean; error?: string }>('instance_select', { id });
    if (!r.ok) return setError(r.error ?? '바꾸지 못했어요.');
    setActive(id);
    setOpen(false);
    instanceChanged(); // 홈의 버전 줄·플레이 버튼·모드 목록을 새 인스턴스로 맞춘다
  };

  const current = list.find((i) => i.id === active);
  return (
    <div className="net-wrap home-inst" ref={wrap}>
      <button ref={trigger} className="server-pill net-pill" type="button" aria-haspopup="menu" aria-expanded={open} title="인스턴스 바꾸기" onClick={toggle}>
        <span className="icon" aria-hidden="true">
          {''}
        </span>
        <strong>{current?.name ?? '인스턴스'}</strong>
        <span className="icon chev" aria-hidden="true">
          {''}
        </span>
      </button>
      <div ref={menu} className={`pop-menu home-inst-menu${closing ? ' closing' : ''}`} role="menu" hidden={hidden} onKeyDown={onMenuKeyDown}>
        {list.map((i) => (
          <button key={i.id} type="button" role="menuitemradio" aria-checked={i.id === active} className={i.id === active ? 'home-inst-item selected' : 'home-inst-item'} onClick={() => pick(i.id)}>
            <span>{i.name}</span>
            <small>
              {i.mcVersion} · {i.loader === 'vanilla' ? '바닐라' : `${LOADER_NAME[i.loader] ?? i.loader} ${i.loaderVersion}`}
            </small>
          </button>
        ))}
        {error && <p className="home-inst-error">{error}</p>}
        <button
          type="button"
          role="menuitem"
          onClick={() => {
            setOpen(false);
            showPage('instances');
          }}
        >
          인스턴스 관리…
        </button>
      </div>
    </div>
  );
}

// 화면 안쪽 내용은 처음 한 번만 그린다. 옛 방식으로 그린 부분이 남아 있어서, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      <HeroSlides />
      {" "}
      <div className="home-pills">
        {/* 인스턴스 알약: 지금 고른 인스턴스. 누르면 바꿀 수 있다 */}
        <InstancePill />
        {/* 서버 상태 알약: 처음에는 회색 점과 "확인 중"이다. 어느 인스턴스를 골라도 늘 보인다 */}
        <ServerPill />
        {/* 연결 상태 알약: 문제가 있을 때만 보인다 (정상이면 서버 상태와 겹치는 말이라 숨긴다). 누르면 아래로 목록이 펼쳐진다 */}
        <NetPill />
        {/* 런처 업데이트 알약: 새 런처를 받는 중이거나 설치 준비가 끝났을 때만 보인다 */}
        <UpdatePill />
      </div>
      {" "}
      {/* 큰 제목을 소식보다 먼저 둔다: 화면 읽기 프로그램이 h1(인스턴스 이름)을 h2(소식)보다 먼저 읽게. 둘 다 위치를 따로 정해서 보이는 자리는 같다 */}
      <div className="hero-title">
        {/* 지금 고른 인스턴스 이름 (플레이가 무엇을 켜는지 바로 보이게). playFlow.applyInstanceInfo가 채운다 */}
        <h1 data-info="title">MyLauncher</h1>
        {" "}
        <p id="hero-subtitle">
          <span data-info="loader">마인크래프트 1.20.1 · Forge 47.4.26</span>
        </p>
      </div>
      {" "}
      {/* 소식: 첫 공지는 큰 카드, 나머지는 한 줄. 누르면 크게 본다 */}
      <NewsPanel />
      {" "}
      {/* 하단 플레이 바: 계정, 상태 문구, 플레이 버튼 */}
      <PlayBar />
    </>
  );
});

export default function HomePage({ active }: { active: boolean }) {
  return (
    <section className="page home" data-page="home" hidden={!active}>
      <Body />
    </section>
  );
}
