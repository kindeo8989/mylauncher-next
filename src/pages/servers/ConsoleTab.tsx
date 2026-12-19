// 콘솔 칸: 서버 로그(고정폭, 아래로 따라감, 위로 올리면 멈춤, 찾기, 경고·오류 줄 색) + 명령 입력줄(↑↓로 이전 명령) + 오른쪽 접속자 판.
// 로그는 Rust가 server:log로 한 줄씩 보내고, 화면은 0.1초씩 모아서 그린다. 화면을 다시 열면 server_log로 쌓인 줄을 받는다.
import { listen } from '@tauri-apps/api/event';
import { useEffect, useMemo, useRef, useState } from 'react';
import { G, Ico } from '../../components/Ico';
import { inTauri, invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import type { OpenStatus, Reply, Server } from './types';

const MAX_LINES = 3000; // 화면에 쥐고 있는 줄 수 (Rust는 5000줄)
const FIREWALL_TIP = 'svFirewallTip';

function lineClass(l: string): string {
  if (l.startsWith('[런처]')) return 'launcher';
  if (l.startsWith('> ')) return 'cmd';
  if (/\/(ERROR|FATAL)\]/.test(l) || /^\s*(at |Caused by:|Exception|java\.)/.test(l)) return 'err';
  if (/\/WARN\]/.test(l)) return 'warn';
  return '';
}

interface Metrics {
  ok: boolean;
  running?: boolean;
  memMb?: number;
  cpu?: number | null;
  uptimeSecs?: number;
}

function uptimeText(secs: number): string {
  const m = Math.floor(secs / 60);
  if (m < 1) return '1분 미만';
  if (m < 60) return `${m}분`;
  return `${Math.floor(m / 60)}시간 ${m % 60}분`;
}

// 화면에 보이는가: 다른 칸·다른 화면으로 가려지거나(display:none) 창이 숨으면 false. ServerPane을 고치지 않고 스스로 알아낸다.
function useShown(ref: React.MutableRefObject<Element | null>, remount: unknown): boolean {
  const [inView, setInView] = useState(true);
  const [tabOpen, setTabOpen] = useState(() => !document.hidden);
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof IntersectionObserver === 'undefined') return;
    const io = new IntersectionObserver((rows) => setInView(rows[rows.length - 1].isIntersecting));
    io.observe(el);
    return () => io.disconnect();
  }, [ref, remount]); // 보는 요소가 바뀌면(꺼짐 ↔ 켜짐) 다시 붙인다
  useEffect(() => {
    const on = () => setTabOpen(!document.hidden);
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  }, []);
  return inView && tabOpen;
}

