// 콘텐츠 틀 하나: 모드 · 리소스 팩 · 셰이더 팩 · 월드가 모두 같은 모양을 쓴다 (XMCL처럼).
//   위: 검색칸 하나 + [설치됨 | 받기]. "설치됨"이면 내 목록을 거르고, "받기"면 Modrinth·CurseForge에서 찾는다.
//   왼쪽: 목록. 오른쪽: 아무것도 안 골랐으면 정렬·거르기(설치됨) / 찾기 조건(받기), 고르면 그 항목의 상세.
// 모든 명령은 인스턴스 id로 동작한다. RPG 서버의 모드는 ServerModsView(같은 틀 모양)가 맡는다.
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { getMods, subscribeMods } from '../../lib/modsStore';
import { ShaderDetail, ShaderSection, useShaders } from '../mods/shaders';
import { inTauri, invoke } from '../../lib/tauri';
import { formatSize } from '../../lib/format';
import { Dropdown } from '../../components/Dropdown';
import { GLYPH, Icon, RowSwitch } from '../mods/helpers';
import { SORTS, TYPE_LABEL, categoryLabel } from '../find/labels';
import { count, loaderLabel, type FindResult, type Hit, type InstMod, type InstModsResult, type InstPack, type InstPacksResult, type InstWorld, type InstWorldsResult, type Instance, type ModUpdate, type ModVersion } from './types';
import type { AskUser } from './InstanceTabs';
import { useFileDrop } from './useFileDrop';

export type ContentKind = 'mods' | 'resourcepacks' | 'shaderpacks' | 'worlds';
export type ContentMode = 'installed' | 'market';
type Provider = 'modrinth' | 'curseforge';

const WORD: Record<ContentKind, { noun: string; obj: string; empty: string }> = {
  mods: { noun: '모드', obj: '모드를', empty: '아직 모드가 없어요' },
  resourcepacks: { noun: '리소스 팩', obj: '리소스 팩을', empty: '아직 리소스 팩이 없어요' },
  shaderpacks: { noun: '셰이더 팩', obj: '셰이더 팩을', empty: '아직 셰이더 팩이 없어요' },
  worlds: { noun: '월드', obj: '월드를', empty: '아직 월드가 없어요' },
};
const PROVIDER_NAME: Record<Provider, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge' };
const DONE_DELETE = '휴지통으로 보냈어요. 필요하면 휴지통에서 되돌릴 수 있어요.';

// 설치된 것 한 줄 (종류마다 다른 자료를 같은 모양으로 맞춘다)
interface Item {
  key: string; // 파일·폴더 이름 (명령에 그대로 보낸다)
  name: string;
  sub: string;
  size: number;
  icon: string | null;
  enabled: boolean | null; // 켜고 끌 수 없으면 null
  locked: string; // 지울 수 없는 이유 (서버가 받은 팩 등)
  raw: InstMod | InstPack | InstWorld;
}

// 이름 비교용: 'Cloth Config v15'와 'Cloth Config API'를 같은 것으로 본다 (API·Mod·버전 꼬리를 뗀다)
const baseName = (name: string) =>
  name
    .toLowerCase()
    .split(/[^a-z0-9가-힣]+/)
    .filter((w) => w && !/^(api|mod|mods|fabric|forge|neoforge|quilt|v?\d[\w.]*)$/.test(w))
    .join('');

const modName = (m: InstMod) => m.name || m.file.replace(/\.disabled$/i, '').replace(/\.jar$/i, '');

