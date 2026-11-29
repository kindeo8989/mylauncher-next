// 모드팩 찾기 창: Modrinth·CurseForge·FTB에서 찾아 버전을 골라 설치한다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { Dropdown } from '../../components/Dropdown';
import { LOADERS, count, loaderLabel, type Hit, type McVersion, type PackVersion } from './types';
import { InstIcon, useDialog } from './parts';
import { SORTS, categoryLabel } from './FindDialog';

const TYPE_LABEL: Record<string, string> = { release: '정식', beta: '베타', alpha: '알파' };
const LOADER_IDS = new Set<string>(LOADERS.map((l) => l.id).filter((id) => id !== 'vanilla'));

// 검색 결과 줄에 보일 "MC 1.20.1–1.21.1 · Forge, Fabric". 정식 버전 번호(숫자.숫자…)만 골라 가장 낮은 것과 높은 것을 쓴다.
const cmpMc = (a: string, b: string) => {
  const x = a.split('.').map(Number);
  const y = b.split('.').map(Number);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
  return 0;
};
export function hitVersionLine(h: Hit): string {
  const mc = (h.mc ?? []).filter((v) => /^\d+(\.\d+)+$/.test(v)).sort(cmpMc);
  const loaders = (h.loaders ?? []).filter((l) => LOADER_IDS.has(l)).map(loaderLabel);
  const parts = [mc.length ? `MC ${mc[0]}${mc.length > 1 ? `–${mc[mc.length - 1]}` : ''}` : '', loaders.join(', ')].filter(Boolean);
  return parts.join(' · ');
}

