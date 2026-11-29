// 찾기 화면: 모드팩·모드·리소스 팩·셰이더 팩을 한 곳에서 찾아 받는다 (예전의 "모드팩 찾기" 창과 "모드 받기" 창을 합쳤다).
// 왼쪽은 종류·받을 곳·넣을 인스턴스·정렬·필터, 오른쪽은 검색칸과 결과. 결과를 누르면 오른쪽이 상세(버전 고르기 + 받기)로 바뀐다.
// - 모드팩은 새 인스턴스로 설치한다 (진행은 "모든 인스턴스" 화면의 카드에 보인다).
// - 모드·리소스 팩·셰이더 팩은 고른 인스턴스에 넣는다. 그 인스턴스의 마인크래프트 버전·로더에 맞는 것만 찾는다 (Rust가 거른다).
// 다른 화면에서 열 때는 playFlow.openFind(kind, id)가 mylauncher:find를 보낸다. 화면은 숨겨져도 남아 있어서 돌아오면 찾던 것이 그대로다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { inTauri, invoke } from '../lib/tauri';
import { openInstanceManage, openNewInstance, type FindTarget } from '../lib/playFlow';
import { Dropdown } from '../components/Dropdown';
import { LOADERS, count, loaderLabel, type FindKind, type FindResult, type Hit, type Instance, type ListResult, type McVersion, type ModVersion, type PackVersion } from './instances/types';
import { InstIcon } from './instances/parts';
import { SORTS, TYPE_LABEL, categoryLabel, hitVersionLine } from './find/labels';

type Kind = 'modpacks' | FindKind;
type Provider = 'modrinth' | 'curseforge' | 'ftb';
interface Category {
  id: string;
  name: string;
}
type AnyVersion = PackVersion | ModVersion;

const KINDS: { id: Kind; label: string; noun: string }[] = [
  { id: 'modpacks', label: '모드팩', noun: '모드팩' },
  { id: 'mods', label: '모드', noun: '모드' },
  { id: 'resourcepacks', label: '리소스 팩', noun: '리소스 팩' },
  { id: 'shaderpacks', label: '셰이더 팩', noun: '셰이더 팩' },
];
const PROVIDER_NAME: Record<Provider, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', ftb: 'FTB' };

// 이 종류를 넣을 수 있는 인스턴스: 모드는 모드 로더가 있고 서버 목록이 정하지 않는 인스턴스, 팩은 모두 (서버 인스턴스는 내가 넣은 팩만)
const canTake = (i: Instance, kind: Kind) => (kind === 'mods' ? !i.managed && i.loader !== 'vanilla' : true);