function toItems(kind: ContentKind, r: { mods?: InstMod[]; packs?: InstPack[]; worlds?: InstWorld[] }): Item[] {
  if (kind === 'mods')
    return (r.mods ?? []).map((m) => ({ key: m.file, name: modName(m), sub: [m.version, m.authors].filter(Boolean).join(' · ') || m.file, size: m.size, icon: m.icon ?? null, enabled: m.enabled, locked: '', raw: m }));
  if (kind === 'worlds')
    return (r.worlds ?? []).map((w) => ({ key: w.name, name: w.name, sub: w.playedMs ? `마지막 플레이 ${new Date(w.playedMs).toLocaleDateString('ko-KR')}` : '플레이 기록 없음', size: w.size, icon: w.icon, enabled: null, locked: '', raw: w }));
  return (r.packs ?? []).map((p) => ({ key: p.name, name: p.name.replace(/\.zip$/i, ''), sub: p.server ? '서버가 받은 팩' : p.folder ? '폴더' : '.zip 파일', size: p.folder ? 0 : p.size, icon: null, enabled: null, locked: p.server ? '서버가 받은 팩이라 여기서 지울 수 없어요' : '', raw: p }));
}

function ItemIcon({ icon, glyph }: { icon: string | null; glyph?: string }) {
  return <span className={`cv-icon${icon ? ' has-img' : ''}`}>{icon ? <img src={icon} alt="" loading="lazy" /> : <Icon glyph={glyph ?? GLYPH.box} />}</span>;
}