// 켜진 서버의 메모리·CPU·켜진 시간 (보이는 동안 2초마다 묻는다)
function ResourcePanel({ server }: { server: Server }) {
  const [m, setM] = useState<Metrics | null>(null);
  const root = useRef<Element | null>(null);
  const shown = useShown(root, server.state === 'stopped');
  useEffect(() => setM(null), [server.id]); // 서버를 바꿀 때만 비운다 (켜지는 중 → 켜짐에서 "…"로 돌아가면 깜빡여 보인다)
  useEffect(() => {
    if (server.state === 'stopped') {
      setM(null);
      return;
    }
    if (!shown) return; // 안 보이면 조회를 멈추고, 다시 보이면 바로 한 번 조회한다
    let alive = true;
    const poll = () =>
      invoke<Metrics>('server_metrics', { id: server.id }).then(
        (r) => alive && setM(r),
        () => {},
      );
    poll();
    const t = window.setInterval(poll, 2000);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, [server.id, server.state, shown]);
  if (server.state === 'stopped') return <p className="versions" ref={(el) => void (root.current = el)}>서버를 켜면 보입니다.</p>;
  return (
    <dl className="sv-res" ref={(el) => void (root.current = el)}>
      <dt>메모리</dt>
      <dd>{m?.memMb != null ? `${(m.memMb / 1024).toFixed(2) + 'GB'} / ${(server.maxRam / 1024).toFixed(2) + 'GB'}` : '…'}</dd>
      <dt>CPU</dt>
      <dd>{m?.cpu != null ? `${m.cpu}%` : '…'}</dd>
      <dt>켜진 시간</dt>
      <dd>{m?.uptimeSecs != null ? uptimeText(m.uptimeSecs) : '…'}</dd>
    </dl>
  );
}

// 접속 주소와 복사 버튼. 내 PC·내 IP 주소는 꺼져 있어도 보이고, 밖 주소는 열렸을 때만 보인다.
function AddressPanel({ server }: { server: Server }) {
  const [ip, setIp] = useState('');
  useEffect(() => {
    invoke<{ ok: boolean; ip?: string }>('server_local_ip').then(
      (r) => r.ok && r.ip && setIp(r.ip),
      () => {},
    );
  }, []);
  const outside = (on: boolean, s: OpenStatus | null) => (on && s?.state === 'open' ? s.address : null);
  const rows = [
    { label: '내 PC', address: `localhost:${server.port}` },
    { label: '내 IP 주소', address: ip && `${ip}:${server.port}` },
    { label: '밖의 친구', address: outside(server.upnp, server.upnpStatus) },
    { label: '밖의 친구 (playit)', address: outside(server.playit, server.playitStatus) },
  ];
  const copy = async (text: string) => showToast((await window.launcher.copyText(text)) ? '주소를 복사했어요.' : '복사하지 못했어요.', false);
  return (
    <ul className="sv-addr">
      {rows.map(({ label, address }) =>
        address ? (
          <li key={label}>
            <span className="versions">{label}</span>
            <code>{address}</code>
            <button type="button" className="link-button" aria-label={`${label} 주소 복사`} onClick={() => void copy(address)}>
              복사
            </button>
          </li>
        ) : null,
      )}
    </ul>
  );
}

export default function ConsoleTab({ server }: { server: Server }) {
  const [lines, setLines] = useState<string[]>([]);
  const [find, setFind] = useState('');
  const [text, setText] = useState('');
  const [tip, setTip] = useState(() => localStorage.getItem(FIREWALL_TIP) !== '1');
  const log = useRef<HTMLDivElement>(null);
  const stick = useRef(true); // 맨 아래를 따라가는 중인지 (위로 올리면 멈춘다)
  const history = useRef<string[]>([]);
  const cursor = useRef(-1);
  const id = server.id;
  const live = server.state === 'running' || server.state === 'starting';
  const canSend = server.state === 'running';

  // 쌓인 줄을 받고, 그 뒤 새 줄은 모아서 더한다
  useEffect(() => {
    let alive = true;
    let pending: string[] = [];
    setLines([]);
    stick.current = true;
    const flush = () => {
      if (!pending.length) return;
      const add = pending;
      pending = [];
      setLines((cur) => {
        const next = cur.length + add.length > MAX_LINES ? [...cur, ...add].slice(-MAX_LINES) : [...cur, ...add];
        return next;
      });
    };
    const timer = window.setInterval(flush, 100);
    if (!inTauri) return () => window.clearInterval(timer);
    const sub = listen<{ id: string; line: string }>('server:log', (e) => {
      if (e.payload.id === id) pending.push(e.payload.line);
    });
    // 이미 쌓인 줄을 받는다. 받는 동안 모인 줄은 그 안에 이미 들어 있으니 버리고, 그 뒤에 오는 줄부터 더한다.
    invoke<{ ok: boolean; lines?: string[] }>('server_log', { id })
      .then((r) => {
        if (!alive) return;
        pending = [];
        setLines((r.lines ?? []).slice(-MAX_LINES));
      })
      .catch(() => {
        if (alive) showToast('서버 로그를 불러오지 못했어요. 새 줄은 계속 보여 드려요.', true);
      });
    return () => {
      alive = false;
      window.clearInterval(timer);
      sub.then((off) => off());
    };
  }, [id]);

  // 맨 아래를 따라간다
  useEffect(() => {
    const el = log.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [lines, find]);

  const shown = useMemo(() => {
    const q = find.trim().toLowerCase();
    return q ? lines.filter((l) => l.toLowerCase().includes(q)) : lines;
  }, [lines, find]);

  const send = async () => {
    const cmd = text.trim();
    if (!cmd || !canSend) return;
    setText('');
    cursor.current = -1;
    if (history.current[0] !== cmd) history.current = [cmd, ...history.current].slice(0, 50);
    try {
      const r = await invoke<Reply>('server_command', { id, text: cmd });
      if (!r.ok) {
        showToast(r.error ?? '명령을 보내지 못했어요.', true);
        setText((cur) => cur || cmd); // 보내지 못했으니 입력한 글을 되돌린다
      }
    } catch {
      showToast('명령을 보내지 못했어요.', true);
      setText((cur) => cur || cmd);
    }
    stick.current = true;
  };

  const onKey = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      send();
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const h = history.current;
      if (!h.length) return;
      e.preventDefault();
      cursor.current = e.key === 'ArrowUp' ? Math.min(h.length - 1, cursor.current + 1) : Math.max(-1, cursor.current - 1);
      setText(cursor.current < 0 ? '' : h[cursor.current]);
    }
  };

  return (
    <div className="sv-console">
      <div className="sv-main">
        <div className="sv-tools">
          <label className="search-box">
            <Ico g={G.search} />
            <input type="search" value={find} placeholder="로그에서 찾기" aria-label="로그에서 찾기" onChange={(e) => setFind(e.target.value)} />
          </label>
          <button type="button" className="outline-button" disabled={!lines.length} onClick={async () => showToast((await window.launcher.copyText(lines.join('\n'))) ? '로그를 복사했어요.' : '복사하지 못했어요.', false)}>
            로그 복사
          </button>
        </div>
        <div
          className="sv-log"
          ref={log}
          role="log"
          aria-label="서버 콘솔"
          tabIndex={0}
          onScroll={(e) => {
            const el = e.currentTarget;
            stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
          }}
        >
          {shown.length === 0 ? (
            <p className="sv-log-empty">{find ? '맞는 줄이 없어요.' : live ? '서버를 켜는 중이에요…' : '서버가 꺼져 있어요. [시작]을 누르면 여기에 로그가 보여요.'}</p>
          ) : (
            shown.map((l, i) => (
              <div key={i} className={lineClass(l)}>
                {l || ' '}
              </div>
            ))
          )}
        </div>
        {tip && server.state === 'running' && (
          <p className="versions sv-tip m-rise" role="note">
            윈도우 방화벽 창이 뜨면 '개인 네트워크'를 허용하세요.
            <button
              type="button"
              className="link-button"
              onClick={() => {
                localStorage.setItem(FIREWALL_TIP, '1');
                setTip(false);
              }}
            >
              확인
            </button>
          </p>
        )}
        <div className="sv-send">
          <span aria-hidden="true">&gt;</span>
          <input className="text-input" value={text} disabled={!canSend} maxLength={256} placeholder={canSend ? '명령 입력 (예: say hi) · Enter로 보내기' : '서버가 켜져 있을 때 명령을 보낼 수 있어요'} aria-label="서버 명령" onChange={(e) => setText(e.target.value)} onKeyDown={onKey} />
          <button type="button" className="outline-button" disabled={!canSend || !text.trim()} onClick={send}>
            보내기
          </button>
        </div>
      </div>
      <aside className="sv-side" aria-label="서버 상태">
        <h3>서버 주소</h3>
        <AddressPanel server={server} />
        <h3 className="sv-side-gap">자원</h3>
        <ResourcePanel server={server} />
        <h3 className="sv-side-gap">접속자 {server.players.length}명</h3>
        {server.state === 'running' ? (
          server.players.length ? (
            <ul>
              {server.players.map((p) => (
                <li key={p}>{p}</li>
              ))}
            </ul>
          ) : (
            <p className="versions">아직 아무도 없어요.</p>
          )
        ) : (
          <p className="versions">서버를 켜면 보입니다.</p>
        )}
      </aside>
    </div>
  );
}