export default function FindPage({ active }: { active: boolean }) {
  const [kind, setKind] = useState<Kind>('modpacks');
  const [provider, setProvider] = useState<Provider>('modrinth');
  const [cfReady, setCfReady] = useState(true); // CurseForge API 열쇠가 있는지
  const [instances, setInstances] = useState<Instance[]>([]);
  const [targetId, setTargetId] = useState(''); // 모드·팩을 넣을 인스턴스
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState('downloads');
  const sortTouched = useRef(false); // 직접 고르기 전에는 검색어가 있으면 관련성순, 없으면 다운로드순
  const [mcList, setMcList] = useState<string[]>([]);
  const [mcFilter, setMcFilter] = useState(''); // 모드팩만: 빈 값 = 모든 버전
  const [loaderFilter, setLoaderFilter] = useState('');
  const [categories, setCategories] = useState<Category[]>([]);
  const [pickedCats, setPickedCats] = useState<string[]>([]);
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [chosen, setChosen] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<AnyVersion[]>([]);
  const [version, setVersion] = useState('');
  const [allTypes, setAllTypes] = useState(false); // 베타·알파 버전도 보기
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<{ text: string; id?: string; tab?: string; openUrl?: string; list?: boolean } | null>(null);
  const seq = useRef(0);

  const isPack = kind === 'modpacks';
  const target = instances.find((i) => i.id === targetId);
  const targets = instances.filter((i) => canTake(i, kind));
  const effectiveSort = sortTouched.current ? sort : query.trim() ? 'relevance' : 'downloads';
  const filterable = provider !== 'ftb';
  const noun = KINDS.find((k) => k.id === kind)!.noun;
  const cfBlocked = provider === 'curseforge' && !cfReady;

  // 다른 화면에서 "모드 받기"·"모드팩 찾기"로 열면 종류와 넣을 인스턴스를 맞춘다
  useEffect(() => {
    const onFind = (e: Event) => {
      const d = (e as CustomEvent<FindTarget>).detail;
      setKind(d.kind);
      if (d.id) setTargetId(d.id);
      setChosen(null);
      setDone(null);
    };
    window.addEventListener('mylauncher:find', onFind);
    return () => window.removeEventListener('mylauncher:find', onFind);
  }, []);

  // 화면을 열 때: CurseForge 열쇠 여부, 인스턴스 목록(넣을 곳), 마인크래프트 버전 목록(모드팩 필터)
  useEffect(() => {
    if (!active || !inTauri) return;
    invoke<{ curseforge: boolean }>('packs_providers')
      .then((r) => setCfReady(r.curseforge))
      .catch(() => {});
    invoke<ListResult>('instances_list')
      .then((r) => {
        if (!r.ok) return;
        const list = r.instances ?? [];
        setInstances(list);
        // 넣을 곳을 아직 안 골랐으면 지금 고른 인스턴스
        setTargetId((cur) => (cur && list.some((i) => i.id === cur) ? cur : (r.active ?? '')));
      })
      .catch(() => {});
    if (!mcList.length)
      invoke<{ ok: boolean; versions?: McVersion[] }>('versions_minecraft')
        .then((r) => r.ok && r.versions && setMcList(r.versions.filter((v) => v.type === 'release').map((v) => v.id)))
        .catch(() => {});
  }, [active, mcList.length]);

  // 넣을 수 없는 인스턴스가 골라져 있으면 넣을 수 있는 첫 인스턴스로
  useEffect(() => {
    if (isPack || !instances.length) return;
    if (!target || !canTake(target, kind)) setTargetId(targets[0]?.id ?? '');
  }, [isPack, kind, instances, target, targets]);

  // FTB는 모드팩만 있다
  useEffect(() => {
    if (!isPack && provider === 'ftb') setProvider('modrinth');
  }, [isPack, provider]);

  // 종류·받을 곳을 바꾸면 분류를 비우고 그 곳의 분류 목록을 받는다
  useEffect(() => {
    setCategories([]);
    setPickedCats([]);
    if (!active || provider === 'ftb' || cfBlocked) return;
    let stale = false;
    const req = isPack ? invoke<{ ok: boolean; categories?: Category[] }>('packs_categories', { provider }) : invoke<{ ok: boolean; categories?: Category[] }>('inst_find_categories', { provider, kind });
    req.then((r) => !stale && r.ok && r.categories && setCategories(r.categories)).catch(() => {});
    return () => {
      stale = true;
    };
  }, [active, isPack, kind, provider, cfBlocked]);

  // CurseForge는 분류를 하나만 고른다
  const toggleCategory = (c: string) => setPickedCats((cur) => (cur.includes(c) ? cur.filter((x) => x !== c) : provider === 'curseforge' ? [c] : [...cur, c]));

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      if (cfBlocked || (!isPack && !targetId)) {
        setHits([]);
        return setNote('');
      }
      setNote('찾는 중...');
      try {
        const r = isPack
          ? await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('packs_search', { provider, query, offset, ...(provider === 'ftb' ? {} : { sort: effectiveSort, mc: mcFilter, loader: loaderFilter, categories: pickedCats }) })
          : await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('inst_find_search', { provider, id: targetId, kind, query, offset, sort: effectiveSort, categories: pickedCats });
        if (mine !== seq.current) return;
        if (!r.ok || !r.hits) {
          setNote(r.error ?? '찾지 못했어요.');
          if (!offset) setHits([]);
          return;
        }
        setHits((old) => (offset ? [...old, ...r.hits!] : r.hits!));
        setTotal(r.total ?? 0);
        setNote(r.hits.length || offset ? '' : `찾는 ${noun}이(가) 없어요.`);
      } catch (e) {
        if (mine === seq.current) setNote(String(e));
      }
    },
    [cfBlocked, isPack, targetId, provider, query, effectiveSort, mcFilter, loaderFilter, pickedCats, kind, noun],
  );

  // 화면이 보일 때·조건을 바꿀 때(검색어는 0.4초 뒤) 다시 찾는다
  useEffect(() => {
    if (!active) return;
    setChosen(null);
    const t = setTimeout(() => search(0), 400);
    return () => clearTimeout(t);
  }, [active, search]);

  const choose = async (h: Hit) => {
    setChosen(h);
    setVersions([]);
    setVersion('');
    setAllTypes(false);
    setDone(null);
    setNote('버전 목록을 받는 중...');
    try {
      const r = isPack
        ? await invoke<{ ok: boolean; error?: string; versions?: AnyVersion[] }>('packs_versions', { provider, projectId: h.id })
        : await invoke<{ ok: boolean; error?: string; versions?: AnyVersion[] }>('inst_find_versions', { provider, id: targetId, kind, projectId: h.id });
      if (!r.ok || !r.versions?.length) return setNote(r.error ?? (isPack ? '받을 수 있는 버전이 없어요.' : '이 인스턴스에 맞는 버전이 없어요.'));
      setVersions(r.versions);
      setVersion((r.versions.find((v) => v.type === 'release') ?? r.versions[0]).id); // 가장 새 정식 버전
      setNote('');
    } catch (e) {
      setNote(String(e));
    }
  };

  const install = async () => {
    if (!chosen || !version) return;
    setBusy(true);
    setDone(null);
    try {
      if (isPack) {
        const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider, projectId: chosen.id, versionId: version, title: chosen.title, icon: chosen.icon });
        if (!r.ok) return setNote(r.error ?? '시작하지 못했어요.');
        // 진행은 모든 인스턴스 화면의 카드에 보인다
        window.dispatchEvent(new CustomEvent<string>('mylauncher:pack-started', { detail: chosen.title }));
        setNote('');
        setDone({ text: `'${chosen.title}' 설치를 시작했어요. 진행 상황은 모든 인스턴스 화면에 보여요.`, list: true });
        return;
      }
      setNote(kind === 'mods' ? '받는 중... 필요한 다른 모드도 같이 받아요.' : '받는 중...');
      const r = await invoke<FindResult>('inst_find_install', { provider, id: targetId, kind, projectId: chosen.id, versionId: version });
      if (!r.ok) {
        setNote(r.error ?? '받지 못했어요.');
        if (r.openUrl) setDone({ text: '만든 사람이 런처에서 받는 것을 막아 둔 파일이에요. 사이트에서 직접 받아 주세요.', openUrl: r.openUrl });
        return;
      }
      setNote('');
      window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: targetId })); // 열려 있는 탭이 목록을 다시 읽게
      const n = r.added?.length ?? 1;
      setDone({ text: `'${target?.name ?? ''}'에 ${n > 1 ? `${n}개(필요한 모드 포함)를` : '1개를'} 넣었어요.`, id: targetId, tab: kind });
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(false);
    }
  };

  const releases = versions.filter((v) => v.type === 'release');
  const shownVersions = allTypes || !releases.length ? versions : releases;
  const picked = versions.find((v) => v.id === version);
  const versionLabel = (v: AnyVersion) => {
    const head = `${v.number || v.name}${v.type !== 'release' ? ` (${TYPE_LABEL[v.type] ?? v.type})` : ''}`;
    return 'loaders' in v ? `${head} · ${v.mc.slice(0, 2).join(', ')} ${v.loaders.map(loaderLabel).join(', ')}` : `${head} · ${v.date.slice(0, 10)}`;
  };
  const filterCount = (mcFilter ? 1 : 0) + (loaderFilter ? 1 : 0) + pickedCats.length;
  const targetLine = target ? `마인크래프트 ${target.mcVersion}${kind === 'mods' ? ` · ${loaderLabel(target.loader)}` : ''}에 맞는 것만 보여 줘요.` : '';

  return (
    <section className="page find-page" data-page="find" hidden={!active}>
      <div className="page-head">
        <div>
          <h1>찾기</h1>
          <p className="page-sub">모드팩은 새 인스턴스로, 모드·리소스 팩·셰이더 팩은 고른 인스턴스에 받아요.</p>
        </div>
      </div>
      <div className="find-layout">
        {/* 왼쪽: 종류 · 받을 곳 · 넣을 인스턴스 · 정렬 · 필터 */}
        <aside className="find-side" aria-label="찾기 조건">
          <div className="find-kinds" role="tablist" aria-label="종류">
            {KINDS.map((k) => (
              <button key={k.id} type="button" role="tab" aria-selected={kind === k.id} className={`find-kind${kind === k.id ? ' active' : ''}`} disabled={busy} onClick={() => setKind(k.id)}>
                {k.label}
              </button>
            ))}
          </div>
          <div className="inst-field">
            <span>받을 곳</span>
            <div className="filter-chips" role="group" aria-label="받을 곳">
              {(isPack ? (['modrinth', 'curseforge', 'ftb'] as const) : (['modrinth', 'curseforge'] as const)).map((p) => (
                <button key={p} type="button" className={p === provider ? 'filter-chip active' : 'filter-chip'} aria-pressed={p === provider} disabled={busy} onClick={() => setProvider(p)}>
                  {PROVIDER_NAME[p]}
                </button>
              ))}
            </div>
          </div>
          {!isPack && (
            <div className="inst-field">
              <span id="find-target-label">넣을 인스턴스</span>
              {targets.length ? (
                <Dropdown value={targetId} onChange={setTargetId} labelledBy="find-target-label" disabled={busy} options={targets.map((i) => ({ value: i.id, label: `${i.name} · ${i.mcVersion} ${i.loader === 'vanilla' ? '바닐라' : loaderLabel(i.loader)}` }))} />
              ) : (
                <p className="versions">{kind === 'mods' ? '모드를 넣을 수 있는 인스턴스가 없어요. 모드 로더(Forge·Fabric 등)가 있는 인스턴스를 먼저 만들어요.' : '인스턴스가 없어요.'}</p>
              )}
            </div>
          )}
          {filterable && (
            <div className="inst-field">
              <span id="find-sort-label">정렬</span>
              <Dropdown
                value={effectiveSort}
                onChange={(v) => {
                  sortTouched.current = true;
                  setSort(v);
                }}
                labelledBy="find-sort-label"
                options={provider === 'curseforge' ? SORTS.filter((s) => s.value !== 'follows') : SORTS}
              />
            </div>
          )}
          {isPack && filterable && (
            <>
              <div className="inst-field">
                <span id="find-mc-label">마인크래프트 버전</span>
                <Dropdown value={mcFilter} onChange={setMcFilter} labelledBy="find-mc-label" options={[{ value: '', label: '모든 버전' }, ...mcList.map((v) => ({ value: v, label: v }))]} />
              </div>
              <div className="inst-field">
                <span>모드 로더</span>
                <div className="filter-chips" role="group" aria-label="모드 로더">
                  {[{ id: '', label: '전체' }, ...LOADERS.filter((l) => l.id !== 'vanilla')].map((l) => (
                    <button key={l.id} type="button" className={l.id === loaderFilter ? 'filter-chip active' : 'filter-chip'} aria-pressed={l.id === loaderFilter} onClick={() => setLoaderFilter(l.id)}>
                      {l.label}
                    </button>
                  ))}
                </div>
              </div>
            </>
          )}
          {categories.length > 0 && (
            <div className="inst-field">
              <span>분류{provider === 'curseforge' ? ' (하나만)' : ''}</span>
              <div className="filter-chips find-cats" role="group" aria-label="분류">
                {categories.map((c) => (
                  <button key={c.id} type="button" className={pickedCats.includes(c.id) ? 'filter-chip active' : 'filter-chip'} aria-pressed={pickedCats.includes(c.id)} onClick={() => toggleCategory(c.id)}>
                    {provider === 'modrinth' ? categoryLabel(c.name) : c.name}
                  </button>
                ))}
              </div>
            </div>
          )}
          {filterCount > 0 && (
            <button
              type="button"
              className="link-button find-clear"
              onClick={() => {
                setMcFilter('');
                setLoaderFilter('');
                setPickedCats([]);
              }}
            >
              필터 모두 해제
            </button>
          )}
        </aside>

        {/* 오른쪽: 검색칸 + 결과, 또는 고른 것의 상세 */}
        <div className="find-main">
          {chosen ? (
            <div className="find-detail">
              <button className="link-button" type="button" disabled={busy} onClick={() => setChosen(null)}>
                ← 결과로 돌아가기
              </button>
              <div className="inst-pack-row">
                <InstIcon icon={chosen.icon} name={chosen.title} />
                <div className="inst-pack-text">
                  <strong>{chosen.title}</strong>
                  <span className="versions">{chosen.description}</span>
                  <span className="versions">{[chosen.author, `받은 수 ${count(chosen.downloads ?? 0)}`, PROVIDER_NAME[provider]].filter(Boolean).join(' · ')}</span>
                </div>
              </div>
              <div className="inst-field">
                <span id="find-version-label">버전</span>
                <Dropdown value={version} onChange={setVersion} labelledBy="find-version-label" disabled={!versions.length || busy} options={shownVersions.map((v) => ({ value: v.id, label: versionLabel(v) }))} />
              </div>
              {releases.length > 0 && releases.length < versions.length && (
                <label className="inst-check">
                  <input
                    type="checkbox"
                    checked={allTypes}
                    disabled={busy}
                    onChange={(e) => {
                      setAllTypes(e.target.checked);
                      if (!e.target.checked && !releases.some((v) => v.id === version)) setVersion(releases[0].id);
                    }}
                  />
                  <span>베타·알파 버전도 보기</span>
                </label>
              )}
              {/* 받으면 어디에 무엇이 생기는지 먼저 알려 준다 */}
              <div className="card find-where">
                {isPack ? (
                  <>
                    <strong>새 인스턴스 '{chosen.title}'로 설치돼요</strong>
                    {picked && 'loaders' in picked && (
                      <span className="versions">
                        마인크래프트 {picked.mc.join(', ')} · {picked.loaders.map(loaderLabel).join(', ') || '로더 정보 없음'} · 게임 파일과 모드도 같이 받아요
                      </span>
                    )}
                  </>
                ) : (
                  <>
                    <strong>'{target?.name ?? ''}'에 넣어요</strong>
                    <span className="versions">{kind === 'mods' ? '꼭 필요한 다른 모드(의존 모드)도 같이 받아요. 같은 이름의 파일은 덮어쓰지 않아요.' : '같은 이름의 파일은 덮어쓰지 않아요.'}</span>
                  </>
                )}
              </div>
              <div className="inst-actions">
                <button className="outline-button inst-primary" type="button" disabled={!version || busy || (!isPack && !targetId)} onClick={install}>
                  {busy ? '받는 중...' : isPack ? '새 인스턴스로 설치' : '받기'}
                </button>
              </div>
            </div>
          ) : (
            <>
              <label className="search-box">
                <span className="icon" aria-hidden="true">
                  {''}
                </span>
                <input type="search" value={query} placeholder={`${noun} 이름으로 찾기`} aria-label={`${noun} 이름으로 찾기`} onChange={(e) => setQuery(e.target.value)} />
              </label>
              {cfBlocked ? (
                <p className="versions">CurseForge는 아직 쓸 수 없어요. {isPack ? 'Modrinth나 FTB' : 'Modrinth'}에서 찾아보세요.</p>
              ) : (
                !isPack && targetLine && <p className="versions">{targetLine}</p>
              )}
              <ul className="inst-pack-list find-results">
                {hits.map((h) => (
                  <li key={h.id}>
                    <button type="button" className="inst-pack-row inst-pack-hit" onClick={() => choose(h)}>
                      <InstIcon icon={h.icon} name={h.title} />
                      <span className="inst-pack-text">
                        <strong>{h.title}</strong>
                        <span className="versions">{h.description}</span>
                        <span className="versions">{[isPack ? hitVersionLine(h) : '', h.author, `받은 수 ${count(h.downloads ?? 0)}`, h.follows ? `팔로워 ${count(h.follows)}` : ''].filter(Boolean).join(' · ')}</span>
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
            </>
          )}
          <p className="versions inst-note" role="status">
            {note}
          </p>
          {done && (
            <div className="card find-done" role="status">
              <span>{done.text}</span>
              {done.id && done.tab && (
                <button className="link-button" type="button" onClick={() => openInstanceManage(done.id!, done.tab!)}>
                  그 인스턴스에서 보기
                </button>
              )}
              {done.list && (
                <button className="link-button" type="button" onClick={() => openNewInstance('list')}>
                  모든 인스턴스 보기
                </button>
              )}
              {done.openUrl && (
                <button className="link-button" type="button" onClick={() => invoke('packs_open_link', { url: done.openUrl })}>
                  CurseForge 페이지 열기
                </button>
              )}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
