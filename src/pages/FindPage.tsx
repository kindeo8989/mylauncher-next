// 모드팩 마켓: 모드팩을 찾아 새 인스턴스로 설치한다. (모드·리소스 팩·셰이더 팩은 각 인스턴스의 콘텐츠 칸 "받기"에서 받는다)
// 왼쪽은 검색칸 · 받을 곳 · 정렬 · 버전 · 모드 로더 · 분류, 오른쪽은 카드 격자. 카드를 누르면 상세(버전 고르기 + 설치).
// 화면은 숨겨져도 남아 있어서 돌아오면 찾던 것이 그대로다. 다른 화면에서 열 때는 playFlow.openFind({ kind: 'modpacks' }).
import { useCallback, useEffect, useRef, useState } from 'react';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { openNewInstance } from '../lib/playFlow';
import { Dropdown } from '../components/Dropdown';
import { LOADERS, count, loaderLabel, type Hit, type McVersion, type PackVersion } from './instances/types';
import { InstIcon } from './instances/parts';
import { SORTS, TYPE_LABEL, categoryLabel, hitVersionLine } from './find/labels';

type Provider = 'modrinth' | 'curseforge' | 'ftb';
const PROVIDERS: { id: Provider; label: string; icon: string }[] = [
  { id: 'modrinth', label: 'Modrinth', icon: '' },
  { id: 'curseforge', label: 'CurseForge', icon: '' },
  { id: 'ftb', label: 'FTB', icon: '' },
];
const PROVIDER_NAME: Record<Provider, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', ftb: 'FTB' };

