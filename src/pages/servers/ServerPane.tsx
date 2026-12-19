// 서버 화면 오른쪽: 사진 머리(이름·버전·상태·시작/멈추기·⋯) + 칸 줄(콘솔 · 서버 설정) + 칸 내용.
// 서버 파일을 받는 중·받기 실패일 때는 칸 줄 대신 받는 모습을 보인다.
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import PhotoFade from '../../components/PhotoFade';
import TabIndicator from '../../components/TabIndicator';
import { G, Ico } from '../../components/Ico';
import { clearFailed, reloadServers, useServers } from '../../lib/play/serverStore';
import { joinServer, requestStart } from '../../lib/play/serverFlow';
import { focusFirstItem, onMenuKeyDown } from '../../lib/menuKeys';
import { invoke } from '../../lib/tauri';
import { confirmRequests } from '../../lib/play/playDialogs';
import { showToast } from '../../lib/toast';
import { usePresence } from '../../lib/usePresence';
import type { FindKind } from '../instances/content';
import { isPluginLoader, loaderLabel } from '../instances/types';
import ConsoleTab from './ConsoleTab';
import PlayersTab from './PlayersTab';
import RulesTab from './RulesTab';
import ServerSettings from './ServerSettings';
import ModsTab from './ModsTab';
import WorldsTab from './WorldsTab';
import { stopConfirm, type StopKind } from './stopConfirm';
import { STATE_LABEL, type Reply, type Server } from './types';

const TABS = [
  { id: 'console', label: '콘솔' },
  { id: 'mods', label: '모드' },
  { id: 'rules', label: '게임 규칙' },
  { id: 'players', label: '플레이어' },
  { id: 'worlds', label: '월드' },
  { id: 'settings', label: '서버 설정' },
] as const;
export type ServerTab = (typeof TABS)[number]['id'];

interface Props {
  server: Server;
  tab: string;
  onTab: (tab: ServerTab) => void;
  onRename: () => void;
  onRemove: () => void;
  onReinstall: () => void;
  onMarket: (kind: FindKind, query: string) => void; // 받기 화면(모드·데이터 팩·월드)을 연다
}

export const versionLine = (s: Server) => [s.mcVersion, s.loader === 'vanilla' ? '바닐라' : loaderLabel(s.loader), `:${s.port}`].join(' · ');

function MoreMenu({ server, onRename, onRemove }: { server: Server; onRename: () => void; onRemove: () => void }) {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState({ top: 0, right: 0 });
  const toggle = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const pres = usePresence(open, menu);
  const live = server.state !== 'stopped';
  useEffect(() => {
    if (!open) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!menu.current?.contains(e.target as Node) && !toggle.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      toggle.current?.focus();
    };
    const onScroll = () => setOpen(false);
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    document.addEventListener('scroll', onScroll, true);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('scroll', onScroll, true);
    };
  }, [open]);

  const items = [
    ...(live
      ? [
          { label: '강제 종료', sub: '저장하지 않고 바로 꺼요', icon: '', run: () => confirmThen('kill', server, () => void invoke('server_kill', { id: server.id })), danger: true },
          { label: '다시 시작', sub: '멈춘 뒤 다시 켜요', icon: G.refresh, run: () => confirmThen('restart', server, () => void restart(server)), off: server.state !== 'running' },
        ]
      : []),
    { label: '이름 바꾸기', icon: '', run: onRename },
    { label: '폴더 열기', icon: G.folder, run: () => void invoke('server_open_folder', { id: server.id }) },
    { label: '지우기', icon: '', run: onRemove, danger: true, off: live },
  ];

  return (
    <>
      <button
        ref={toggle}
        type="button"
        className="ip-sq"
        title="서버 메뉴"
        aria-label="서버 메뉴"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setPos({ top: r.bottom + 4, right: window.innerWidth - r.right });
          setOpen(!open);
        }}
      >
        <Ico g={G.more} />
      </button>
      {!pres.hidden &&
        createPortal(
          <div ref={menu} className={`pop-menu play2-menu${pres.closing ? ' closing' : ''}`} role="menu" style={{ ...pos, width: 260 }} onKeyDown={onMenuKeyDown}>
            {items.map((m) => (
              <button
                key={m.label}
                type="button"
                role="menuitem"
                className={m.danger ? 'danger' : undefined}
                disabled={m.off}
                onClick={() => {
                  setOpen(false);
                  toggle.current?.focus();
                  m.run();
                }}
              >
                <Ico g={m.icon} />
                <span className="play2-label">
                  {m.label}
                  {'sub' in m && m.sub && <small>{m.sub}</small>}
                </span>
              </button>
            ))}
          </div>,
          document.body,
        )}
    </>
  );
}

// 강제 종료는 늘, 멈추기·다시 시작은 접속자가 있을 때만 확인 창을 거친다 (src/dialogs/ConfirmDialog)
function confirmThen(kind: StopKind, server: Server, go: () => void) {
  const c = stopConfirm(kind, server.state === 'running' ? server.players.length : 0);
  if (!c) return go();
  confirmRequests.open({ ...c, onOk: go });
}

// 멈춘 뒤 다시 켠다 (꺼질 때까지 기다린다)
async function restart(server: Server) {
  const r = await invoke<Reply>('server_stop', { id: server.id });
  if (!r.ok) return showToast(r.error ?? '멈추지 못했어요.', true);
  for (let i = 0; i < 90; i++) {
    await new Promise((res) => setTimeout(res, 1000));
    const g = await invoke<{ ok: boolean; server?: Server }>('server_get', { id: server.id });
    if (g.server?.state === 'stopped') return void (await requestStart(g.server));
  }
  showToast('서버가 꺼지지 않아서 다시 켜지 못했어요.', true);
}