export default function ContentView({ inst, kind, mode: startMode, busy, askUser }: { inst: Instance; kind: ContentKind; mode: ContentMode; busy: boolean; askUser: AskUser }) {
  const id = inst.id;
  const w = WORD[kind];
  // 받기를 쓸 수 있는가: 월드는 없음, 모드는 서버가 정하지 않고 모드 로더가 있을 때만
  const marketOk = kind !== 'worlds' && !(kind === 'mods' && (inst.managed || inst.loader === 'vanilla'));
  const [mode, setMode] = useState<ContentMode>(marketOk ? startMode : 'installed');
  const [query, setQuery] = useState('');
  const [note, setNote] = useState('');
  const [working, setWorking] = useState(false);
  const locked = working || busy;

  // ---- 설치된 것 ----
  const [items, setItems] = useState<Item[] | null>(null);
  const [view, setView] = useState<'all' | 'on' | 'off' | 'upd'>('all');
  const [sort, setSort] = useState<'name' | 'size'>('name');
  const [selKey, setSelKey] = useState<string | null>(null);
  const [updates, setUpdates] = useState<Record<string, ModUpdate>>({});
  const [checking, setChecking] = useState(false);

  const listCmd = kind === 'mods' ? 'inst_mods_list' : kind === 'worlds' ? 'inst_worlds_list' : 'inst_packs_list';
  const apply = useCallback(
    (r: InstModsResult & InstPacksResult & InstWorldsResult, okNote?: string) => {
      if (r.canceled) return false;
      if (!r.ok) {
        setNote(r.error ?? '바꾸지 못했어요.');
        return false;
      }
      setItems(toItems(kind, r));
      const parts: string[] = [];
      if (r.added?.length) parts.push(`${r.added.length}개를 넣었어요.`);
      if (r.skipped?.length) parts.push(`건너뜀: ${r.skipped.join(' / ')}`);
      setNote(parts.join(' ') || okNote || '');
      return true;
    },
    [kind],
  );
  const run = useCallback(
    async (cmd: string, args: Record<string, unknown>, okNote?: string) => {
      setWorking(true);
      try {
        return apply(await invoke(cmd, { id, kind, ...args }), okNote);
      } catch (e) {
        setNote(String(e));
        return false;
      } finally {
        setWorking(false);
      }
    },
    [id, kind, apply],
  );

  const [filesTick, setFilesTick] = useState(0);
  useEffect(() => {
    const onFiles = (e: Event) => (e as CustomEvent<string>).detail === id && setFilesTick((n) => n + 1);
    window.addEventListener('mylauncher:inst-files', onFiles);
    return () => window.removeEventListener('mylauncher:inst-files', onFiles);
  }, [id]);
  useEffect(() => {
    if (!inTauri) return;
    let stale = false;
    invoke<InstModsResult & InstPacksResult & InstWorldsResult>(listCmd, { id, kind })
      .then((r) => !stale && apply(r))
      .catch((e) => !stale && setNote(String(e)));
    return () => {
      stale = true;
    };
  }, [id, kind, listCmd, apply, filesTick]);

  // 파일을 창에 끌어다 놓으면 넣는다 (월드 말고)
  const onDrop = useCallback((files: string[]) => void run(kind === 'mods' ? 'inst_mods_add_paths' : 'inst_packs_add_paths', { files }), [run, kind]);
  const dragging = useFileDrop(kind !== 'worlds' && !(kind === 'mods' && !marketOk), onDrop);

  const checkUpdates = async () => {
    setChecking(true);
    setNote('업데이트를 확인하는 중…');
    try {
      const r = await invoke<{ ok: boolean; error?: string; updates?: ModUpdate[] }>('inst_mods_check_updates', { id });
      if (!r.ok) return setNote(r.error ?? '확인하지 못했어요.');
      const list = r.updates ?? [];
      setUpdates(Object.fromEntries(list.map((u) => [u.file, u])));
      setNote(list.length ? `${list.length}개 모드에 새 버전이 있어요.` : '모두 최신이에요. (Modrinth에 없는 모드는 확인하지 못해요)');
      if (list.length) setView('upd');
    } catch (e) {
      setNote(String(e));
    } finally {
      setChecking(false);
    }
  };
  const updateOne = async (file: string) => {
    const u = updates[file];
    if (!u) return;
    if (await run('inst_mod_update', { fileName: file, versionId: u.versionId }, '새 버전으로 바꿨어요. 옛 파일은 휴지통에 있어요.'))
      setUpdates((cur) => {
        const { [file]: _gone, ...rest } = cur;
        return rest;
      });
  };
  const updateAll = async () => {
    let done = 0;
    for (const u of Object.values(updates)) {
      if (!(await run('inst_mod_update', { fileName: u.file, versionId: u.versionId }))) return;
      setUpdates((cur) => {
        const { [u.file]: _gone, ...rest } = cur;
        return rest;
      });
      done++;
    }
    setNote(`${done}개를 새 버전으로 바꿨어요. 옛 파일은 휴지통에 있어요.`);
  };
  const toggle = (it: Item, on: boolean) => run('inst_mod_set_enabled', { fileName: it.key, enabled: on }, on ? '켰어요. 다음에 게임을 켤 때부터 적용돼요.' : '껐어요. 지우지 않고 파일 이름만 바꿨어요.');
  const remove = async (it: Item) => {
    if (kind === 'worlds') {
      const ok = await askUser({ title: `'${it.name}' 월드를 지울까요?`, text: '휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요. 지우기 전에 백업해 두면 더 안전해요.', okLabel: '휴지통으로 보내기', danger: true });
      if (ok !== null && (await run('inst_world_delete', { name: it.key }, `'${it.name}'을(를) 휴지통으로 보냈어요.`))) setSelKey(null);
      return;
    }
    if (await run(kind === 'mods' ? 'inst_mod_delete' : 'inst_pack_delete', kind === 'mods' ? { fileName: it.key } : { name: it.key }, DONE_DELETE)) setSelKey(null);
  };
  const backup = (it: Item) => {
    setNote('백업하는 중… 큰 월드는 시간이 걸려요.');
    run('inst_world_backup', { name: it.key }, `'${it.name}'을(를) 백업했어요. 백업 폴더에 있어요.`);
  };
  const openFolder = () =>
    invoke(kind === 'mods' ? 'inst_mods_open_folder' : kind === 'worlds' ? 'inst_worlds_open_folder' : 'inst_packs_open_folder', { id, kind });

  const q = query.trim().toLowerCase();
  const updCount = Object.keys(updates).length;
  const shown = useMemo(() => {
    const list = (items ?? []).filter((it) => !q || it.name.toLowerCase().includes(q) || it.key.toLowerCase().includes(q));
    const viewed = list.filter((it) => view === 'all' || (view === 'on' ? it.enabled !== false : view === 'off' ? it.enabled === false : Boolean(updates[it.key])));
    return [...viewed].sort((a, b) => (sort === 'size' ? b.size - a.size : a.name.localeCompare(b.name, 'ko')));
  }, [items, q, view, sort, updates]);
  const selected = items?.find((it) => it.key === selKey) ?? null;

  // ---- 받기 (마켓) ----
  const [provider, setProvider] = useState<Provider>('modrinth');
  const [cfReady, setCfReady] = useState(true);
  const [mSort, setMSort] = useState('downloads');
  const sortTouched = useRef(false);
  const [categories, setCategories] = useState<{ id: string; name: string }[]>([]);
  const [cats, setCats] = useState<string[]>([]);
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [mNote, setMNote] = useState('');
  const [chosen, setChosen] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<ModVersion[]>([]);
  const [version, setVersion] = useState('');
  const [allTypes, setAllTypes] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [done, setDone] = useState<{ text: string; openUrl?: string } | null>(null);
  const seq = useRef(0);
  const effSort = sortTouched.current ? mSort : q ? 'relevance' : 'downloads';
  const cfBlocked = provider === 'curseforge' && !cfReady;
  const market = mode === 'market' && marketOk;

  useEffect(() => {
    if (!market || !inTauri) return;
    invoke<{ curseforge: boolean }>('packs_providers')
      .then((r) => setCfReady(r.curseforge))
      .catch(() => {});
  }, [market]);
  useEffect(() => {
    setCategories([]);
    setCats([]);
    if (!market || cfBlocked || !inTauri) return;
    let stale = false;
    invoke<{ ok: boolean; categories?: { id: string; name: string }[] }>('inst_find_categories', { provider, kind })
      .then((r) => !stale && r.ok && r.categories && setCategories(r.categories))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [market, provider, kind, cfBlocked]);

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      if (cfBlocked) {
        setHits([]);
        return setMNote('');
      }
      setMNote('찾는 중…');
      try {
        const r = await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('inst_find_search', { provider, id, kind, query: query.trim(), offset, sort: effSort, categories: cats });
        if (mine !== seq.current) return;
        if (!r.ok || !r.hits) {
          setMNote(r.error ?? '찾지 못했어요.');
          if (!offset) setHits([]);
          return;
        }
        setHits((old) => (offset ? [...old, ...r.hits!] : r.hits!));
        setTotal(r.total ?? 0);
        setMNote(r.hits.length || offset ? '' : `맞는 ${w.noun}이(가) 없어요.`);
      } catch (e) {
        if (mine === seq.current) setMNote(String(e));
      }
    },
    [cfBlocked, provider, id, kind, query, effSort, cats, w.noun],
  );
  useEffect(() => {
    if (!market || !inTauri) return;
    const t = setTimeout(() => search(0), 400);
    return () => clearTimeout(t);
  }, [market, search]);

  const choose = async (h: Hit) => {
    setChosen(h);
    setVersions([]);
    setVersion('');
    setAllTypes(false);
    setDone(null);
    try {
      const r = await invoke<{ ok: boolean; error?: string; versions?: ModVersion[] }>('inst_find_versions', { provider, id, kind, projectId: h.id });
      if (!r.ok || !r.versions?.length) return setDone({ text: r.error ?? '이 인스턴스에 맞는 버전이 없어요.' });
      setVersions(r.versions);
      setVersion((r.versions.find((v) => v.type === 'release') ?? r.versions[0]).id);
    } catch (e) {
      setDone({ text: String(e) });
    }
  };
  const install = async () => {
    if (!chosen || !version) return;
    setInstalling(true);
    setDone({ text: kind === 'mods' ? '받는 중… 꼭 필요한 다른 모드도 같이 받아요.' : '받는 중…' });
    try {
      const r = await invoke<FindResult>('inst_find_install', { provider, id, kind, projectId: chosen.id, versionId: version });
      if (!r.ok) return setDone({ text: r.error ?? '받지 못했어요.', openUrl: r.openUrl });
      const n = r.added?.length ?? 1;
      setDone({ text: `'${inst.name}'에 ${n > 1 ? `${n}개(꼭 필요한 모드 포함)를` : '1개를'} 넣었어요.` });
      setFilesTick((t) => t + 1); // 설치됨 목록을 다시 읽는다
      window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: id }));
    } catch (e) {
      setDone({ text: String(e) });
    } finally {
      setInstalling(false);
    }
  };

  // RPG 서버의 셰이더 팩(설치됨): 셰이더 사용 스위치 + 셰이더팩 하나 고르기 (옛 서버 모드 화면의 셰이더 칸)
  const serverShaders = Boolean(inst.managed) && kind === 'shaderpacks';
  const modsResult = useSyncExternalStore(subscribeMods, getMods).result;
  const shaders = useShaders(serverShaders ? modsResult : null);
  const loadShaders = shaders.load;
  useEffect(() => {
    if (serverShaders && !market && inTauri) loadShaders();
  }, [serverShaders, market, loadShaders, filesTick]);

  const releases = versions.filter((v) => v.type === 'release');
  const shownVersions = allTypes || !releases.length ? versions : releases;
  const versionLabel = (v: ModVersion) => `${v.number || v.name}${v.type !== 'release' ? ` (${TYPE_LABEL[v.type] ?? v.type})` : ''} · ${v.date.slice(0, 10)}`;
  const fitLine = `마인크래프트 ${inst.mcVersion}${kind === 'mods' ? ` · ${loaderLabel(inst.loader)}` : ''}`;
  const already = (h: Hit) => {
    // 꼬리를 떼고 남는 게 없으면('Fabric API') 이름 전체로 비교한다
    const key = (n: string) => baseName(n) || n.toLowerCase();
    const want = key(h.title);
    return (items ?? []).some((it) => key(it.name) === want);
  };

  const switchMode = (m: ContentMode) => {
    setMode(m);
    setSelKey(null);
    setChosen(null);
    setDone(null);
  };

  // ---- 그리기 ----
  const row = (it: Item) => (
    <li key={it.key}>
      <div className={`cv-row${selKey === it.key ? ' sel' : ''}${it.enabled === false ? ' off' : ''}`} onClick={() => setSelKey(selKey === it.key ? null : it.key)}>
        <ItemIcon icon={it.icon} />
        <button type="button" className="cv-text" aria-pressed={selKey === it.key} title={it.key}>
          <strong>{it.name}</strong>
          <span>{it.sub}</span>
        </button>
        <span className="cv-acts" onClick={(e) => e.stopPropagation()}>
          {updates[it.key] && (
            <button type="button" className="ichip cv-upd" disabled={locked} title="새 버전으로 바꿔요. 옛 파일은 휴지통으로 가요." onClick={() => updateOne(it.key)}>
              새 버전 {updates[it.key].number}
            </button>
          )}
          {it.size > 0 && <span className="cv-size">{formatSize(it.size)}</span>}
          {it.enabled !== null && <RowSwitch checked={it.enabled} label={`${it.name} 켜기`} disabled={locked} onChange={(on) => toggle(it, on)} />}
        </span>
      </div>
    </li>
  );

  let list: React.ReactNode;
  if (!market) {
    if (items === null) list = <p className="versions cv-pad">목록을 읽는 중…</p>;
    else if (!items.length)
      list = (
        <div className="cv-empty">
          <span className="icon" aria-hidden="true">
            {kind === 'worlds' ? '' : ''}
          </span>
          <h3>{w.empty}</h3>
          {marketOk ? (
            <>
              <p className="versions">받기에서 찾아 받거나, 파일을 이 창으로 끌어다 놓으세요.</p>
              <button type="button" className="outline-button" onClick={() => switchMode('market')}>
                {w.noun} 받으러 가기
              </button>
            </>
          ) : kind === 'worlds' ? (
            <p className="versions">이 인스턴스로 게임을 켜서 월드를 만들면 여기에 나와요.</p>
          ) : kind === 'mods' && inst.loader === 'vanilla' ? (
            <p className="versions">바닐라에는 모드를 넣을 수 없어요. 버전에서 Forge·Fabric 같은 모드 로더를 고르면 돼요.</p>
          ) : null}
          {kind === 'shaderpacks' && <p className="versions">셰이더 팩은 Iris·Oculus 같은 셰이더 모드가 있어야 쓸 수 있어요.</p>}
        </div>
      );
    else if (!shown.length)
      list = (
        <div className="cv-empty">
          <p className="versions">맞는 것이 없어요.</p>
          {q && marketOk && (
            <button type="button" className="outline-button" onClick={() => switchMode('market')}>
              받기에서 '{query.trim()}' 찾기
            </button>
          )}
        </div>
      );
    else list = <ul className="cv-list">{shown.map(row)}</ul>;
  } else {
    const mine = q ? (items ?? []).filter((it) => it.name.toLowerCase().includes(q)) : [];
    list = (
      <ul className="cv-list">
        {mine.length > 0 && <li className="cv-group">이미 설치된 것</li>}
        {mine.map(row)}
        <li className="cv-group">
          {q ? `'${query.trim()}' 찾은 결과` : (SORTS.find((x) => x.value === effSort)?.label ?? '')} · {fitLine}에 맞는 것만
        </li>
        {cfBlocked && <li className="versions cv-pad">CurseForge는 아직 쓸 수 없어요. Modrinth에서 찾아보세요.</li>}
        {hits.map((h) => (
          <li key={h.id}>
            <div className={`cv-row${chosen?.id === h.id ? ' sel' : ''}`} onClick={() => choose(h)}>
              <ItemIcon icon={h.icon} />
              <button type="button" className="cv-text" aria-pressed={chosen?.id === h.id}>
                <strong>{h.title}</strong>
                <span>{h.description}</span>
              </button>
              <span className="cv-acts">
                {already(h) ? <span className="ichip ok">이미 있어요</span> : <span className="cv-size">받은 수 {count(h.downloads ?? 0)}</span>}
              </span>
            </div>
          </li>
        ))}
        {mNote && <li className="versions cv-pad">{mNote}</li>}
        {hits.length > 0 && hits.length < total && (
          <li className="cv-pad">
            <button className="outline-button" type="button" onClick={() => search(hits.length)}>
              더 보기
            </button>
          </li>
        )}
      </ul>
    );
  }

  // 오른쪽 칸
  let side: React.ReactNode;
  if (!market && selected) {
    const it = selected;
    side = (
      <>
        <button type="button" className="link-button cv-back" onClick={() => setSelKey(null)}>
          ← 닫기
        </button>
        <div className="cv-detail-head">
          <ItemIcon icon={it.icon} />
          <div>
            <h3>{it.name}</h3>
            <p className="versions">{it.sub}</p>
          </div>
        </div>
        {kind === 'mods' && (it.raw as InstMod).description && <p className="cv-desc">{(it.raw as InstMod).description}</p>}
        <dl className="cv-info">
          <dt>파일</dt>
          <dd>{it.key}</dd>
          {it.size > 0 && (
            <>
              <dt>크기</dt>
              <dd>{formatSize(it.size)}</dd>
            </>
          )}
          {it.enabled !== null && (
            <>
              <dt>상태</dt>
              <dd>{it.enabled ? '켜짐' : '꺼짐 (다음 게임에서 안 써요)'}</dd>
            </>
          )}
        </dl>
        {it.locked ? (
          <p className="versions">{it.locked}</p>
        ) : (
          <div className="cv-btns">
            {updates[it.key] && (
              <button type="button" className="outline-button inst-primary" disabled={locked} onClick={() => updateOne(it.key)}>
                새 버전 {updates[it.key].number}로
              </button>
            )}
            {it.enabled !== null && (
              <button type="button" className="outline-button" disabled={locked} onClick={() => toggle(it, !it.enabled)}>
                {it.enabled ? '끄기' : '켜기'}
              </button>
            )}
            {kind === 'worlds' && (
              <button type="button" className="outline-button" disabled={locked} onClick={() => backup(it)}>
                백업
              </button>
            )}
            <button type="button" className="outline-button danger" disabled={locked} onClick={() => remove(it)}>
              지우기
            </button>
          </div>
        )}
      </>
    );
  } else if (!market) {
    side = (
      <>
        <h3>정렬 · 필터</h3>
        <div className="inst-field">
          <span id={`cv-sort-${kind}`}>정렬</span>
          <Dropdown value={sort} onChange={(v) => setSort(v as 'name' | 'size')} labelledBy={`cv-sort-${kind}`} options={[{ value: 'name', label: '이름순' }, { value: 'size', label: '큰 것부터' }]} />
        </div>
        {kind === 'mods' && (
          <div className="inst-field">
            <span>보기</span>
            <div className="filter-chips" role="group" aria-label="보기">
              {(
                [
                  ['all', '모두'],
                  ['on', '켜진 것'],
                  ['off', '꺼진 것'],
                  ...(updCount ? [['upd', `업데이트 ${updCount}`]] : []),
                ] as [typeof view, string][]
              ).map(([v, label]) => (
                <button key={v} type="button" className={`filter-chip${view === v ? ' active' : ''}`} aria-pressed={view === v} onClick={() => setView(v)}>
                  {label}
                </button>
              ))}
            </div>
          </div>
        )}
        <div className="cv-btns col">
          {kind === 'mods' && marketOk && (updCount ? (
            <button type="button" className="outline-button" disabled={locked} onClick={updateAll}>
              모두 업데이트 ({updCount})
            </button>
          ) : (
            <button type="button" className="outline-button" disabled={locked || checking || !items?.length} onClick={checkUpdates}>
              업데이트 확인 (Modrinth)
            </button>
          ))}
          {kind !== 'worlds' && (kind !== 'mods' || marketOk) && (
            <button type="button" className="outline-button" disabled={locked} onClick={() => run(kind === 'mods' ? 'inst_mods_add' : 'inst_packs_add', {})}>
              파일에서 추가
            </button>
          )}
          {kind === 'worlds' && (
            <button type="button" className="outline-button" onClick={() => invoke('inst_backups_open_folder', { id })}>
              백업 폴더 열기
            </button>
          )}
        </div>
        <p className="versions">
          {kind === 'worlds' ? '월드를 누르면 백업하거나 지울 수 있어요.' : kind === 'mods' && !marketOk ? '' : `파일을 이 창으로 끌어다 놓아도 ${w.obj} 넣을 수 있어요. 같은 이름은 덮어쓰지 않아요.`}
        </p>
      </>
    );
  } else if (chosen) {
    side = (
      <>
        <button type="button" className="link-button cv-back" disabled={installing} onClick={() => setChosen(null)}>
          ← 찾기 조건
        </button>
        <div className="cv-detail-head">
          <ItemIcon icon={chosen.icon} />
          <div>
            <h3>{chosen.title}</h3>
            <p className="versions">{[chosen.author, PROVIDER_NAME[provider]].filter(Boolean).join(' · ')}</p>
          </div>
        </div>
        <p className="versions">
          받은 수 {count(chosen.downloads ?? 0)}
          {chosen.follows ? ` · 팔로워 ${count(chosen.follows)}` : ''}
        </p>
        <p className="cv-desc">{chosen.description}</p>
        <div className="inst-field">
          <span id={`cv-ver-${kind}`}>버전</span>
          <Dropdown value={version} onChange={setVersion} labelledBy={`cv-ver-${kind}`} disabled={!versions.length || installing} options={shownVersions.map((v) => ({ value: v.id, label: versionLabel(v) }))} />
        </div>
        {releases.length > 0 && releases.length < versions.length && (
          <label className="inst-check">
            <input
              type="checkbox"
              checked={allTypes}
              disabled={installing}
              onChange={(e) => {
                setAllTypes(e.target.checked);
                if (!e.target.checked && !releases.some((v) => v.id === version)) setVersion(releases[0].id);
              }}
            />
            <span>베타·알파 버전도 보기</span>
          </label>
        )}
        <button type="button" className="outline-button inst-primary" disabled={!version || installing || locked} onClick={install}>
          {installing ? '받는 중…' : `'${inst.name}'에 받기`}
        </button>
        <p className="versions">{kind === 'mods' ? '꼭 필요한 다른 모드도 같이 받아요. 같은 이름의 파일은 덮어쓰지 않아요.' : '같은 이름의 파일은 덮어쓰지 않아요.'}</p>
        {done && (
          <p className="versions cv-done" role="status">
            {done.text}
            {done.openUrl && (
              <button type="button" className="link-button" onClick={() => invoke('packs_open_link', { url: done.openUrl })}>
                CurseForge 페이지 열기
              </button>
            )}
          </p>
        )}
      </>
    );
  } else {
    side = (
      <>
        <h3>찾기 조건</h3>
        <div className="inst-field">
          <span>받을 곳</span>
          <div className="filter-chips" role="group" aria-label="받을 곳">
            {(['modrinth', 'curseforge'] as const).map((p) => (
              <button key={p} type="button" className={`filter-chip${p === provider ? ' active' : ''}`} aria-pressed={p === provider} onClick={() => setProvider(p)}>
                {PROVIDER_NAME[p]}
              </button>
            ))}
          </div>
        </div>
        <div className="inst-field">
          <span id={`cv-msort-${kind}`}>정렬</span>
          <Dropdown
            value={effSort}
            onChange={(v) => {
              sortTouched.current = true;
              setMSort(v);
            }}
            labelledBy={`cv-msort-${kind}`}
            options={provider === 'curseforge' ? SORTS.filter((s) => s.value !== 'follows') : SORTS}
          />
        </div>
        {categories.length > 0 && (
          <div className="inst-field">
            <span>분류{provider === 'curseforge' ? ' (하나만)' : ''}</span>
            <div className="filter-chips cv-cats" role="group" aria-label="분류">
              {categories.map((c) => (
                <button
                  key={c.id}
                  type="button"
                  className={`filter-chip${cats.includes(c.id) ? ' active' : ''}`}
                  aria-pressed={cats.includes(c.id)}
                  onClick={() => setCats((cur) => (cur.includes(c.id) ? cur.filter((x) => x !== c.id) : provider === 'curseforge' ? [c.id] : [...cur, c.id]))}
                >
                  {provider === 'modrinth' ? categoryLabel(c.name) : c.name}
                </button>
              ))}
            </div>
          </div>
        )}
        <p className="versions">
          '{inst.name}'의 <b>{fitLine}</b>에 맞는 것만 보여 줘요. 고르면 여기에 자세히 나와요.
        </p>
      </>
    );
  }

  return (
    <div className={`cv${dragging ? ' dragging' : ''}`}>
      <div className="cv-tool">
        <label className="search-box">
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          <input
            type="search"
            value={query}
            placeholder={market ? `받을 ${w.noun} 찾기 (${PROVIDER_NAME[provider]})` : `설치된 ${w.noun} 찾기`}
            aria-label={market ? `받을 ${w.noun} 찾기` : `설치된 ${w.noun} 찾기`}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <div className="cv-seg" role="tablist" aria-label="설치됨 또는 받기">
          <button type="button" role="tab" aria-selected={!market} className={!market ? 'on' : ''} onClick={() => switchMode('installed')}>
            설치됨 <small>{items?.length ?? ''}</small>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={market}
            className={market ? 'on' : ''}
            disabled={!marketOk}
            title={marketOk ? '' : kind === 'worlds' ? '월드는 받을 곳이 없어요' : inst.managed ? '서버 모드는 서버가 정해요' : '바닐라에는 모드를 넣을 수 없어요'}
            onClick={() => switchMode('market')}
          >
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            받기
          </button>
        </div>
        <span className="ihead-space"></span>
        <button type="button" className="outline-button cv-folder" onClick={openFolder}>
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          폴더
        </button>
      </div>
      {note && !market && (
        <p className="versions cv-note" role="status">
          {note}
        </p>
      )}
      {serverShaders && !market ? (
        <div className="cv-body">
          <div className="cv-main plain">
            <ShaderSection shaders={shaders} result={modsResult} query={query} hidden={false} />
          </div>
          <ShaderDetail shaders={shaders} hidden={false} />
        </div>
      ) : (
      <div className="cv-body">
        <div className="cv-main card">{list}</div>
        <aside className="cv-side card" aria-label={selected || chosen ? '자세히' : '필터'}>
          {side}
        </aside>
      </div>
      )}
    </div>
  );
}
