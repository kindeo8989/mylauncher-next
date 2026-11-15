// 인스턴스 화면: 인스턴스 목록, 새 인스턴스 만들기(버전·모드 로더 고르기), 모드팩 찾기(Modrinth·CurseForge)·파일 불러오기.
// 이 화면은 처음부터 React로 만들었다 (기존 화면 코드 public/legacy를 쓰지 않는다).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';

type Loader = 'vanilla' | 'forge' | 'neoforge' | 'fabric' | 'quilt';
const LOADERS: { id: Loader; label: string }[] = [
  { id: 'vanilla', label: '바닐라' },
  { id: 'forge', label: 'Forge' },
  { id: 'neoforge', label: 'NeoForge' },
  { id: 'fabric', label: 'Fabric' },
  { id: 'quilt', label: 'Quilt' },
];
const loaderLabel = (id: string) => LOADERS.find((l) => l.id === id)?.label ?? id;
// 그림 없는 인스턴스 아이콘 자리에 쓰는 로더 글자

// 그림이 있으면 그 그림, 서버 인스턴스는 서버 사진, 그 밖에는 아무것도 그리지 않는다
// (글자 한 개를 넣은 빈 상자는 정보가 없다. 모드 로더는 제목 아래 줄에 이미 적혀 있다)
function InstIcon({ icon, server, name }: { icon: string | null; server?: boolean; name?: string }) {
  const src = icon ?? (server ? 'images/home/1.webp' : null);
  if (src) return <img className="inst-icon" src={src} alt="" loading="lazy" />;
  // 그림이 없는 인스턴스: 이름 첫 글자를 담은 조용한 칸 (제목이 홀로 떠 보이지 않게)
  const letter = name?.trim().charAt(0).toUpperCase();
  if (!letter) return null;
  return (
    <span className="inst-icon inst-letter" aria-hidden="true">
      {letter}
    </span>
  );
}

// 카드의 덜 쓰는 도구(폴더 열기·이름 바꾸기·지우기)를 묶은 "⋯" 메뉴. 바깥을 누르거나 Esc를 누르면 닫힌다.
function CardMenu({ items }: { items: { label: string; danger?: boolean; disabled?: boolean; onClick: () => void }[] }) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLSpanElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    focusFirstItem(menu.current); // 열리면 첫 항목으로 (화살표로 옮겨 다닐 수 있게)
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      trigger.current?.focus(); // 닫으면 메뉴를 연 버튼으로 돌아간다
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);
  return (
    <span className="inst-menu-wrap" ref={wrap}>
      <button ref={trigger} className="icon-button" type="button" title="더 보기" aria-label="더 보기" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="icon" aria-hidden="true">
          {''}
        </span>
      </button>
      {open && (
        <div ref={menu} className="inst-menu" role="menu" onKeyDown={onMenuKeyDown}>
          {items.map((it) => (
            <button
              key={it.label}
              type="button"
              role="menuitem"
              className={it.danger ? 'danger' : undefined}
              disabled={it.disabled}
              onClick={() => {
                setOpen(false);
                it.onClick();
              }}
            >
              {it.label}
            </button>
          ))}
        </div>
      )}
    </span>
  );
}

interface PackSource {
  provider: string;
  projectId: string;
  versionId: string;
  versionName: string;
  title: string;
}
interface Instance {
  id: string;
  name: string;
  mcVersion: string;
  loader: Loader;
  loaderVersion: string;
  managed: string | null;
  source: PackSource | null;
  icon: string | null;
  installed: boolean;
  locked: boolean;
  manualCount: number;
}
interface ListResult {
  ok: boolean;
  error?: string;
  active?: string;
  instances?: Instance[];
  created?: string;
}
interface McVersion {
  id: string;
  type: string;
}
interface LoaderVersion {
  version: string;
  recommended: boolean;
}
interface Hit {
  id: string;
  title: string;
  description: string;
  icon: string | null;
  downloads: number;
  author: string | null;
}
interface PackVersion {
  id: string;
  name: string;
  number: string;
  mc: string[];
  loaders: string[];
  date: string;
}
interface Manual {
  name: string;
  folder: string;
  url: string | null;
}
interface PackState {
  state: 'running' | 'done' | 'error';
  error?: string;
  result?: { instanceId: string; name: string; manual: Manual[]; gameNote?: string | null };
  // 받는 중: 어느 인스턴스인지(아직 만들기 전이면 null), 이름, 지금 하는 일, 퍼센트(모르면 null), 속도·남은 시간
  instanceId?: string | null;
  name?: string;
  text?: string;
  percent?: number | null;
  detail?: string;
}
interface Installing {
  id: string | null;
  name: string;
  text: string;
  percent: number | null;
  detail: string;
}

// 설치 진행 막대: 퍼센트를 모르면(준비·푸는 중) 흐르는 막대
function InstallProgress({ p }: { p: Installing }) {
  return (
    <div className="inst-progress">
      <div className="inst-progress-text">
        {/* 단계 글자만 읽어 준다 (파일 이름 줄·취소 버튼까지 읽으면 너무 시끄럽다) */}
        <span role="status">
          {p.text}
          {p.percent !== null ? ` ${p.percent}%` : '…'}
        </span>
        <span className="versions">{p.detail}</span>
      </div>
      <div className={p.percent === null ? 'inst-progress-bar unknown' : 'inst-progress-bar'}>
        <div className="inst-progress-fill" style={p.percent === null ? undefined : { transform: `scaleX(${p.percent / 100})` }} />
      </div>
      <button className="link-button" type="button" onClick={() => invoke('game_cancel')}>
        취소
      </button>
    </div>
  );
}
interface UpdateInfo {
  ok: boolean;
  tracked?: boolean;
  hasUpdate?: boolean;
  latest?: { id: string; name: string | null; number: string | null };
  error?: string;
  // 서버 인스턴스: 서버 모드 목록과 비교해 새로 받을 모드 수와 크기
  serverCount?: number;
  serverBytes?: number;
}