function InstallBody({ server }: { server: Server }) {
  const { installs, failed } = useServers();
  const p = installs[server.id];
  const error = failed[server.id];
  const retry = async () => {
    clearFailed(server.id);
    const r = await invoke<Reply>('server_install', { id: server.id });
    if (!r.ok) showToast(r.error ?? '받기를 시작하지 못했어요.', true);
    reloadServers();
  };
  if (error && !server.installing) {
    return (
      <div className="sv-install">
        <h2>서버 파일을 받지 못했어요</h2>
        <p className="versions bad" role="alert">
          {error}
        </p>
        <div className="inst-actions">
          <button type="button" className="outline-button inst-primary" onClick={retry}>
            다시 시도
          </button>
        </div>
      </div>
    );
  }
  if (server.installing || p) {
    return (
      <div className="sv-install">
        <h2>서버 파일을 받고 있어요</h2>
        <div className="inst-progress">
          <div className="inst-progress-text">
            <span role="status">
              {p?.text ?? '준비하는 중'}
              {p?.percent != null ? ` ${p.percent}%` : '…'}
            </span>
            <span className="versions">{p?.detail}</span>
          </div>
          <div className={p?.percent == null ? 'inst-progress-bar unknown' : 'inst-progress-bar'}>
            <div className="inst-progress-fill" style={p?.percent == null ? undefined : { transform: `scaleX(${p.percent / 100})` }} />
          </div>
          <button className="link-button" type="button" onClick={() => invoke('server_install_cancel', { id: server.id })}>
            취소
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="sv-install">
      <h2>서버 파일이 아직 없어요</h2>
      <p className="versions">처음 [시작]을 누르면 서버 파일을 받고 바로 켜요. 미리 받아 둘 수도 있어요.</p>
      <div className="inst-actions">
        <button type="button" className="outline-button inst-primary" onClick={retry}>
          지금 받기
        </button>
      </div>
    </div>
  );
}

export default function ServerPane({ server, tab, onTab, onRename, onRemove, onReinstall, onMarket }: Props) {
  const { installs, failed } = useServers();
  const [starting, setStarting] = useState(false);
  const preparing = server.installing || Boolean(installs[server.id]);
  const needsInstall = !server.installed && (preparing || Boolean(failed[server.id]));
  const shown: ServerTab = TABS.some((t) => t.id === tab) ? (tab as ServerTab) : 'console';
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    body.current?.scrollTo({ top: 0 });
  }, [shown, server.id]);

  const live = server.state !== 'stopped';
  const start = async () => {
    setStarting(true);
    try {
      await requestStart(server);
    } finally {
      setStarting(false);
      reloadServers();
    }
  };
  const stop = () =>
    confirmThen('stop', server, async () => {
      const r = await invoke<Reply>('server_stop', { id: server.id });
      if (!r.ok) showToast(r.error ?? '멈추지 못했어요.', true);
    });

  return (
    <>
      <header className="ip-head">
        <PhotoFade src="images/home/3.webp" />
        <div className="ip-title">
          <span className="ip-icon sv-icon" aria-hidden="true">
            <Ico g={''} />
          </span>
          <div className="ip-who">
            <h1 title={server.name}>{server.name}</h1>
            <p className="hm-status">
              <span>{versionLine(server)}</span>
              <span className={`sv-pill ${server.state}`}>
                {STATE_LABEL[server.state]}
                {server.state === 'running' ? ` · ${server.players.length}명` : ''}
              </span>
            </p>
          </div>
          <MoreMenu server={server} onRename={onRename} onRemove={onRemove} />
          {server.state === 'running' && (
            <button type="button" className="sv-play stop" title="이 PC의 게임으로 이 서버에 바로 들어가요" onClick={() => void joinServer(server)}>
              <Ico g={G.play} />
              접속하기
            </button>
          )}
          {live ? (
            <button type="button" className="sv-play stop" disabled={server.state === 'stopping'} onClick={stop}>
              {server.state === 'stopping' ? '끄는 중…' : '멈추기'}
            </button>
          ) : (
            <button type="button" className="sv-play" disabled={starting || preparing} onClick={start}>
              <Ico g={G.play} />
              {starting ? '준비 중…' : '시작'}
            </button>
          )}
        </div>
      </header>
      {needsInstall ? (
        <div className="ip-body">
          <InstallBody server={server} />
        </div>
      ) : (
        <>
          <nav className="ip-tabs" aria-label={`${server.name} 메뉴`}>
            <TabIndicator />
            {TABS.map((t) => (
              <button key={t.id} type="button" className={shown === t.id ? 'on' : ''} aria-current={shown === t.id ? 'page' : undefined} onClick={() => onTab(t.id)}>
                {t.id === 'mods' && isPluginLoader(server.loader) ? '플러그인' : t.label}
              </button>
            ))}
          </nav>
          <div key={`${server.id}:${shown}`} className={`ip-body${shown === 'console' ? ' fill' : ''}`} ref={body}>
            {shown === 'console' ? (
              <ConsoleTab key={server.id} server={server} />
            ) : shown === 'rules' ? (
              <RulesTab server={server} />
            ) : shown === 'players' ? (
              <PlayersTab server={server} />
            ) : shown === 'mods' ? (
              <ModsTab server={server} onMarket={(q) => onMarket('mods', q)} />
            ) : shown === 'worlds' ? (
              <WorldsTab server={server} onMarket={onMarket} />
            ) : (
              <ServerSettings server={server} onChanged={reloadServers} onReinstall={onReinstall} onRemove={onRemove} onFolder={() => void invoke('server_open_folder', { id: server.id })} />
            )}
          </div>
        </>
      )}
    </>
  );
}
