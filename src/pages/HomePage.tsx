// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 src/legacy의 화면 코드가 붙인다.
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
    window.__legacyInstanceChanged?.(); // 홈의 버전 줄·플레이 버튼·모드 목록을 새 인스턴스로 맞춘다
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

// 화면 안쪽 내용은 처음 한 번만 그린다. 기존 화면 코드(src/legacy)가 글자·목록을 직접 바꾸므로, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      <div className="hero" aria-hidden="true">
        <img className="hero-slide" data-src="images/home/1.webp" alt="" draggable="false" />
        {" "}
        <img className="hero-slide" data-src="images/home/2.webp" alt="" draggable="false" />
        {" "}
        <img className="hero-slide" data-src="images/home/3.webp" alt="" draggable="false" />
        {" "}
        <img className="hero-slide" data-src="images/home/4.webp" alt="" draggable="false" />
        {" "}
        <img className="hero-slide" data-src="images/home/5.webp" alt="" draggable="false" />
        {" "}
        <img className="hero-slide" data-src="images/home/6.webp" alt="" draggable="false" />
      </div>
      {" "}
      <div className="home-pills">
        {/* 인스턴스 알약: 지금 고른 인스턴스. 누르면 바꿀 수 있다 */}
        <InstancePill />
        {/* 서버 상태 알약: 처음에는 회색 점과 "확인 중"이고, src/legacy/home-server.ts가 실제 결과로 바꾼다. 어느 인스턴스를 골라도 늘 보인다 */}
        {" "}
        <div className="server-pill" id="server-pill" aria-live="polite">
          <span className="dot" id="server-dot" aria-hidden="true"></span>
          {" "}
          <strong id="server-title">서버 확인 중…</strong>
          {" "}
          <span className="server-address" id="server-address"></span>
          {" "}
          <span className="server-players-box" id="server-players-box" hidden>
            <span className="player-faces" id="player-faces" aria-hidden="true"></span>
            {" "}
            <span className="server-players" id="server-players"></span>
          </span>
          {" "}
          {/* 다른 인스턴스를 고른 동안: 서버로 바로 돌아가는 버튼 (src/legacy/play.ts가 보이고 숨긴다) */}
          <button type="button" className="server-return" id="server-return" hidden>RPG 서버로 바꾸기</button>
        </div>
        {" "}
        {/* 연결 상태 알약: 문제가 있을 때만 보인다 (정상이면 서버 상태와 겹치는 말이라 숨긴다). 누르면 아래로 목록이 펼쳐진다 (src/legacy/net-check.ts가 채운다) */}
        <div className="net-wrap" id="net-wrap" hidden>
          <button className="server-pill net-pill" id="net-pill" type="button" aria-haspopup="menu" aria-expanded="false" aria-live="polite">
            <span className="dot" id="net-dot" aria-hidden="true"></span>
            {" "}
            <strong id="net-title">연결 확인 중…</strong>
            {" "}
            <span className="icon chev" aria-hidden="true">{"\uE70D"}</span>
          </button>
          {" "}
          <div className="pop-menu net-menu" id="net-menu" role="menu" hidden>
            <div id="net-list"></div>
            {" "}
            <button type="button" id="net-recheck">다시 확인</button>
          </div>
        </div>
        {" "}
        {/* 런처 업데이트 알약: 새 런처를 받는 중이거나 설치 준비가 끝났을 때만 보인다 (src/legacy/play.ts가 채운다) */}
        <div className="update-pill" id="update-pill" aria-live="polite" hidden>
          <span className="icon" id="update-pill-icon" aria-hidden="true"></span>
          {" "}
          <span id="update-pill-text"></span>
          {" "}
          <span className="update-pill-bar" id="update-pill-bar" aria-hidden="true">
            <span id="update-pill-fill"></span>
          </span>
          {" "}
          <button type="button" className="update-pill-install" id="update-pill-install">다시 시작하고 설치</button>
          {" "}
          <span className="update-pill-note" id="update-pill-note"></span>
        </div>
      </div>
      {" "}
      {/* 큰 제목을 소식보다 먼저 둔다: 화면 읽기 프로그램이 h1(MyLauncher)을 h2(소식)보다 먼저 읽게. 둘 다 위치를 따로 정해서 보이는 자리는 같다 */}
      <div className="hero-title">
        <h1>MyLauncher</h1>
        {" "}
        <p id="hero-subtitle">
          <span data-info="loader">마인크래프트 1.20.1 · Forge 47.4.26</span>
        </p>
      </div>
      {" "}
      {/* 소식: 첫 공지는 큰 카드, 나머지는 한 줄. 누르면 크게 본다 */}
      <aside className="news" aria-label="소식">
        <div className="news-head">
          <h2>소식</h2>
          {" "}
          <button className="link-button" id="news-toggle" type="button">전체 보기 →</button>
        </div>
        {" "}
        <div className="news-list stagger" id="news-list"></div>
        {" "}
        {/* 공지를 가져오지 못했을 때만 이유를 보여 준다 */}
        <p className="versions" id="notice-status" hidden></p>
      </aside>
      {" "}
      {/* 하단 플레이 바: 계정, 상태 문구, 플레이 버튼 (상태에 따라 src/legacy/play.ts가 바꾼다) */}
      <footer className="play-bar">
        <div className="account-wrap">
          <button className="account-chip" id="account-chip" type="button" aria-haspopup="menu" aria-expanded="false">
            <span className="account-face" id="account-face-box">
              <canvas id="account-face" width="8" height="8" aria-hidden="true"></canvas>
              <span className="icon" id="account-face-icon" aria-hidden="true">{"\uE77B"}</span>
            </span>
            {" "}
            <span className="account-text">
              <strong id="account-name">로그인 안 함</strong>
              {" "}
              <span id="account-sub" hidden></span>
            </span>
            {" "}
            <span className="icon chev" aria-hidden="true">{"\uE70D"}</span>
          </button>
          {" "}
          <div className="pop-menu" id="account-menu" role="menu" hidden>
            <button type="button" role="menuitem" id="account-menu-settings">계정 설정 열기</button>
            {" "}
            <button type="button" role="menuitem" id="account-menu-login">Microsoft로 로그인</button>
            {" "}
            <button type="button" role="menuitem" id="account-menu-logout">로그아웃</button>
          </div>
        </div>
        {" "}
        <div className="play-status" id="play-status">
          <div className="status-line">
            <span className="status-mark ok" id="play-mark" aria-hidden="true"></span>
            {" "}
            {/* 상태 제목이 바뀌면 화면 읽기 프로그램이 읽어 준다 ("게임 파일 받는 중", "받는 중에 멈췄어요" 등). 자주 바뀌는 속도 줄(play-sub)은 읽지 않는다 */}
            <strong id="play-title" aria-live="polite">모두 최신이에요</strong>
          </div>
          {" "}
          <div className="status-sub" id="play-sub">Forge 1.20.1</div>
          {" "}
          <button className="link-button error-log-link" id="play-error-log" type="button" hidden>로그 보기</button>
          {" "}
          <div className="progress" id="play-progress" role="progressbar" aria-label="받기 진행률" aria-valuemin={0} aria-valuemax={100} hidden>
            <span id="play-progress-fill"></span>
          </div>
        </div>
        {" "}
        <div className="play-split" id="play-split">
          <button className="play-main" id="play-main" type="button">
            <span className="icon" id="play-icon" aria-hidden="true">{"\uE768"}</span>
            {" "}
            <span id="play-label">플레이</span>
          </button>
          {" "}
          {/* 받는 중에만 보이는 취소 버튼 (⌄ 대신 나온다) */}
          <button className="play-toggle play-cancel" id="play-cancel" type="button" hidden aria-label="받기 취소" title="받기 취소">
            <span className="icon" aria-hidden="true">{"\uE711"}</span>
          </button>
          {" "}
          <button className="play-toggle" id="play-toggle" type="button" aria-haspopup="menu" aria-expanded="false" aria-label="다른 시작 방법" title="다른 시작 방법">
            <span className="icon" aria-hidden="true">{"\uE70D"}</span>
          </button>
          {" "}
          <div className="pop-menu play-menu" id="play-menu" role="menu" hidden>
            <button type="button" role="menuitem" id="start-verify">게임 파일 검사하고 고치기</button>
            {" "}
            <button type="button" role="menuitem" id="open-game-folder">게임 폴더 열기</button>
          </div>
        </div>
      </footer>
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
