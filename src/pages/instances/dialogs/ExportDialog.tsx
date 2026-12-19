// 인스턴스 내보내기 창: 형식(인스턴스 zip · CurseForge · Modrinth) · 이름 · 버전 · 담을 파일(트리) · 저장 위치.
// 파일은 Rust(game/instances/instance_export.rs)가 만든다. 월드·로그·스크린샷은 처음에 빠져 있고, 체크하면 담는다.
import { useEffect, useRef, useState } from 'react';
import { G, Ico } from '../../../components/Ico';
import { Dropdown } from '../../../components/Dropdown';
import { Switch } from '../../../components/Switch';
import { getExportTask, startExport, useExportTask } from '../../../lib/instances/exportStore';
import { invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import { useDialog } from '../parts';
import type { Instance, PatchNotes } from '../types';

type Format = 'zip' | 'curseforge' | 'modrinth';
interface Node {
  name: string;
  dir: boolean;
  def: boolean;
}
interface Result {
  ok: boolean;
  error?: string;
  canceled?: boolean;
  path?: string;
  files?: number;
  linked?: number;
  skipped?: number;
  unlinked?: string[];
  unlinkedCount?: number;
}
const FORMATS: { id: Format; title: string; sub: string }[] = [
  { id: 'zip', title: '인스턴스 zip', sub: '프리즘 런처 등' },
  { id: 'curseforge', title: 'CurseForge', sub: '모드팩 zip' },
  { id: 'modrinth', title: 'Modrinth', sub: '.mrpack' },
];

const join = (parent: string, name: string) => (parent ? `${parent}/${name}` : name);

export default function ExportDialog({ inst, open, onClose }: { inst: Instance; open: boolean; onClose: () => void }) {
  const ref = useDialog(open);
  const [format, setFormat] = useState<Format>('zip');
  const [name, setName] = useState(inst.name);
  const [version, setVersion] = useState('1.0.0');
  const [bundle, setBundle] = useState(false);
  const [notes, setNotes] = useState(''); // 바뀐 점 (M): 지난번 내보낸 때와 비교한 초안. 비어 있지 않으면 CHANGELOG.md로 담는다
  const [notesInfo, setNotesInfo] = useState('');
  const [dest, setDest] = useState('');
  const [cfReady, setCfReady] = useState(true);
  const [kids, setKids] = useState<Record<string, Node[]>>({}); // 폴더 → 안쪽 (''는 맨 위)
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [sel, setSel] = useState<Set<string>>(new Set());
  const [preset, setPreset] = useState('all'); // 담을 모드: all · server · client · custom
  const [presetBusy, setPresetBusy] = useState(false);
  const [phase, setPhase] = useState<'form' | 'run' | 'done'>('form');
  const running = useExportTask(); // 창을 닫았다 다시 열어도 진행 상황이 이어진다
  const progress = running ?? { text: '', percent: 0 };
  const [result, setResult] = useState<Result | null>(null);
  const [error, setError] = useState('');
  const shown = useRef(open);
  shown.current = open;

  // 열 때마다 처음 상태로
  useEffect(() => {
    if (!open) return;
    // 아직 만들고 있으면 처음 상태로 돌리지 않고 진행 상황을 보인다
    if (getExportTask()) {
      setPhase('run');
      return;
    }
    setFormat('zip');
    setName(inst.name);
    setVersion('1.0.0');
    setBundle(false);
    setNotes('');
    setNotesInfo('');
    setDest('');
    setKids({});
    setExpanded(new Set());
    setSel(new Set());
    setPreset('all');
    setPhase('form');
    setResult(null);
    setError('');
    let stale = false;
    invoke<{ ok: boolean; items?: Node[]; error?: string }>('inst_export_tree', { id: inst.id, rel: '' })
      .then((r) => {
        if (stale) return;
        if (!r.ok || !r.items) return setError(r.error ?? '파일 목록을 읽지 못했어요.');
        setKids({ '': r.items });
        setSel(new Set(r.items.filter((i) => i.def).map((i) => i.name)));
      })
      .catch((e) => !stale && setError(String(e)));
    invoke<PatchNotes>('inst_export_notes', { id: inst.id })
      .then((r) => {
        if (stale || !r.ok) return;
        setNotes(r.markdown ?? '');
        setNotesInfo(r.first ? '처음 내보내기라 비교할 것이 없어요. 적고 싶은 것을 적어 주세요' : r.markdown ? `지난번(${r.since || '이전'}) 내보낸 때와 비교해 만든 초안이에요. 고쳐 써도 돼요` : `지난번(${r.since || '이전'}) 내보낸 때와 모드가 같아요`);
      })
      .catch(() => {});
    invoke<{ curseforge: boolean }>('packs_providers')
      .then((r) => !stale && setCfReady(r.curseforge))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [open, inst.id, inst.name]);

  // ---- 파일 트리 ----
  const insideSel = (path: string) => {
    const parts = path.split('/');
    for (let i = 1; i <= parts.length; i++) if (sel.has(parts.slice(0, i).join('/'))) return true;
    return false;
  };
  const partial = (path: string) => !insideSel(path) && [...sel].some((s) => s.startsWith(`${path}/`));
  // 담을 모드 고르기: 모드 폴더만 바꾼다 (다른 폴더의 체크는 그대로)
  const applyPreset = async (p: string) => {
    setPreset(p);
    if (p === 'custom') return;
    setPresetBusy(true);
    try {
      let mods = kids.mods;
      if (!mods) {
        const r = await invoke<{ ok: boolean; items?: Node[] }>('inst_export_tree', { id: inst.id, rel: 'mods' }).catch(() => null);
        mods = r?.ok && r.items ? r.items : [];
        setKids((k) => ({ ...k, mods: mods! }));
      }
      const skip = new Set<string>();
      if (p !== 'all') {
        const s = await invoke<{ ok: boolean; client?: string[]; server?: string[]; error?: string }>('inst_export_sides', { id: inst.id }).catch(() => null);
        if (!s?.ok) {
          setPreset('custom');
          return setError(s?.error ?? '모드 정보를 읽지 못했어요.');
        }
        for (const n of (p === 'server' ? s.client : s.server) ?? []) skip.add(n);
      }
      setError('');
      setSel((prev) => {
        const next = new Set([...prev].filter((s) => s !== 'mods' && !s.startsWith('mods/')));
        if (!skip.size) next.add('mods');
        else for (const k of mods!) if (!skip.has(k.name)) next.add(`mods/${k.name}`);
        return next;
      });
    } finally {
      setPresetBusy(false);
    }
  };
  const toggle = (path: string) => {
    if (path === 'mods' || path.startsWith('mods/')) setPreset('custom');
    const next = new Set(sel);
    if (insideSel(path)) {
      if (next.has(path)) next.delete(path);
      else {
        // 체크된 위쪽 폴더를 풀어서, 이 파일만 빼고 나머지를 하나씩 체크해 둔다
        const parts = path.split('/');
        let at = parts.findIndex((_, i) => next.has(parts.slice(0, i + 1).join('/')));
        const top = parts.slice(0, at + 1).join('/');
        next.delete(top);
        for (; at < parts.length - 1; at++) {
          const parent = parts.slice(0, at + 1).join('/');
          for (const k of kids[parent] ?? []) if (k.name !== parts[at + 1]) next.add(join(parent, k.name));
        }
        for (const k of kids[parts.slice(0, -1).join('/')] ?? []) if (k.name !== parts[parts.length - 1]) next.add(join(parts.slice(0, -1).join('/'), k.name));
      }
    } else {
      for (const s of [...next]) if (s.startsWith(`${path}/`)) next.delete(s);
      next.add(path);
    }
    setSel(next);
  };
  const expand = async (path: string) => {
    const next = new Set(expanded);
    if (next.has(path)) next.delete(path);
    else {
      next.add(path);
      if (!kids[path]) {
        const r = await invoke<{ ok: boolean; items?: Node[] }>('inst_export_tree', { id: inst.id, rel: path }).catch(() => null);
        if (r?.ok && r.items) setKids((k) => ({ ...k, [path]: r.items! }));
      }
    }
    setExpanded(next);
  };
  const rows = (parent: string, depth: number): React.ReactNode =>
    (kids[parent] ?? []).map((n) => {
      const path = join(parent, n.name);
      const on = insideSel(path);
      const part = partial(path);
      return (
        <div key={path}>
          <div className="ex-row" style={{ paddingLeft: 8 + depth * 20 }}>
            {n.dir ? (
              <button type="button" className="ex-chev" aria-expanded={expanded.has(path)} aria-label={`${n.name} 펼치기`} onClick={() => expand(path)}>
                <Ico g={expanded.has(path) ? G.chevDown : G.right} />
              </button>
            ) : (
              <span className="ex-chev"></span>
            )}
            <label>
              <input type="checkbox" checked={on} ref={(el) => {
                  if (el) el.indeterminate = part;
                }} disabled={phase !== 'form'} onChange={() => toggle(path)} />
              <span>{n.name}</span>
            </label>
          </div>
          {n.dir && expanded.has(path) && (kids[path] ? rows(path, depth + 1) : <p className="versions ex-wait">읽는 중…</p>)}
        </div>
      );
    });

  const pick = async () => {
    const r = await invoke<{ ok: boolean; canceled?: boolean; path?: string }>('inst_export_pick', { name, version, format }).catch(() => null);
    if (!r?.ok || !r.path) return '';
    setDest(r.path);
    return r.path;
  };
  // 형식을 바꾸면 확장자가 달라지므로 저장 위치를 다시 고르게 한다
  const chooseFormat = (f: Format) => {
    if (f === format) return;
    setFormat(f);
    setDest('');
  };

  const run = async () => {
    const to = dest || (await pick()); // 아직 안 골랐으면 여기서 저장할 곳을 묻는다
    if (!to) return;
    setPhase('run');
    setError('');
    const r: Result = await startExport(name, { id: inst.id, opts: { format, name, version, paths: [...sel], bundle, dest: to, notes } });
    setResult(r);
    if (!r.ok) setError(r.error ?? '내보내지 못했어요.');
    setPhase(r.ok ? 'done' : 'form');
    if (!shown.current) showToast(r.ok ? '내보냈어요.' : (r.error ?? '내보내지 못했어요.'), !r.ok);
  };

  const linkKind = format !== 'zip';
  // 왜 안 눌리는지 (버튼 옆에 적는다)
  const missing = phase !== 'form' || !kids[''] ? '' : !sel.size ? '담을 파일을 하나 이상 골라 주세요.' : name.trim() === '' ? '이름을 적어 주세요.' : format !== 'zip' && version.trim() === '' ? '버전을 적어 주세요.' : '';
  const canRun = phase === 'form' && Boolean(kids['']) && missing === '';
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog ex-dialog" aria-labelledby="ex-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="ex-title">인스턴스 내보내기</h2>
        {phase === 'done' && result?.ok ? (
          <div className="m-step ex-step" key="done">
            <p className="ex-done">
              <Ico g={G.check} />
              내보냈어요
            </p>
            <p className="versions">
              {result.path}
              <br />
              파일 {result.files}개를 담았어요{result.linked ? ` · 모드 ${result.linked}개는 주소만 적었어요` : ''}
              {result.skipped ? ` · 못 읽은 ${result.skipped}개는 뺐어요` : ''}
            </p>
            {result.unlinkedCount ? (
              <p className="versions" title={(result.unlinked ?? []).join('\n')}>
                인터넷에서 못 찾은 모드 {result.unlinkedCount}개는 파일째 담았어요 (그만큼 커져요)
                {result.unlinked?.length ? `: ${result.unlinked.slice(0, 3).join(', ')}${result.unlinkedCount > 3 ? ' 외' : ''}` : ''}
              </p>
            ) : null}
            <div className="logout-foot">
              <button type="button" className="secondary-button" onClick={() => invoke('inst_export_show', { path: result.path })}>
                폴더에서 보기
              </button>
              <button type="button" className="outline-button inst-primary" onClick={onClose}>
                닫기
              </button>
            </div>
          </div>
        ) : (
          <>
            <div className="ex-block">
              <span className="ex-label">내보낼 형식</span>
              <div className="ex-formats" role="radiogroup" aria-label="내보낼 형식">
                {FORMATS.map((f) => {
                  const off = f.id === 'curseforge' && !cfReady;
                  return (
                    <button key={f.id} type="button" role="radio" aria-checked={format === f.id} className={`ex-tile${format === f.id ? ' on' : ''}`} disabled={off || phase === 'run'} title={off ? '지금은 CurseForge를 쓸 수 없어요' : undefined} onClick={() => chooseFormat(f.id)}>
                      <strong>{f.title}</strong>
                      <small>{f.sub}</small>
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="ex-two">
              <label className="ex-block">
                <span className="ex-label">이름</span>
                <input className="text-input" value={name} maxLength={60} disabled={phase === 'run'} onChange={(e) => setName(e.target.value)} />
              </label>
              {linkKind && (
                <label className="ex-block ex-ver">
                  <span className="ex-label">버전</span>
                  <input className="text-input" value={version} maxLength={40} disabled={phase === 'run'} onChange={(e) => setVersion(e.target.value)} />
                </label>
              )}
            </div>
            <div className="ex-block">
              <span className="ex-label">
                담을 파일 <small>모드팩에 필요한 폴더만 체크돼 있어요. 월드·로그·캐시는 빠져 있어요</small>
              </span>
              {kids['']?.some((n) => n.name === 'mods' && n.dir) && (
                <div className="ex-preset">
                  <small id="ex-preset-l">담을 모드</small>
                  <Dropdown
                    value={preset}
                    onChange={applyPreset}
                    labelledBy="ex-preset-l"
                    disabled={phase === 'run' || presetBusy}
                    options={[
                      { value: 'all', label: '모든 모드' },
                      { value: 'server', label: '서버용 (클라이언트 전용 모드 뺌)' },
                      { value: 'client', label: '클라이언트용 (서버 전용 모드 뺌)' },
                      { value: 'custom', label: '직접 고르기' },
                    ]}
                  />
                </div>
              )}
              <div className="ex-tree">{error && !kids[''] ? <p className="versions bad" role="alert">{error}</p> : kids[''] ? rows('', 0) : <p className="versions ex-wait">읽는 중…</p>}</div>
            </div>
            {linkKind && (
              <div className="ex-bundle">
                <span>
                  <strong>모드 파일도 직접 담기</strong>
                  <small>끄면 {format === 'curseforge' ? 'CurseForge' : 'Modrinth'}에 있는 모드는 주소만 적어서 파일이 훨씬 작아져요</small>
                </span>
                <Switch label="모드 파일도 직접 담기" checked={bundle} disabled={phase === 'run'} onChange={setBundle} />
              </div>
            )}
            <label className="ex-block">
              <span className="ex-label">
                바뀐 점 <small>{notesInfo || '내보낼 파일에 CHANGELOG.md로 같이 담아요'}</small>
              </span>
              <textarea className="text-input ex-notes" value={notes} rows={5} maxLength={20000} disabled={phase === 'run'} placeholder="## 추가&#10;- 모드 이름 · 버전" onChange={(e) => setNotes(e.target.value)} />
            </label>
            {notes.trim() && (
              <div className="ex-notes-foot">
                <button type="button" className="link-button" onClick={() => void window.launcher.copyText(notes).then(() => showToast('바뀐 점을 복사했어요.'))}>
                  바뀐 점 복사
                </button>
              </div>
            )}
            <div className="ex-block">
              <span className="ex-label">저장 위치</span>
              <div className="ex-path">
                <input className="text-input" value={dest} readOnly placeholder="비워 두면 내보낼 때 물어봐요" aria-label="저장 위치" />
                {dest && phase !== 'run' && (
                  <button type="button" className="ex-clear" aria-label="저장 위치 지우기" onClick={() => setDest('')}>
                    <Ico g={''} />
                  </button>
                )}
                <button type="button" className="outline-button ex-pick" aria-label="저장할 곳 고르기" title="저장할 곳 고르기" disabled={phase === 'run'} onClick={() => void pick()}>
                  <Ico g={G.folder} />
                </button>
              </div>
            </div>
            {error && kids[''] && (
              <p className="versions bad" role="alert">
                {error}
              </p>
            )}
            {phase === 'run' && (
              <div className="ex-progress" role="status">
                <span>
                  {progress.text} {progress.percent}%
                </span>
                <div className="inst-progress-bar">
                  <div className="inst-progress-fill" style={{ transform: `scaleX(${progress.percent / 100})` }} />
                </div>
              </div>
            )}
            <div className="logout-foot">
              <p className="versions foot-note" role="status">
                {missing}
              </p>
              <button type="button" className="secondary-button" onClick={onClose}>
                {phase === 'run' ? '닫기 (계속 만들어요)' : '취소'}
              </button>
              <button type="button" className="outline-button inst-primary" disabled={!canRun} onClick={run}>
                내보내기
              </button>
            </div>
          </>
        )}
      </div>
    </dialog>
  );
}