const count = (n: number) => (n >= 1_000_000 ? `${(n / 1_000_000).toFixed(1)}M` : n >= 1000 ? `${Math.round(n / 1000)}K` : String(n));

function useDialog(open: boolean) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal();
    if (!open && d.open) d.close();
  }, [open]);
  return ref;
}

// ---- 확인·이름 묻기 창 ----
// 브라우저 기본 창(confirm·prompt)은 "localhost의 메시지"라는 제목에 테마도 안 맞고 화면 전체를 멈춘다. 그래서 런처 창 모양으로 묻는다.
interface Ask {
  title: string;
  text: string;
  okLabel: string;
  danger?: boolean;
  input?: string; // 있으면 글자 칸을 보여 준다 (이름 바꾸기)
  resolve: (value: string | null) => void; // 확인이면 글자(없으면 ''), 취소면 null
}
function AskDialog({ ask, onDone }: { ask: Ask | null; onDone: () => void }) {
  const ref = useDialog(ask !== null);
  const [value, setValue] = useState('');
  useEffect(() => {
    if (ask) setValue(ask.input ?? '');
  }, [ask]);
  const finish = (result: string | null) => {
    ask?.resolve(result);
    onDone();
  };
  const okDisabled = ask?.input !== undefined && value.trim() === '';
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog inst-ask" aria-labelledby="inst-ask-title" onClose={() => ask && finish(null)}>
      <form
        className="notice-dialog-body"
        onSubmit={(e) => {
          e.preventDefault();
          if (!okDisabled) finish(ask?.input !== undefined ? value.trim() : '');
        }}
      >
        <h2 id="inst-ask-title">{ask?.title}</h2>
        {ask?.text && <p className="versions">{ask.text}</p>}
        {ask?.input !== undefined && (
          <input className="text-input" value={value} maxLength={60} aria-label={ask.title} autoFocus onChange={(e) => setValue(e.target.value)} />
        )}
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => finish(null)}>
            취소
          </button>
          <button className={ask?.danger ? 'danger-button' : 'outline-button inst-primary'} type="submit" disabled={okDisabled}>
            {ask?.okLabel}
          </button>
        </div>
      </form>
    </dialog>
  );
}

// ---- 새 인스턴스 만들기 ----
function CreateDialog({ open, onClose, onCreated }: { open: boolean; onClose: () => void; onCreated: (r: ListResult) => void }) {
  const ref = useDialog(open);
  const [name, setName] = useState('');
  const [versions, setVersions] = useState<McVersion[]>([]);
  const [snapshots, setSnapshots] = useState(false);
  const [query, setQuery] = useState(''); // 버전 찾기 칸 (목록이 100개가 넘어서)
  const [mc, setMc] = useState('');
  const [loader, setLoader] = useState<Loader>('vanilla');
  const [loaderVersions, setLoaderVersions] = useState<LoaderVersion[]>([]);
  const [lv, setLv] = useState('');
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);

  // 열 때 마인크래프트 버전 목록을 받는다
  useEffect(() => {
    if (!open || versions.length) return;
    setNote('버전 목록을 받는 중...');
    invoke<{ ok: boolean; error?: string; versions?: McVersion[]; latest?: { release: string } }>('versions_minecraft')
      .then((r) => {
        if (!r.ok || !r.versions) return setNote(r.error ?? '버전 목록을 받지 못했어요.');
        setVersions(r.versions);
        setMc(r.latest?.release ?? r.versions[0]?.id ?? '');
        setNote('');
      })
      .catch((e) => setNote(String(e)));
  }, [open, versions.length]);

  // 마인크래프트 버전이나 로더를 바꾸면 로더 버전 목록을 다시 받는다
  useEffect(() => {
    setLoaderVersions([]);
    setLv('');
    if (!open || loader === 'vanilla' || !mc) return;
    let stale = false;
    setNote(`${loaderLabel(loader)} 버전 목록을 받는 중...`);
    invoke<{ ok: boolean; error?: string; versions?: LoaderVersion[] }>('versions_loader', { loader, mcVersion: mc })
      .then((r) => {
        if (stale) return;
        if (!r.ok || !r.versions) return setNote(r.error ?? '목록을 받지 못했어요.');
        setLoaderVersions(r.versions);
        setLv((r.versions.find((v) => v.recommended) ?? r.versions[0])?.version ?? '');
        setNote(r.versions.length ? '' : `마인크래프트 ${mc}에서 쓸 수 있는 ${loaderLabel(loader)} 버전이 없어요.`);
      })
      .catch((e) => !stale && setNote(String(e)));
    return () => {
      stale = true;
    };
  }, [open, loader, mc]);

  // 버전 찾기에 맞는 버전이 있으면 그중 첫 번째(가장 새것)를 바로 고른다 (지금 고른 버전이 이미 맞으면 그대로)
  useEffect(() => {
    const q = query.trim();
    if (!q || mc.includes(q)) return;
    const first = versions.find((v) => (v.type === 'release' || (snapshots && v.type === 'snapshot')) && v.id.includes(q));
    if (first) setMc(first.id);
  }, [query, versions, snapshots, mc]);

  const shown = useMemo(() => {
    const q = query.trim();
    return versions.filter((v) => v.id === mc || ((v.type === 'release' || (snapshots && v.type === 'snapshot')) && (!q || v.id.includes(q))));
  }, [versions, snapshots, mc, query]);
  const ready = name.trim() !== '' && mc !== '' && (loader === 'vanilla' || lv !== '') && !busy;
  // 만들기가 왜 안 눌리는지 한 줄로 알려 준다 (받는 중 안내가 있으면 그것을 먼저 보여 준다)
  const why = busy ? '' : name.trim() === '' ? '이름을 적으면 만들 수 있어요.' : mc === '' ? '마인크래프트 버전을 골라 주세요.' : loader !== 'vanilla' && lv === '' ? `${loaderLabel(loader)} 버전을 골라 주세요.` : '';
  const status = note || why;

  const create = async () => {
    setBusy(true);
    try {
      const r = await invoke<ListResult>('instance_create', { name, mcVersion: mc, loader, loaderVersion: loader === 'vanilla' ? '' : lv });
      if (!r.ok) return setNote(r.error ?? '만들지 못했어요.');
      setName('');
      onCreated(r);
      onClose();
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog" aria-labelledby="inst-create-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="inst-create-title">새 인스턴스</h2>
        <label className="inst-field">
          <span>이름</span>
          <input className="text-input" value={name} maxLength={60} placeholder="예: 친구들과 바닐라" onChange={(e) => setName(e.target.value)} />
        </label>
        <div className="inst-field">
          <span id="inst-mc-label">마인크래프트 버전</span>
          {/* 고른 버전(왼쪽)과 목록을 줄이는 찾기 칸(오른쪽, 돋보기)을 한 줄에 둔다. 두 칸이 위아래로 있으면 입력 칸이 두 개처럼 보여 헷갈린다 */}
          <div className="inst-version-row">
          <select className="inst-select" value={mc} onChange={(e) => setMc(e.target.value)} aria-labelledby="inst-mc-label">
            {shown.map((v) => (
              <option key={v.id} value={v.id}>
                {v.id}
                {v.type === 'snapshot' ? ' (테스트 버전)' : ''}
              </option>
            ))}
          </select>
          <label className="search-box inst-version-search">
            <span className="icon" aria-hidden="true">{''}</span>
            <input type="search" value={query} placeholder="찾기 (예: 1.20)" aria-label="마인크래프트 버전 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
          </div>
        </div>
        <label className="inst-check">
          <input type="checkbox" checked={snapshots} onChange={(e) => setSnapshots(e.target.checked)} />
          <span>테스트 버전도 보기</span>
        </label>
        <div className="inst-field">
          <span>모드 로더</span>
          <div className="filter-chips inst-loaders" role="group" aria-label="모드 로더">
            {LOADERS.map((l) => (
              <button key={l.id} type="button" className={l.id === loader ? 'filter-chip active' : 'filter-chip'} aria-pressed={l.id === loader} onClick={() => setLoader(l.id)}>
                {l.label}
              </button>
            ))}
          </div>
        </div>
        {loader !== 'vanilla' && (
          <label className="inst-field">
            <span>{loaderLabel(loader)} 버전</span>
            <select className="inst-select" value={lv} onChange={(e) => setLv(e.target.value)} disabled={!loaderVersions.length}>
              {loaderVersions.map((v) => (
                <option key={v.version} value={v.version}>
                  {v.version}
                  {v.recommended ? ' (추천)' : ''}
                </option>
              ))}
            </select>
          </label>
        )}
        <p className="versions inst-note" role="status" hidden={!status}>
          {status}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={!ready} onClick={create}>
            만들기
          </button>
        </div>
      </div>
    </dialog>
  );
}

