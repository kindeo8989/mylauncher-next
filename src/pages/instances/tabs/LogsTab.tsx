// 인스턴스 화면의 "로그" 칸: [기록 | 성능]. 기록은 이 인스턴스의 게임 로그·충돌 보고서와 런처 기록을 골라 본다. 성능은 PerfPanel. 게임이 켜져 있으면 최근 로그를 2초마다 다시 읽는다.
// 파일은 Rust game/instances/instance_logs.rs가 읽는다 (끝부분만, 비밀 글자는 가림).
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { Dropdown } from '../../../components/Dropdown';
import { G, Ico } from '../../../components/Ico';
import { EmptyState } from '../../../components/EmptyState';
import { getLogLines, subscribeLog } from '../../../lib/logStore';
import { newsDate } from '../../../lib/news/newsFeed';
import { instanceBusy, useGameRuns } from '../../../lib/play/gameRuns';
import { inTauri, invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import PerfPanel from '../cards/PerfPanel';
import type { Instance } from '../types';

interface LogFile {
  name: string;
  kind: 'log' | 'crash';
  mtimeMs: number;
  size: number;
}
type Level = '' | 'warn' | 'error';
type Show = 'all' | 'warn' | 'error';
const LAUNCHER = 'launcher'; // 런처 기록 (파일이 아니다)
const MAX_LINES = 4000;

const keyOf = (f: LogFile) => `${f.kind}:${f.name}`;
const isLatest = (f: LogFile) => f.kind === 'log' && f.name === 'latest.log';
function label(f: LogFile) {
  const d = new Date(f.mtimeMs);
  const when = `${newsDate(`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`)} ${d.toLocaleTimeString('ko-KR', { hour: '2-digit', minute: '2-digit', hour12: false })}`;
  if (isLatest(f)) return `최근 게임 로그 · ${when}`;
  if (f.kind === 'crash') return `충돌 보고서 · ${when}`;
  return `${f.name.replace(/\.log(\.gz)?$/i, '')} · ${when}`;
}

// 줄마다 경고·오류인지 본다. 오류 뒤에 이어지는 자세한 줄("at …", "Caused by")은 앞줄을 따른다
function levels(lines: string[]): Level[] {
  let last: Level = '';
  return lines.map((t) => {
    if (/[[/](ERROR|FATAL)\]/.test(t)) last = 'error';
    else if (/[[/]WARN\]/.test(t)) last = 'warn';
    else if (/^\[[^\]]*\d\d:\d\d/.test(t) || !/^(\s+(at |\.\.\. )|Caused by:|[\w.$]+(Exception|Error)\b)/.test(t)) last = '';
    return last;
  });
}

const listenNothing = () => () => {};

export function LogsTab({ inst, active: shown, start }: { inst: Instance; active: boolean; start: string }) {
  const id = inst.id;
  const [view, setView] = useState<'log' | 'perf'>(start === 'perf' ? 'perf' : 'log');
  const active = shown && view === 'log'; // 성능을 볼 때는 로그를 읽지 않는다
  const [files, setFiles] = useState<LogFile[] | null>(null);
  const [picked, setPicked] = useState(start === LAUNCHER ? LAUNCHER : ''); // 비면 가장 알맞은 것
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [query, setQuery] = useState('');
  const [show, setShow] = useState<Show>('all');
  // 숨어 있을 때는 런처 로그 새 줄을 듣지 않는다 (게임이 켜지는 동안 숨은 칸이 계속 다시 그리지 않게)
  const launcherLines = useSyncExternalStore(active ? subscribeLog : listenNothing, getLogLines);
  const running = instanceBusy(id, useGameRuns()); // 이 인스턴스의 게임이 켜지고 꺼질 때 로그 목록을 다시 읽는다
  const box = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true); // 맨 아래를 보고 있을 때만 새 줄을 따라간다

  const loadList = useCallback(
    () =>
      invoke<{ ok: boolean; error?: string; files?: LogFile[] }>('inst_logs_list', { id })
        .then((r) => (r.ok ? setFiles(r.files ?? []) : setError(r.error ?? '로그 목록을 읽지 못했어요.')))
        .catch((e) => setError(String(e))),
    [id],
  );
  useEffect(() => {
    if (active && inTauri) loadList();
  }, [active, running, loadList]);

  const value = picked || (files?.length ? keyOf(files.find(isLatest) ?? files[0]) : LAUNCHER);
  const file = files?.find((f) => keyOf(f) === value) ?? null;
  const kind = file?.kind;
  const name = file?.name;
  const wanted = useRef(''); // 지금 보려는 파일 (늦게 온 옛 응답을 버리는 데 쓴다)
  wanted.current = `${id}|${kind}|${name}`;
  const load = useCallback(async () => {
    if (!kind || !name) return;
    const mine = `${id}|${kind}|${name}`;
    const r = await invoke<{ ok: boolean; error?: string; text?: string }>('inst_logs_read', { id, kind, name }).catch((e) => ({ ok: false, error: String(e), text: undefined }));
    if (wanted.current !== mine) return; // 그 사이 파일·인스턴스가 바뀌었으면 버린다
    setError(r.ok ? '' : (r.error ?? '로그를 읽지 못했어요.'));
    if (r.ok) setText(r.text ?? '');
  }, [id, kind, name]);
  useEffect(() => {
    setText(null);
    setError('');
    atBottom.current = true;
  }, [kind, name, value]);
  useEffect(() => {
    if (!active || !inTauri) return;
    load();
    if (!running || name !== 'latest.log') return;
    const t = setInterval(load, 2000);
    return () => clearInterval(t);
  }, [active, running, name, load]);

  const all = useMemo(() => {
    const src = value === LAUNCHER ? launcherLines.map((l) => l.text) : (text ?? '').replace(/\r/g, '').replace(/\n$/, '').split('\n');
    const lv = levels(src);
    return src.map((t, n) => ({ t, lv: lv[n] }));
  }, [value, launcherLines, text]);
  const q = query.trim().toLowerCase();
  const lines = useMemo(() => all.filter((l) => (show === 'all' || l.lv === 'error' || (show === 'warn' && l.lv === 'warn')) && (!q || l.t.toLowerCase().includes(q))).slice(-MAX_LINES), [all, show, q]);
  const empty = value === LAUNCHER ? !launcherLines.length : text !== null && !text.trim();

  useLayoutEffect(() => {
    const el = box.current;
    if (el && atBottom.current) el.scrollTop = el.scrollHeight;
  }, [lines, active]);

  const copy = async () => {
    const ok = await window.launcher.copyText(`${lines.map((l) => l.t).join('\n')}\n`).catch(() => false);
    showToast(ok ? '보이는 로그를 복사했어요.' : '복사하지 못했어요.', !ok);
  };

  const views = (
    <div className="lg-show lg-views" role="group" aria-label="볼 것">
      {(
        [
          ['log', '게임 기록'],
          ['perf', '성능'],
        ] as ['log' | 'perf', string][]
      ).map(([v, l]) => (
        <button key={v} type="button" className={view === v ? 'on' : ''} aria-pressed={view === v} onClick={() => setView(v)}>
          {l}
        </button>
      ))}
    </div>
  );
  if (view === 'perf')
    return (
      <div className="lg">
        <div className="lg-tool">{views}</div>
        <PerfPanel inst={inst} active={shown} />
      </div>
    );

  return (
    <div className="lg">
      <div className="lg-tool">
        {views}
        <span id="lg-file" className="sr-only">
          볼 로그
        </span>
        <Dropdown value={value} onChange={setPicked} labelledBy="lg-file" options={[...(files ?? []).map((f) => ({ value: keyOf(f), label: label(f) })), { value: LAUNCHER, label: '런처 기록' }]} />
        <label className="search-box">
          <Ico g={G.search} />
          <input type="search" value={query} placeholder="로그에서 찾기" aria-label="로그에서 찾기" onChange={(e) => setQuery(e.target.value)} />
        </label>
        <div className="lg-show" role="group" aria-label="보기">
          {(
            [
              ['all', '모두'],
              ['warn', '경고·오류'],
              ['error', '오류만'],
            ] as [Show, string][]
          ).map(([v, l]) => (
            <button key={v} type="button" className={show === v ? 'on' : ''} aria-pressed={show === v} onClick={() => setShow(v)}>
              {l}
            </button>
          ))}
        </div>
        <button type="button" className="fm-sq" title="다시 읽기" aria-label="다시 읽기" onClick={() => (loadList(), load())}>
          <Ico g={G.refresh} />
        </button>
        <button type="button" className="fm-sq" title="보이는 로그 복사" aria-label="보이는 로그 복사" disabled={!lines.length || empty} onClick={copy}>
          <Ico g={G.copy} />
        </button>
        <button type="button" className="fm-sq" title="로그 폴더 열기" aria-label="로그 폴더 열기" onClick={() => invoke('inst_logs_open_folder', { id })}>
          <Ico g={G.folder} />
        </button>
      </div>
      <div
        className="lg-box"
        ref={box}
        tabIndex={0}
        role="log"
        aria-live="off"
        aria-label="로그"
        onScroll={(e) => {
          const el = e.currentTarget;
          atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
        }}
      >
        {error ? (
          <p className="versions bad" role="alert">{error}</p>
        ) : value !== LAUNCHER && text === null ? (
          <p className="versions">읽는 중…</p>
        ) : empty ? (
          <EmptyState icon={G.log} title="아직 기록이 없어요">
            <p className="versions">{value === LAUNCHER ? '게임을 시작하거나 모드를 받으면 여기에 과정이 적혀요.' : '게임을 켜면 여기에 기록이 쌓여요.'}</p>
          </EmptyState>
        ) : lines.length ? (
          lines.map((l, n) => (
            <div key={n} className={l.lv || undefined}>
              {l.t || ' '}
            </div>
          ))
        ) : (
          <p className="versions">맞는 줄이 없어요.</p>
        )}
      </div>
    </div>
  );
}