// ---- 모드팩 찾기 ----
export function PackDialog({ open, onClose, onStarted }: { open: boolean; onClose: () => void; onStarted: (title: string) => void }) {
  const ref = useDialog(open);
  const [providers, setProviders] = useState<{ curseforge: boolean; curseforgeKeyFile: string }>({ curseforge: false, curseforgeKeyFile: '' });
  const [provider, setProvider] = useState<'modrinth' | 'curseforge' | 'ftb'>('modrinth');
  const [query, setQuery] = useState('');
  // 정렬·필터 (FTB는 지원하지 않아 숨긴다)
  const [sort, setSort] = useState('downloads');
  const sortTouched = useRef(false); // 직접 고르기 전에는 검색어가 있으면 관련성순, 없으면 다운로드순
  const [showFilters, setShowFilters] = useState(false);
  const [mcFilter, setMcFilter] = useState(''); // 빈 값 = 모든 버전
  const [mcList, setMcList] = useState<string[]>([]);
  const [loaderFilter, setLoaderFilter] = useState('');
  const [categories, setCategories] = useState<{ id: string; name: string }[]>([]);
  const [pickedCats, setPickedCats] = useState<string[]>([]);
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [picked, setPicked] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<PackVersion[]>([]);
  const [version, setVersion] = useState('');
  const [allTypes, setAllTypes] = useState(false); // 베타·알파 버전도 보기
  const seq = useRef(0);

  useEffect(() => {
    if (open) invoke<{ curseforge: boolean; curseforgeKeyFile: string }>('packs_providers').then(setProviders).catch(() => {});
  }, [open]);

  const filterable = provider !== 'ftb';
  const effectiveSort = sortTouched.current ? sort : query.trim() ? 'relevance' : 'downloads';
  const filterCount = (mcFilter ? 1 : 0) + (loaderFilter ? 1 : 0) + pickedCats.length;

  // 마인크래프트 버전 목록은 열 때 한 번 받는다
  useEffect(() => {
    if (!open || mcList.length) return;
    invoke<{ ok: boolean; versions?: McVersion[] }>('versions_minecraft')
      .then((r) => r.ok && r.versions && setMcList(r.versions.filter((v) => v.type === 'release').map((v) => v.id)))
      .catch(() => {});
  }, [open, mcList.length]);

  // 받는 곳을 바꾸면 분류를 비우고 그 곳의 분류 목록을 받는다 (CurseForge 열쇠가 없으면 받지 않는다)
  useEffect(() => {
    setCategories([]);
    setPickedCats([]);
    if (!open || provider === 'ftb' || (provider === 'curseforge' && !providers.curseforge)) return;
    let stale = false;
    invoke<{ ok: boolean; categories?: { id: string; name: string }[] }>('packs_categories', { provider })
      .then((r) => !stale && r.ok && r.categories && setCategories(r.categories))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [open, provider, providers.curseforge]);

  // CurseForge는 분류를 하나만 고른다
  const toggleCategory = (c: string) => setPickedCats((cur) => (cur.includes(c) ? cur.filter((x) => x !== c) : provider === 'curseforge' ? [c] : [...cur, c]));

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      setNote('찾는 중...');
      try {
        const extra = provider === 'ftb' ? {} : { sort: effectiveSort, mc: mcFilter, loader: loaderFilter, categories: pickedCats };
        const r = await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('packs_search', { provider, query, offset, ...extra });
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
    [provider, query, effectiveSort, mcFilter, loaderFilter, pickedCats],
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
      setAllTypes(false);
      // 처음 고르는 버전은 가장 새 정식 버전 (정식이 없으면 가장 새 버전)
      setVersion((r.versions.find((v) => v.type === 'release') ?? r.versions[0]).id);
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
  // 정식 버전만 보여 주고, 체크하면 베타·알파도 보인다 (정식이 하나도 없으면 전부)
  const releases = versions.filter((v) => v.type === 'release');
  const shownVersions = allTypes || !releases.length ? versions : releases;
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog inst-dialog-wide" aria-labelledby="inst-pack-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="inst-pack-title">모드팩 찾기</h2>
        <div className="inst-pack-tools">
          <div className="filter-chips inst-providers" role="group" aria-label="받을 곳">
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
            <input type="search" value={query} placeholder="모드팩 이름" aria-label="모드팩 이름으로 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
          {filterable && !picked && (
            <>
              <div className="inst-sort">
                <Dropdown
                  value={effectiveSort}
                  onChange={(v) => {
                    sortTouched.current = true;
                    setSort(v);
                  }}
                  ariaLabel="정렬"
                  fit
                  options={provider === 'curseforge' ? SORTS.filter((s) => s.value !== 'follows') : SORTS}
                />
              </div>
              <button className={`outline-button${showFilters || filterCount ? ' active' : ''}`} type="button" aria-expanded={showFilters} onClick={() => setShowFilters((s) => !s)}>
                필터{filterCount ? ` (${filterCount})` : ''}
              </button>
            </>
          )}
        </div>
        {filterable && showFilters && !picked && (
          <div className="inst-filters">
            <div className="inst-field">
              <span id="inst-pack-mc-label">마인크래프트 버전</span>
              <Dropdown value={mcFilter} onChange={setMcFilter} labelledBy="inst-pack-mc-label" fit options={[{ value: '', label: '모든 버전' }, ...mcList.map((v) => ({ value: v, label: v }))]} />
            </div>
            <div className="inst-field">
              <span>모드 로더</span>
              <div className="filter-chips inst-providers" role="group" aria-label="모드 로더">
                {[{ id: '', label: '전체' }, ...LOADERS.filter((l) => l.id !== 'vanilla')].map((l) => (
                  <button key={l.id} type="button" className={l.id === loaderFilter ? 'filter-chip active' : 'filter-chip'} aria-pressed={l.id === loaderFilter} onClick={() => setLoaderFilter(l.id)}>
                    {l.label}
                  </button>
                ))}
              </div>
            </div>
            {categories.length > 0 && (
              <div className="inst-field">
                <span>분류{provider === 'curseforge' ? ' (하나만)' : ''}</span>
                <div className="filter-chips inst-cats" role="group" aria-label="분류">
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
                className="link-button"
                onClick={() => {
                  setMcFilter('');
                  setLoaderFilter('');
                  setPickedCats([]);
                }}
              >
                필터 모두 해제
              </button>
            )}
          </div>
        )}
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
            <div className="inst-field">
              <span id="inst-pack-version-label">버전</span>
              <Dropdown
                value={version}
                onChange={setVersion}
                labelledBy="inst-pack-version-label"
                disabled={!versions.length}
                options={shownVersions.map((v) => ({ value: v.id, label: `${v.number || v.name}${v.type !== 'release' ? ` (${TYPE_LABEL[v.type] ?? v.type})` : ''} · ${v.mc.slice(0, 2).join(', ')} ${v.loaders.map(loaderLabel).join(', ')}` }))}
              />
            </div>
            {releases.length > 0 && releases.length < versions.length && (
              <label className="inst-check">
                <input
                  type="checkbox"
                  checked={allTypes}
                  onChange={(e) => {
                    setAllTypes(e.target.checked);
                    if (!e.target.checked && !releases.some((v) => v.id === version)) setVersion(releases[0].id);
                  }}
                />
                <span>베타·알파 버전도 보기</span>
              </label>
            )}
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
                      {[hitVersionLine(h), h.author, `받은 수 ${count(h.downloads ?? 0)}`].filter(Boolean).join(' · ')}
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