// ---- 모드팩 찾기 ----
function PackDialog({ open, onClose, onStarted }: { open: boolean; onClose: () => void; onStarted: (title: string) => void }) {
  const ref = useDialog(open);
  const [providers, setProviders] = useState<{ curseforge: boolean; curseforgeKeyFile: string }>({ curseforge: false, curseforgeKeyFile: '' });
  const [provider, setProvider] = useState<'modrinth' | 'curseforge' | 'ftb'>('modrinth');
  const [query, setQuery] = useState('');
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [picked, setPicked] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<PackVersion[]>([]);
  const [version, setVersion] = useState('');
  const seq = useRef(0);

  useEffect(() => {
    if (open) invoke<{ curseforge: boolean; curseforgeKeyFile: string }>('packs_providers').then(setProviders).catch(() => {});
  }, [open]);

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      setNote('찾는 중...');
      try {
        const r = await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('packs_search', { provider, query, offset });
        if (mine !== seq.current) return;
        if (!r.ok || !r.hits) {
          setNote(r.error ?? '찾지 못했어요.');
          if (!offset) setHits([]);
          return;
        }
        setHits((old) => (offset ? [...old, ...r.hits!] : r.hits!));
        setTotal(r.total ?? 0);
        setNote(r.hits.length || offset ? '' : '찾는 모드팩이 없어요.');
      } catch (e) {
        if (mine === seq.current) setNote(String(e));
      }
    },
    [provider, query],
  );

  // 열 때·곳을 바꿀 때·검색어를 고칠 때(0.4초 뒤) 다시 찾는다
  useEffect(() => {
    if (!open) return;
    setPicked(null);
    // CurseForge 열쇠가 없으면 찾아봐야 같은 안내가 오류로 한 번 더 나온다: 찾지 않고 위의 안내 한 줄만 둔다
    if (provider === 'curseforge' && !providers.curseforge) {
      setHits([]);
      setNote('');
      return;
    }
    const t = setTimeout(() => search(0), 400);
    return () => clearTimeout(t);
  }, [open, search, provider, providers.curseforge]);

  const pick = async (h: Hit) => {
    setPicked(h);
    setVersions([]);
    setVersion('');
    setNote('버전 목록을 받는 중...');
    try {
      const r = await invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider, projectId: h.id });
      if (!r.ok || !r.versions?.length) return setNote(r.error ?? '받을 수 있는 버전이 없어요.');
      setVersions(r.versions);
      setVersion(r.versions[0].id);
      setNote('');
    } catch (e) {
      setNote(String(e));
    }
  };

  const install = async () => {
    if (!picked || !version) return;
    const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider, projectId: picked.id, versionId: version, title: picked.title, icon: picked.icon });
    if (!r.ok) return setNote(r.error ?? '시작하지 못했어요.');
    onStarted(picked.title);
    onClose();
  };

  const chosen = versions.find((v) => v.id === version);
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog inst-dialog-wide" aria-labelledby="inst-pack-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="inst-pack-title">모드팩 찾기</h2>
        <div className="inst-pack-tools">
          <div className="filter-chips" role="group" aria-label="받을 곳">
            <button type="button" className={provider === 'modrinth' ? 'filter-chip active' : 'filter-chip'} onClick={() => setProvider('modrinth')}>
              Modrinth
            </button>
            <button type="button" className={provider === 'curseforge' ? 'filter-chip active' : 'filter-chip'} onClick={() => setProvider('curseforge')}>
              CurseForge
            </button>
            <button type="button" className={provider === 'ftb' ? 'filter-chip active' : 'filter-chip'} onClick={() => setProvider('ftb')}>
              FTB
            </button>
          </div>
          <label className="search-box">
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <input type="search" value={query} placeholder="모드팩 이름으로 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
        </div>
        {provider === 'curseforge' && !providers.curseforge && (
          <p className="versions inst-note">
            CurseForge는 아직 쓸 수 없어요. Modrinth나 FTB에서 찾아보세요.
            <br />
            <small>
              (런처 주인용: API 열쇠를 이 파일에 한 줄로 넣고 다시 열면 돼요 · <span className="inst-mono">{providers.curseforgeKeyFile}</span>)
            </small>
          </p>
        )}
        {picked ? (
          <div className="inst-pack-detail">
            <button className="link-button" type="button" onClick={() => setPicked(null)}>
              ← 목록으로
            </button>
            <div className="inst-pack-row">
              <InstIcon icon={picked.icon} />
              <div>
                <strong>{picked.title}</strong>
                <p className="versions">{picked.description}</p>
              </div>
            </div>
            <label className="inst-field">
              <span>버전</span>
              <select className="inst-select" value={version} onChange={(e) => setVersion(e.target.value)} disabled={!versions.length}>
                {versions.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.number || v.name} · {v.mc.slice(0, 2).join(', ')} {v.loaders.map(loaderLabel).join(', ')}
                  </option>
                ))}
              </select>
            </label>
            {chosen && (
              <p className="versions">
                마인크래프트 {chosen.mc.join(', ')} · {chosen.loaders.map(loaderLabel).join(', ') || '로더 정보 없음'}
              </p>
            )}
          </div>
        ) : (
          <ul className="inst-pack-list">
            {hits.map((h) => (
              <li key={h.id}>
                <button type="button" className="inst-pack-row inst-pack-hit" onClick={() => pick(h)}>
                  <InstIcon icon={h.icon} />
                  <span className="inst-pack-text">
                    <strong>{h.title}</strong>
                    <span className="versions">{h.description}</span>
                    <span className="versions">
                      {h.author ? `${h.author} · ` : ''}받은 수 {count(h.downloads ?? 0)}
                    </span>
                  </span>
                </button>
              </li>
            ))}
            {hits.length > 0 && hits.length < total && (
              <li>
                <button className="outline-button" type="button" onClick={() => search(hits.length)}>
                  더 보기
                </button>
              </li>
            )}
          </ul>
        )}
        <p className="versions inst-note" role="status">
          {note}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={onClose}>
            닫기
          </button>
          {picked && (
            <button className="outline-button inst-primary" type="button" disabled={!version} onClick={install}>
              설치
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}

const PROVIDER_LABEL: Record<string, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', ftb: 'FTB' };

// ---- 인스턴스별 설정 ----
// 묶음마다 "이 인스턴스만 따로 정하기"를 켜야 값이 적용된다. 끄면 전체 설정(설정 화면)을 따른다.
interface Overrides {
  maxRam?: number;
  minRam?: number;
  width?: number;
  height?: number;
  fullScreen?: boolean;
  javaPath?: string;
  jvmArgs?: string;
  autoConnect?: string;
}
interface SettingsInfo {
  ok: boolean;
  error?: string;
  name: string;
  overrides: Overrides;
  global: Required<Omit<Overrides, 'autoConnect'>> & { javaPath: string | null };
  ramStep: number;
  ramFloor: number;
  ramCeiling: number;
}

function SettingsDialog({ id, onClose }: { id: string | null; onClose: () => void }) {
  const ref = useDialog(id !== null);
  const [info, setInfo] = useState<SettingsInfo | null>(null);
  const [on, setOn] = useState({ memory: false, window: false, java: false, jvm: false, server: false });
  const [v, setV] = useState({ maxRam: 4096, width: 854, height: 480, fullScreen: false, javaPath: '', jvmArgs: '', autoConnect: '' });
  const [note, setNote] = useState('');
  const noteRef = useRef<HTMLParagraphElement>(null);
  // 설정 창이 길어서 안내 글이 화면 밖에 있을 수 있다: 글이 생기면 보이는 곳으로 스크롤한다
  useEffect(() => {
    if (note) noteRef.current?.scrollIntoView({ block: 'nearest' });
  }, [note]);

  useEffect(() => {
    setInfo(null);
    setNote('');
    if (!id) return;
    invoke<SettingsInfo>('instance_settings_get', { id })
      .then((r) => {
        if (!r.ok) return setNote(r.error ?? '설정을 읽지 못했어요.');
        const o = r.overrides;
        setInfo(r);
        setOn({ memory: o.maxRam !== undefined, window: o.width !== undefined || o.height !== undefined || o.fullScreen !== undefined, java: o.javaPath !== undefined, jvm: o.jvmArgs !== undefined, server: o.autoConnect !== undefined });
        setV({
          maxRam: o.maxRam ?? r.global.maxRam,
          width: o.width ?? r.global.width,
          height: o.height ?? r.global.height,
          fullScreen: o.fullScreen ?? r.global.fullScreen,
          javaPath: o.javaPath ?? '',
          jvmArgs: o.jvmArgs ?? r.global.jvmArgs,
          autoConnect: o.autoConnect ?? '',
        });
      })
      .catch((e) => setNote(String(e)));
  }, [id]);

  const pickJava = async () => {
    const r = await invoke<{ ok: boolean; error?: string; canceled?: boolean; path?: string; major?: number }>('instance_pick_java');
    if (r.ok && r.path) {
      setV((x) => ({ ...x, javaPath: r.path! }));
      setNote(`Java ${r.major}을(를) 골랐어요. 이 버전에 맞지 않으면 실행할 때 런처 전용 Java를 대신 써요.`);
    } else if (!r.canceled) setNote(r.error ?? 'Java를 고르지 못했어요.');
  };

  const save = async () => {
    if (!id) return;
    const overrides: Overrides = {};
    if (on.memory) overrides.maxRam = v.maxRam;
    if (on.window) Object.assign(overrides, { width: v.width, height: v.height, fullScreen: v.fullScreen });
    if (on.java && v.javaPath) overrides.javaPath = v.javaPath;
    if (on.jvm) overrides.jvmArgs = v.jvmArgs;
    if (on.server && v.autoConnect.trim()) overrides.autoConnect = v.autoConnect.trim();
    const r = await invoke<{ ok: boolean; error?: string; overrides?: Overrides }>('instance_settings_set', { id, overrides });
    if (!r.ok) return setNote(r.error ?? '저장하지 못했어요.');
    // 서버 주소가 이상하면 런처가 버린다: 닫지 않고 알려 준다
    if (overrides.autoConnect && !r.overrides?.autoConnect) return setNote('서버 주소 모양이 올바르지 않아요. 예: play.example.com 또는 play.example.com:25565');
    onClose();
  };

  const group = (key: keyof typeof on, title: string) => (
    <label className="inst-check inst-group-head">
      <input type="checkbox" checked={on[key]} onChange={(e) => setOn((x) => ({ ...x, [key]: e.target.checked }))} />
      <span>{title}</span>
    </label>
  );
  const num = (key: 'maxRam' | 'width' | 'height', min: number, max: number, step: number, disabled: boolean) => (
    <input
      className="text-input narrow"
      type="number"
      min={min}
      max={max}
      step={step}
      value={v[key]}
      disabled={disabled}
      onChange={(e) => setV((x) => ({ ...x, [key]: Number(e.target.value) || 0 }))}
    />
  );

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog" aria-labelledby="inst-settings-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="inst-settings-title">{info ? `${info.name} 설정` : '인스턴스 설정'}</h2>
        <p className="versions">체크한 묶음만 이 인스턴스에 따로 적용해요. 체크하지 않은 것은 전체 설정을 따라요.</p>
        {info && (
          <>
            <div className="inst-group">
              {group('memory', '메모리')}
              <div className="inst-group-row">
                <span className="versions">최대 메모리 (MB)</span>
                {num('maxRam', info.ramFloor, info.ramCeiling, info.ramStep, !on.memory)}
                <span className="versions">
                  전체 설정 {info.global.maxRam}MB · {info.ramFloor}~{info.ramCeiling}
                </span>
              </div>
            </div>
            <div className="inst-group">
              {group('window', '게임 창')}
              <div className="inst-group-row">
                <span className="versions">창 크기</span>
                {num('width', 320, 7680, 1, !on.window)}
                <span className="versions">×</span>
                {num('height', 240, 4320, 1, !on.window)}
                <label className="inst-check">
                  <input type="checkbox" checked={v.fullScreen} disabled={!on.window} onChange={(e) => setV((x) => ({ ...x, fullScreen: e.target.checked }))} />
                  <span>전체 화면</span>
                </label>
              </div>
            </div>
            <div className="inst-group">
              {group('java', 'Java')}
              <div className="inst-group-row">
                <input className="text-input mono inst-grow" value={v.javaPath} readOnly placeholder="고르지 않으면 버전에 맞는 런처 전용 Java를 써요" disabled={!on.java} />
                <button className="outline-button" type="button" onClick={pickJava} disabled={!on.java}>
                  찾아보기
                </button>
              </div>
            </div>
            <div className="inst-group">
              {group('server', '서버 자동 접속')}
              <div className="inst-group-row">
                <input className="text-input mono inst-grow" value={v.autoConnect} placeholder="예: play.example.com:25565" disabled={!on.server} onChange={(e) => setV((x) => ({ ...x, autoConnect: e.target.value }))} />
                <span className="versions">게임을 켜면 이 서버로 바로 들어가요. 마인크래프트 1.20 이상에서 동작해요.</span>
              </div>
            </div>
            <div className="inst-group">
              {group('jvm', 'JVM 인자')}
              <textarea className="text-input mono inst-jvm" rows={3} value={v.jvmArgs} disabled={!on.jvm} onChange={(e) => setV((x) => ({ ...x, jvmArgs: e.target.value }))} />
            </div>
          </>
        )}
        <p className="versions inst-note" role="status" ref={noteRef}>
          {note}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={!info} onClick={save}>
            저장
          </button>
        </div>
      </div>
    </dialog>
  );
}