export default function FindPage({ active }: { active: boolean }) {
  const { showPage } = useApp();
  const [provider, setProvider] = useState<Provider>('modrinth');
  const [cfReady, setCfReady] = useState(true);
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState('downloads');
  const sortTouched = useRef(false);
  const [mcList, setMcList] = useState<string[]>([]);
  const [mcFilter, setMcFilter] = useState('');
  const [loaderFilter, setLoaderFilter] = useState('');
  const [categories, setCategories] = useState<{ id: string; name: string }[]>([]);
  const [cats, setCats] = useState<string[]>([]);
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [chosen, setChosen] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<PackVersion[]>([]);
  const [version, setVersion] = useState('');
  const [allTypes, setAllTypes] = useState(false);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<{ text: string; ok: boolean } | null>(null);
  const seq = useRef(0);

  const effSort = sortTouched.current ? sort : query.trim() ? 'relevance' : 'downloads';
  const filterable = provider !== 'ftb';
  const cfBlocked = provider === 'curseforge' && !cfReady;

  // 다른 화면에서 "모드팩 찾기"로 열면 처음 목록으로
  useEffect(() => {
    const onFind = () => {
      setChosen(null);
      setDone(null);
    };
    window.addEventListener('mylauncher:find', onFind);
    return () => window.removeEventListener('mylauncher:find', onFind);
  }, []);

  useEffect(() => {
    if (!active || !inTauri) return;
    invoke<{ curseforge: boolean }>('packs_providers')
      .then((r) => setCfReady(r.curseforge))
      .catch(() => {});
    if (!mcList.length)
      invoke<{ ok: boolean; versions?: McVersion[] }>('versions_minecraft')
        .then((r) => r.ok && r.versions && setMcList(r.versions.filter((v) => v.type === 'release').map((v) => v.id)))
        .catch(() => {});
  }, [active, mcList.length]);

  useEffect(() => {
    setCategories([]);
    setCats([]);
    if (!active || provider === 'ftb' || cfBlocked || !inTauri) return;
    let stale = false;
    invoke<{ ok: boolean; categories?: { id: string; name: string }[] }>('packs_categories', { provider })
      .then((r) => !stale && r.ok && r.categories && setCategories(r.categories))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [active, provider, cfBlocked]);

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      if (cfBlocked) {
        setHits([]);
        return setNote('');
      }
      setNote('찾는 중…');
      try {
        const r = await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('packs_search', { provider, query, offset, ...(provider === 'ftb' ? {} : { sort: effSort, mc: mcFilter, loader: loaderFilter, categories: cats }) });
        if (mine !== seq.current) return;
        if (!r.ok || !r.hits) {
          setNote(r.error ?? '찾지 못했어요.');
          if (!offset) setHits([]);
          return;
        }
        setHits((old) => (offset ? [...old, ...r.hits!] : r.hits!));
        setTotal(r.total ?? 0);
        setNote(r.hits.length || offset ? '' : '맞는 모드팩이 없어요.');
      } catch (e) {
        if (mine === seq.current) setNote(String(e));
      }
    },
    [cfBlocked, provider, query, effSort, mcFilter, loaderFilter, cats],
  );
  useEffect(() => {
    if (!active || !inTauri) return;
    const t = setTimeout(() => search(0), 400);
    return () => clearTimeout(t);
  }, [active, search]);

  const choose = async (h: Hit) => {
    setChosen(h);
    setVersions([]);
    setVersion('');
    setAllTypes(false);
    setDone(null);
    try {
      const r = await invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider, projectId: h.id });
      if (!r.ok || !r.versions?.length) return setDone({ text: r.error ?? '받을 수 있는 버전이 없어요.', ok: false });
      setVersions(r.versions);
      setVersion((r.versions.find((v) => v.type === 'release') ?? r.versions[0]).id);
    } catch (e) {
      setDone({ text: String(e), ok: false });
    }
  };

  const install = async () => {
    if (!chosen || !version) return;
    setBusy(true);
    setDone(null);
    try {
      const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider, projectId: chosen.id, versionId: version, title: chosen.title, icon: chosen.icon });
      if (!r.ok) return setDone({ text: r.error ?? '시작하지 못했어요.', ok: false });
      window.dispatchEvent(new CustomEvent<string>('mylauncher:pack-started', { detail: chosen.title }));
      setDone({ text: `'${chosen.title}' 설치를 시작했어요. 다른 일을 해도 돼요.`, ok: true });
    } catch (e) {
      setDone({ text: String(e), ok: false });
    } finally {
      setBusy(false);
    }
  };

  const releases = versions.filter((v) => v.type === 'release');
  const shownVersions = allTypes || !releases.length ? versions : releases;
  const picked = versions.find((v) => v.id === version);
  const versionLabel = (v: PackVersion) => `${v.number || v.name}${v.type !== 'release' ? ` (${TYPE_LABEL[v.type] ?? v.type})` : ''} · ${v.mc.slice(0, 2).join(', ')} ${v.loaders.map(loaderLabel).join(', ')}`;
  const filterCount = (mcFilter ? 1 : 0) + (loaderFilter ? 1 : 0) + cats.length;

  // ---- 상세 ----
  if (chosen)
    return (
      <section className="page market" data-page="find" hidden={!active}>
        <button type="button" className="link-button market-back" disabled={busy} onClick={() => setChosen(null)}>
          ← 모드팩 마켓
        </button>
        <div className="market-detail">
          <div className="market-detail-main">
            <div className="market-detail-head">
              <InstIcon icon={chosen.icon} name={chosen.title} />
              <div>
                <h1>{chosen.title}</h1>
                <p className="versions">{[chosen.author, PROVIDER_NAME[provider]].filter(Boolean).join(' · ')}</p>
              </div>
            </div>
            <div className="market-facts">
              <div className="card">
                <small>받은 수</small>
                <strong>{count(chosen.downloads ?? 0)}</strong>
              </div>
              {chosen.follows ? (
                <div className="card">
                  <small>팔로워</small>
                  <strong>{count(chosen.follows)}</strong>
                </div>
              ) : null}
              {hitVersionLine(chosen) && (
                <div className="card">
                  <small>지원</small>
                  <strong>{hitVersionLine(chosen)}</strong>
                </div>
              )}
              {versions[0] && (
                <div className="card">
                  <small>최근 업데이트</small>
                  <strong>{versions[0].date.slice(0, 10)}</strong>
                </div>
              )}
              {versions.length > 0 && (
                <div className="card">
                  <small>받을 수 있는 버전</small>
                  <strong>{versions.length}개</strong>
                </div>
              )}
            </div>
            <h2>소개</h2>
            <p className="market-desc">{chosen.description || '설명이 없어요.'}</p>
            <p className="versions">만든 사람이 쓴 소개라 영어일 수 있어요. 설치하면 새 인스턴스가 생기고, 게임 파일과 모드를 같이 받아요.</p>
          </div>
          <aside className="card market-install">
            <h2>새 인스턴스로 설치</h2>
            <div className="inst-field">
              <span id="market-ver">버전</span>
              <Dropdown value={version} onChange={setVersion} labelledBy="market-ver" disabled={!versions.length || busy} options={shownVersions.map((v) => ({ value: v.id, label: versionLabel(v) }))} />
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
            {picked && (
              <dl className="cv-info">
                <dt>인스턴스 이름</dt>
                <dd>{chosen.title}</dd>
                <dt>마인크래프트</dt>
                <dd>{picked.mc.join(', ') || '-'}</dd>
                <dt>모드 로더</dt>
                <dd>{picked.loaders.map(loaderLabel).join(', ') || '-'}</dd>
              </dl>
            )}
            <button type="button" className="outline-button inst-primary" disabled={!version || busy} onClick={install}>
              {busy ? '시작하는 중…' : '설치'}
            </button>
            <p className="versions">게임 파일과 모드도 같이 받아요. 설치하는 동안 다른 일을 해도 돼요.</p>
            {done && (
              <div className={`market-done${done.ok ? '' : ' bad'}`} role="status">
                <span>{done.text}</span>
                {done.ok && (
                  <button type="button" className="link-button" onClick={() => showPage('instances')}>
                    진행 보기
                  </button>
                )}
              </div>
            )}
          </aside>
        </div>
      </section>
    );

  // ---- 목록 ----
  return (
    <section className="page market" data-page="find" hidden={!active}>
      <div className="market-head">
        <h1>모드팩 마켓</h1>
        <span className="ihead-space"></span>
        <button type="button" className="outline-button cv-folder" onClick={() => openNewInstance('import')}>
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          파일 불러오기
        </button>
        <button type="button" className="outline-button cv-folder" onClick={() => openNewInstance('create')}>
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          직접 만들기
        </button>
      </div>
      <div className="market-layout">
        <aside className="market-side" aria-label="찾기 조건">
          <label className="search-box">
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <input type="search" value={query} placeholder="모드팩 찾기" aria-label="모드팩 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
          <div className="inst-field">
            <span>받을 곳</span>
            <div className="market-srcs" role="group" aria-label="받을 곳">
              {PROVIDERS.map((p) => (
                <button key={p.id} type="button" className={p.id === provider ? 'on' : ''} aria-pressed={p.id === provider} onClick={() => setProvider(p.id)}>
                  <span className="icon" aria-hidden="true">
                    {p.icon}
                  </span>
                  {p.label}
                </button>
              ))}
            </div>
          </div>
          {filterable && (
            <>
              <div className="inst-field">
                <span id="market-sort">정렬</span>
                <Dropdown
                  value={effSort}
                  onChange={(v) => {
                    sortTouched.current = true;
                    setSort(v);
                  }}
                  labelledBy="market-sort"
                  options={provider === 'curseforge' ? SORTS.filter((s) => s.value !== 'follows') : SORTS}
                />
              </div>
              <div className="inst-field">
                <span id="market-mc">마인크래프트 버전</span>
                <Dropdown value={mcFilter} onChange={setMcFilter} labelledBy="market-mc" options={[{ value: '', label: '모든 버전' }, ...mcList.map((v) => ({ value: v, label: v }))]} />
              </div>
              <div className="inst-field">
                <span>모드 로더</span>
                <div className="filter-chips" role="group" aria-label="모드 로더">
                  {[{ id: '', label: '모두' }, ...LOADERS.filter((l) => l.id !== 'vanilla')].map((l) => (
                    <button key={l.id} type="button" className={`filter-chip${l.id === loaderFilter ? ' active' : ''}`} aria-pressed={l.id === loaderFilter} onClick={() => setLoaderFilter(l.id)}>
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
              <div className="filter-chips" role="group" aria-label="분류">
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
          {filterCount > 0 && (
            <button
              type="button"
              className="link-button"
              onClick={() => {
                setMcFilter('');
                setLoaderFilter('');
                setCats([]);
              }}
            >
              필터 모두 해제
            </button>
          )}
        </aside>
        <div className="market-main">
          {cfBlocked && <p className="versions">CurseForge는 아직 쓸 수 없어요. Modrinth나 FTB에서 찾아보세요.</p>}
          {total > 0 && <p className="versions market-count">{count(total)} 개 찾음 · 소개는 만든 사람이 써서 영어일 수 있어요</p>}
          {/* 결과는 한 줄에 하나씩 아래로 (CurseForge 앱처럼): 큰 아이콘 · 이름·만든 사람 · 설명 한 줄 · 아래 정보 줄 · 오른쪽 [설치] */}
          <ul className="market-list">
            {hits.map((h) => (
              <li key={h.id} className="market-row" onClick={() => choose(h)}>
                <InstIcon icon={h.icon} name={h.title} />
                <div className="market-row-main">
                  <div className="market-row-title">
                    <button type="button" className="market-row-name" onClick={(e) => (e.stopPropagation(), choose(h))}>
                      {h.title}
                    </button>
                    {h.author && <span className="versions">by {h.author}</span>}
                  </div>
                  <p className="market-row-desc">{h.description}</p>
                  <div className="market-row-foot">
                    <span>
                      <span className="icon" aria-hidden="true">
                        {''}
                      </span>
                      {count(h.downloads ?? 0)}회
                    </span>
                    {h.follows ? (
                      <span>
                        <span className="icon" aria-hidden="true">
                          {''}
                        </span>
                        {count(h.follows)}
                      </span>
                    ) : null}
                    {hitVersionLine(h) && (
                      <span>
                        <span className="icon" aria-hidden="true">
                          {''}
                        </span>
                        {hitVersionLine(h)}
                      </span>
                    )}
                  </div>
                </div>
                <button type="button" className="outline-button market-row-install" onClick={(e) => (e.stopPropagation(), choose(h))}>
                  보기
                </button>
              </li>
            ))}
          </ul>
          {note && (
            <p className="versions" role="status">
              {note}
            </p>
          )}
          {hits.length > 0 && hits.length < total && (
            <button type="button" className="outline-button market-more" onClick={() => search(hits.length)}>
              더 보기
            </button>
          )}
        </div>
      </div>
    </section>
  );
}