// ---- 화면 ----
export default function InstancesPage({ active }: { active: boolean }) {
  const { showPage, registerRefresh } = useApp();
  const [list, setList] = useState<Instance[]>([]);
  const [current, setCurrent] = useState('');
  const [note, setNote] = useState('');
  const [creating, setCreating] = useState(false);
  const [finding, setFinding] = useState(false);
  const [settingsOf, setSettingsOf] = useState<string | null>(null); // 설정 창을 연 인스턴스
  const [installing, setInstalling] = useState<Installing | null>(null); // 지금 설치 중인 모드팩 (카드에 진행 막대를 그린다)
  const installingId = useRef<string | null>(null);
  const [busy, setBusy] = useState(false);
  // 직접 받을 파일 안내 칸: 어느 인스턴스의 것인지와 아직 못 받은 파일들
  const [manual, setManual] = useState<{ id: string; name: string; items: Manual[]; note: string } | null>(null);
  const [updates, setUpdates] = useState<Record<string, UpdateInfo>>({});
  const [ask, setAsk] = useState<Ask | null>(null); // 지금 띄운 확인·이름 묻기 창
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));

  const apply = useCallback((r: ListResult) => {
    if (!r.ok) return setNote(r.error ?? '문제가 생겼어요.');
    setList(r.instances ?? []);
    setCurrent(r.active ?? '');
    setNote('');
  }, []);

  const reload = useCallback(async () => {
    if (!inTauri) return;
    try {
      apply(await invoke<ListResult>('instances_list'));
    } catch (e) {
      setNote(String(e));
    }
  }, [apply]);

  useEffect(() => registerRefresh('instances', reload), [registerRefresh, reload]);
  // 설정 화면의 "인스턴스 설정 열기"가 보낸다
  useEffect(() => {
    const open = (e: Event) => setSettingsOf((e as CustomEvent<string>).detail);
    window.addEventListener('mylauncher:open-instance-settings', open);
    return () => window.removeEventListener('mylauncher:open-instance-settings', open);
  }, []);
  // 고른 인스턴스가 바뀌면(선택·지우기 등) 홈 화면도 그 인스턴스로 맞춘다. 처음 읽었을 때는 홈이 이미 알고 있으니 건너뛴다.
  const lastCurrent = useRef('');
  useEffect(() => {
    if (lastCurrent.current && current && lastCurrent.current !== current) window.__legacyInstanceChanged?.();
    if (current) lastCurrent.current = current;
  }, [current]);
  useEffect(() => {
    if (active) reload();
  }, [active, reload]);

  // 모드팩 설치 진행 알림
  useEffect(() => {
    if (!inTauri) return;
    const stop = listen<PackState>('packs:state', (e) => {
      const s = e.payload;
      setBusy(s.state === 'running');
      if (s.state === 'running') {
        const id = s.instanceId ?? null;
        // 인스턴스가 방금 만들어졌으면 목록을 다시 읽어 카드를 띄운다
        if (id && installingId.current !== id) reload();
        installingId.current = id;
        setInstalling({ id, name: s.name ?? '모드팩', text: s.text ?? '받는 중', percent: s.percent ?? null, detail: s.detail ?? '' });
        setNote('');
        return;
      }
      installingId.current = null;
      setInstalling(null);
      if (s.state === 'error') {
        // 만들다 만 인스턴스 카드가 남지 않게 목록을 다시 읽고, 그 뒤에 이유를 보여 준다 (목록을 읽으면 안내 글이 지워져서)
        const why = s.error?.includes('취소') ? '모드팩 설치를 취소했어요.' : `모드팩 설치 실패: ${s.error ?? ''}`;
        reload().then(() => setNote(why));
      }
      if (s.state === 'done') {
        // 게임까지 받았으면 바로 플레이할 수 있다. 게임을 못 받았으면(취소·오류) 이유를 같이 알린다.
        const doneNote = s.result?.gameNote ? `모드팩 설치 완료: ${s.result.name}. ${s.result.gameNote}` : `모드팩 설치 완료: ${s.result?.name ?? ''}. 게임도 받아서 바로 플레이할 수 있어요.`;
        if (s.result?.manual?.length) setManual({ id: s.result.instanceId, name: s.result.name, items: s.result.manual, note: '' });
        setUpdates({});
        reload().then(() => setNote(doneNote)); // 목록을 다시 읽으면 안내 글이 지워지므로, 읽은 뒤에 보여 준다
        window.__legacyInstanceChanged?.(); // 고른 인스턴스의 모드팩이 바뀌었을 수 있다 (홈의 버전·새 버전 표시)
      }
    });
    return () => {
      stop.then((f) => f());
    };
  }, [reload]);

  const checked = useRef(new Set<string>());
  useEffect(() => {
    if (!active || busy) return;
    for (const i of list) {
      const key = `${i.id}:${i.managed ? 'server' : (i.source?.versionId ?? '')}`;
      if ((!i.managed && (!i.source || i.source.provider === 'file')) || checked.current.has(key)) continue;
      checked.current.add(key);
      // 서버 인스턴스는 서버 모드 목록과, 모드팩 인스턴스는 모드팩의 새 버전과 비교한다
      invoke<UpdateInfo>(i.managed ? 'server_update_check' : 'packs_check_update', i.managed ? { force: false } : { id: i.id })
        .then((r) => r.ok && r.hasUpdate && setUpdates((u) => ({ ...u, [i.id]: r })))
        .catch(() => {});
    }
  }, [active, busy, list]);

  // 다운로드 폴더에서 찾아 가져온다. 다 가져오면 칸을 닫는다.
  const importManual = useCallback(
    async (id: string) => {
      const r = await invoke<{ ok: boolean; error?: string; imported?: string[]; remaining?: Manual[] }>('packs_manual_import', { id });
      if (!r.ok) return setManual((m) => (m && m.id === id ? { ...m, note: r.error ?? '가져오지 못했어요.' } : m));
      const got = r.imported ?? [];
      const left = r.remaining ?? [];
      if (got.length) reload();
      if (!left.length) {
        setManual((m) => (m && m.id === id ? null : m));
        setNote('직접 받을 파일을 모두 가져왔어요.');
        return;
      }
      setManual((m) => (m && m.id === id ? { ...m, items: left, note: got.length ? `가져옴: ${got.join(', ')}` : m.note } : m));
    },
    [reload],
  );
  // 안내 칸이 열려 있는 동안 3초마다 다운로드 폴더를 확인한다
  const manualId = manual?.id;
  useEffect(() => {
    if (!active || !manualId) return;
    const t = setInterval(() => importManual(manualId), 3000);
    return () => clearInterval(t);
  }, [active, manualId, importManual]);

  const openManual = async (i: Instance) => {
    const r = await invoke<{ ok: boolean; remaining?: Manual[] }>('packs_manual_list', { id: i.id });
    if (r.ok && r.remaining?.length) setManual({ id: i.id, name: i.name, items: r.remaining, note: '' });
  };

  // 카드의 '플레이': 그 인스턴스로 바꾸고 홈으로 간다. 게임은 홈의 플레이 버튼으로 시작한다 (로그인·받기 안내가 거기 있다)
  const playWith = async (id: string) => {
    const r = await invoke<ListResult>('instance_select', { id });
    apply(r);
    if (!r.ok) return;
    showPage('home');
    window.__legacyInstanceChanged?.();
  };

  const remove = async (i: Instance) => {
    const ok = await askUser({ title: `'${i.name}' 인스턴스를 지울까요?`, text: '월드·모드·스크린샷이 함께 휴지통으로 가요. 필요하면 휴지통에서 되돌릴 수 있어요.', okLabel: '휴지통으로 보내기', danger: true });
    if (ok === null) return;
    apply(await invoke<ListResult>('instance_delete', { id: i.id }));
  };

  const rename = async (i: Instance) => {
    const name = await askUser({ title: '이름 바꾸기', text: '', okLabel: '바꾸기', input: i.name });
    if (name && name.trim()) apply(await invoke<ListResult>('instance_rename', { id: i.id, name }));
  };

  const checkUpdate = async (i: Instance) => {
    setUpdates((u) => ({ ...u, [i.id]: { ok: true } }));
    const r = await (i.managed ? invoke<UpdateInfo>('server_update_check', { force: true }) : invoke<UpdateInfo>('packs_check_update', { id: i.id }));
    setUpdates((u) => ({ ...u, [i.id]: r }));
    if (!r.ok) setNote(r.error ?? '확인하지 못했어요.');
    else if (!r.hasUpdate) setNote(i.managed ? `'${i.name}'의 서버 모드는 모두 최신이에요.` : `'${i.name}' 모드팩은 최신이에요.`);
  };

  const updatePack = async (i: Instance, versionId: string) => {
    const ok = await askUser({ title: `'${i.name}' 모드팩을 업데이트할까요?`, text: '모드팩의 모드와 설정 파일이 새 버전으로 바뀌어요. 월드는 그대로 둬요.', okLabel: '업데이트' });
    if (ok === null) return;
    const r = await invoke<{ ok: boolean; error?: string }>('packs_update', { id: i.id, versionId });
    if (!r.ok) setNote(r.error ?? '시작하지 못했어요.'); // 진행 상황은 이 화면의 카드에 보인다
  };

  const importFile = async () => {
    const r = await invoke<{ ok: boolean; error?: string; canceled?: boolean }>('packs_import_file');
    if (!r.ok && !r.canceled) setNote(r.error ?? '불러오지 못했어요.');
  };

  return (
    <section className="page inst-page" data-page="instances" hidden={!active}>
      <div className="page-head">
        <div>
          <h1>인스턴스</h1>
          <p className="page-sub">버전과 모드 로더마다 월드·모드·설정을 따로 둬요</p>
        </div>
      </div>
      <p className="versions inst-page-note" role="status" hidden={!note}>
        {note}
      </p>
      {manual && (
        <div className="card inst-manual">
          <h2>
            {manual.name}: 직접 받아야 하는 파일 {manual.items.length}개
          </h2>
          <p className="versions">만든 사람이 런처에서 받는 것을 막아 둔 파일이에요. 페이지에서 받기만 하면 다운로드 폴더에서 찾아 자동으로 넣어 드려요. (이 칸이 열려 있는 동안 3초마다 확인해요)</p>
          <ul>
            {manual.items.map((m) => (
              <li key={m.name}>
                <span className="inst-mono">
                  {m.folder}/{m.name}
                </span>
                {m.url && (
                  <button className="link-button" type="button" onClick={() => invoke('packs_open_link', { url: m.url })}>
                    페이지 열기
                  </button>
                )}
              </li>
            ))}
          </ul>
          <p className="versions" role="status">
            {manual.note}
          </p>
          <div className="inst-actions">
            <button className="outline-button inst-primary" type="button" onClick={() => invoke('packs_manual_open_all', { id: manual.id })}>
              페이지 모두 열기
            </button>
            <button className="outline-button" type="button" onClick={() => importManual(manual.id)}>
              지금 가져오기
            </button>
            <button className="secondary-button" type="button" onClick={() => setManual(null)}>
              닫기
            </button>
          </div>
        </div>
      )}
      <div className="inst-grid">
        {list.map((i) => {
          const up = updates[i.id];
          // 상태는 색 배지 대신 회색 글자 한 줄로 (색은 '모드팩 새 버전' 하나만)
          const meta = [
            i.managed ? '서버 모드 자동 관리' : '',
            i.source && i.source.provider !== 'file' ? `${PROVIDER_LABEL[i.source.provider] ?? i.source.provider} ${i.source.versionName}` : '',
            i.installed || installing?.id === i.id ? '' : '처음 실행 때 설치',
            i.manualCount > 0 ? `직접 받을 파일 ${i.manualCount}개` : '',
          ].filter(Boolean);
          return (
            <article key={i.id} className={`card inst-card${i.managed ? ' inst-card-server' : ''}${i.id === current ? ' selected' : ''}`} aria-current={i.id === current ? 'true' : undefined}>
              <div className="inst-card-head">
                <InstIcon icon={i.icon} server={Boolean(i.managed)} name={i.name} />
                <div className="inst-card-title">
                  <strong>{i.name}</strong>
                  <span className="versions">
                    마인크래프트 {i.mcVersion} · {i.loader === 'vanilla' ? '바닐라' : `${loaderLabel(i.loader)} ${i.loaderVersion}`}
                  </span>
                </div>
              </div>
              {(meta.length > 0 || up?.hasUpdate) && (
                <div className="inst-meta">
                  {meta.length > 0 && <span className="versions">{meta.join(' · ')}</span>}
                  {up?.hasUpdate && i.managed && (
                    <span className="chip accent">
                      새로 받을 서버 모드 {up.serverCount ?? 0}개{up.serverBytes ? ` · ${(up.serverBytes / 1024 / 1024).toFixed(1)}MB` : ''}
                    </span>
                  )}
                  {up?.hasUpdate && !i.managed && <span className="chip accent">모드팩 새 버전 {up.latest?.number ?? up.latest?.name ?? ''}</span>}
                </div>
              )}
              {installing?.id === i.id && <InstallProgress p={installing} />}
              <div className="inst-actions" hidden={installing?.id === i.id}>
                {/* 모든 카드가 같은 '플레이'(바꾸고 홈으로). 주황 바탕은 서버 카드에만: 이 런처의 첫 번째 길이라서 */}
                <button className={i.managed ? 'outline-button inst-primary' : 'outline-button'} type="button" title="이 인스턴스로 바꾸고 홈으로 가요" onClick={() => playWith(i.id)} disabled={busy}>
                  플레이
                </button>
                {up?.hasUpdate && !i.managed && up.latest && (
                  <button className="outline-button" type="button" onClick={() => updatePack(i, up.latest!.id)} disabled={busy}>
                    모드팩 업데이트
                  </button>
                )}
                {i.manualCount > 0 && (
                  <button className="outline-button" type="button" onClick={() => openManual(i)}>
                    직접 받을 파일
                  </button>
                )}
                <span className="inst-tools">
                  {/* 업데이트 확인: 글자 버튼이면 카드마다 버튼 줄이 두 줄이 되어 들쭉날쭉해서, 다른 도구처럼 아이콘으로 */}
                  {(i.managed || (i.source && i.source.provider !== 'file')) && !up?.hasUpdate && (
                    <button className="icon-button" type="button" title="업데이트 확인" aria-label="업데이트 확인" onClick={() => checkUpdate(i)} disabled={busy}>
                      <span className="icon" aria-hidden="true">
                        {''}
                      </span>
                    </button>
                  )}
                  <button className="icon-button" type="button" title="이 인스턴스 설정" aria-label="이 인스턴스 설정" onClick={() => setSettingsOf(i.id)}>
                    <span className="icon" aria-hidden="true">
                      {''}
                    </span>
                  </button>
                  <CardMenu
                    items={[
                      { label: '폴더 열기', onClick: () => invoke('instance_open_folder', { id: i.id }) },
                      { label: '이름 바꾸기', onClick: () => rename(i) },
                      ...(i.locked ? [] : [{ label: '지우기', danger: true, disabled: busy, onClick: () => remove(i) }]),
                    ]}
                  />
                </span>
              </div>
            </article>
          );
        })}
        {/* 아직 인스턴스가 만들어지기 전(모드팩 정보를 받는 중)에는 임시 카드에 진행 막대를 그린다 */}
        {installing && !list.some((i) => i.id === installing.id) && (
          <article className="card inst-card">
            <div className="inst-card-head">
              <InstIcon icon={null} />
              <div className="inst-card-title">
                <strong>{installing.name}</strong>
                <span className="versions">설치하는 중</span>
              </div>
            </div>
            <InstallProgress p={installing} />
          </article>
        )}
      </div>
      {/* 다른 버전으로 놀기: 새로 만드는 세 가지 길. 제목 줄의 작은 버튼 대신, 할 수 있는 일을 설명과 함께 보여 준다 */}
      <section className="inst-more" aria-labelledby="inst-more-title">
        <h2 id="inst-more-title">다른 버전으로 놀기</h2>
        <div className="inst-more-list">
          <button className="inst-more-item" type="button" onClick={() => setCreating(true)} disabled={busy}>
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <span className="inst-more-text">
              <strong>새 인스턴스</strong>
              <span className="versions">원하는 마인크래프트 버전과 모드 로더로 빈 인스턴스를 만들어요</span>
            </span>
          </button>
          <button className="inst-more-item" type="button" onClick={() => setFinding(true)} disabled={busy}>
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <span className="inst-more-text">
              <strong>모드팩 찾기</strong>
              <span className="versions">Modrinth·CurseForge·FTB에서 모드팩을 골라 바로 설치해요</span>
            </span>
          </button>
          <button className="inst-more-item" type="button" onClick={importFile} disabled={busy}>
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <span className="inst-more-text">
              <strong>파일 불러오기</strong>
              <span className="versions">.mrpack, CurseForge zip, 프리즘 런처에서 내보낸 zip을 열어요</span>
            </span>
          </button>
        </div>
      </section>
      <CreateDialog open={creating} onClose={() => setCreating(false)} onCreated={apply} />
      <PackDialog open={finding} onClose={() => setFinding(false)} onStarted={(title) => setInstalling({ id: null, name: title, text: '준비하는 중', percent: null, detail: '' })} />
      <SettingsDialog id={settingsOf} onClose={() => setSettingsOf(null)} />
      <AskDialog ask={ask} onDone={() => setAsk(null)} />
    </section>
  );
}
