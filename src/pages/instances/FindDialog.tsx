// 찾아서 받기 창: Modrinth·CurseForge에서 이 인스턴스에 맞는 모드·리소스 팩·셰이더 팩을 찾아 버전을 골라 받는다.
// 정렬(관련성·다운로드·팔로우·최신·업데이트순)과 분류 필터가 있다. 모드는 꼭 필요한 다른 모드(의존 모드)도 Rust가 같이 받는다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { Dropdown } from '../../components/Dropdown';
import { count, loaderLabel, type FindKind, type FindResult, type Hit, type Instance, type ModVersion } from './types';
import { InstIcon, useDialog } from './parts';

const TYPE_LABEL: Record<string, string> = { release: '정식', beta: '베타', alpha: '알파' };

export const SORTS = [
  { value: 'relevance', label: '관련성순' },
  { value: 'downloads', label: '다운로드순' },
  { value: 'follows', label: '팔로우순' },
  { value: 'newest', label: '최신순' },
  { value: 'updated', label: '업데이트순' },
];

const KIND_TEXT: Record<FindKind, { title: string; query: string; noun: string }> = {
  mods: { title: '모드 찾기', query: '모드 이름으로 찾기', noun: '모드' },
  resourcepacks: { title: '리소스 팩 찾기', query: '리소스 팩 이름으로 찾기', noun: '리소스 팩' },
  shaderpacks: { title: '셰이더 팩 찾기', query: '셰이더 팩 이름으로 찾기', noun: '셰이더 팩' },
};

// Modrinth 분류 이름의 한국어 (없는 것은 영문 그대로 보여 준다)
const CATEGORY_LABEL: Record<string, string> = {
  adventure: '모험',
  cursed: '저주',
  decoration: '장식',
  economy: '경제',
  equipment: '장비',
  food: '음식',
  'game-mechanics': '게임 규칙',
  library: '라이브러리',
  magic: '마법',
  management: '관리',
  minigame: '미니게임',
  mobs: '몹',
  optimization: '최적화',
  social: '소셜',
  storage: '저장',
  technology: '기술',
  transportation: '운송',
  utility: '유틸리티',
  worldgen: '월드 생성',
  audio: '소리',
  blocks: '블록',
  combat: '전투',
  entities: '엔티티',
  environment: '환경',
  fonts: '글꼴',
  gui: '화면(GUI)',
  items: '아이템',
  locale: '언어',
  modded: '모드 지원',
  models: '모델',
  realistic: '사실적',
  simplistic: '단순한',
  themed: '테마',
  tweaks: '개선',
  'vanilla-like': '바닐라 느낌',
  cartoon: '카툰',
  fantasy: '판타지',
  foliage: '식물',
  'path-tracing': '패스 트레이싱',
  pbr: 'PBR',
  potato: '저사양',
  low: '낮은 사양',
  medium: '중간 사양',
  high: '높은 사양',
  reflections: '반사',
  'semi-realistic': '준사실적',
  screenshot: '스크린샷용',
  'core-shaders': '코어 셰이더',
  challenging: '도전적',
  'kitchen-sink': '종합',
  lightweight: '경량',
  multiplayer: '멀티플레이',
  quests: '퀘스트',
  atmosphere: '대기',
  bloom: '블룸',
  'colored-lighting': '색깔 조명',
  shadows: '그림자',
};
export const categoryLabel = (c: string) => CATEGORY_LABEL[c] ?? c;

type Provider = 'modrinth' | 'curseforge';
const PROVIDER_NAME: Record<Provider, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge' };
interface Category {
  id: string;
  name: string;
}

export function FindDialog({ open, inst, kind, onClose, onInstalled }: { open: boolean; inst: Instance; kind: FindKind; onClose: () => void; onInstalled: (r: FindResult) => void }) {
  const ref = useDialog(open);
  const text = KIND_TEXT[kind];
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState('downloads');
  const sortTouched = useRef(false); // 직접 고르기 전에는 검색어가 있으면 관련성순, 없으면 다운로드순
  const [provider, setProvider] = useState<Provider>('modrinth');
  const [cfReady, setCfReady] = useState(true); // CurseForge API 열쇠가 있는지 (없으면 안내만)
  const [openUrl, setOpenUrl] = useState(''); // 만든 사람이 받기를 막은 파일의 사이트 페이지
  const [categories, setCategories] = useState<Category[]>([]); // 고를 수 있는 분류
  const [picked, setPickedCats] = useState<string[]>([]); // 고른 분류
  const [showCats, setShowCats] = useState(false);
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [chosen, setChosen] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<ModVersion[]>([]);
  const [version, setVersion] = useState('');
  const [allTypes, setAllTypes] = useState(false); // 베타·알파 버전도 보기
  const [busy, setBusy] = useState(false);
  const seq = useRef(0);
  const id = inst.id;

  const effectiveSort = sortTouched.current ? sort : query.trim() ? 'relevance' : 'downloads';

  useEffect(() => {
    if (open) invoke<{ curseforge: boolean }>('packs_providers').then((r) => setCfReady(r.curseforge)).catch(() => {});
  }, [open]);

  // 받는 곳을 바꾸면 분류를 비우고, 열 때·곳을 바꿀 때 그 곳의 분류 목록을 받는다 (못 받으면 분류 필터는 숨긴다)
  useEffect(() => {
    setCategories([]);
    setPickedCats([]);
    setShowCats(false);
    if (!open || (provider === 'curseforge' && !cfReady)) return;
    let stale = false;
    invoke<{ ok: boolean; categories?: Category[] }>('inst_find_categories', { provider, kind })
      .then((r) => !stale && r.ok && r.categories && setCategories(r.categories))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [open, kind, provider, cfReady]);

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      if (provider === 'curseforge' && !cfReady) {
        setHits([]);
        return setNote('');
      }
      setNote('찾는 중...');
      try {
        const r = await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('inst_find_search', { provider, id, kind, query, offset, sort: effectiveSort, categories: picked });
        if (mine !== seq.current) return;
        if (!r.ok || !r.hits) {
          setNote(r.error ?? '찾지 못했어요.');
          if (!offset) setHits([]);
          return;
        }
        setHits((old) => (offset ? [...old, ...r.hits!] : r.hits!));
        setTotal(r.total ?? 0);
        setNote(r.hits.length || offset ? '' : `찾는 ${text.noun}이(가) 없어요.`);
      } catch (e) {
        if (mine === seq.current) setNote(String(e));
      }
    },
    [provider, cfReady, id, kind, query, effectiveSort, picked, text.noun],
  );

  // 열 때·검색어·정렬·분류를 고칠 때(0.4초 뒤) 다시 찾는다
  useEffect(() => {
    if (!open) return;
    setChosen(null);
    const t = setTimeout(() => search(0), 400);
    return () => clearTimeout(t);
  }, [open, search]);

  // CurseForge는 분류를 하나만 고른다
  const toggleCategory = (c: string) => setPickedCats((cur) => (cur.includes(c) ? cur.filter((x) => x !== c) : provider === 'curseforge' ? [c] : [...cur, c]));

  const choose = async (h: Hit) => {
    setChosen(h);
    setVersions([]);
    setVersion('');
    setAllTypes(false);
    setNote('버전 목록을 받는 중...');
    try {
      const r = await invoke<{ ok: boolean; error?: string; versions?: ModVersion[] }>('inst_find_versions', { provider, id, kind, projectId: h.id });
      if (!r.ok || !r.versions?.length) return setNote(r.error ?? '이 인스턴스에 맞는 버전이 없어요.');
      setVersions(r.versions);
      setVersion((r.versions.find((v) => v.type === 'release') ?? r.versions[0]).id);
      setNote('');
    } catch (e) {
      setNote(String(e));
    }
  };

  const install = async () => {
    if (!chosen || !version) return;
    setBusy(true);
    setOpenUrl('');
    setNote(kind === 'mods' ? '받는 중... 필요한 다른 모드도 같이 받아요.' : '받는 중...');
    try {
      const r = await invoke<FindResult>('inst_find_install', { provider, id, kind, projectId: chosen.id, versionId: version });
      if (!r.ok) {
        setOpenUrl(r.openUrl ?? '');
        return setNote(r.error ?? '받지 못했어요.');
      }
      onInstalled(r);
      onClose();
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(false);
    }
  };

  // 정식 버전만 보여 주고, 체크하면 베타·알파도 보인다 (정식이 하나도 없으면 전부)
  const releases = versions.filter((v) => v.type === 'release');
  const shownVersions = allTypes || !releases.length ? versions : releases;
  const target = kind === 'mods' ? `마인크래프트 ${inst.mcVersion} · ${loaderLabel(inst.loader)}` : `마인크래프트 ${inst.mcVersion}`;
  const labelId = `inst-find-${kind}`;
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog inst-dialog-wide" aria-labelledby={`${labelId}-title`} onClose={() => !busy && onClose()} onCancel={(e) => busy && e.preventDefault()}>
      <div className="notice-dialog-body">
        <h2 id={`${labelId}-title`}>{text.title}</h2>
        <div className="filter-chips inst-providers" role="group" aria-label="받을 곳">
          {(['modrinth', 'curseforge'] as const).map((p) => (
            <button key={p} type="button" className={p === provider ? 'filter-chip active' : 'filter-chip'} aria-pressed={p === provider} disabled={busy} onClick={() => { setProvider(p); setChosen(null); setOpenUrl(''); }}>
              {PROVIDER_NAME[p]}
            </button>
          ))}
        </div>
        {provider === 'curseforge' && !cfReady ? (
          <p className="versions inst-note">CurseForge는 아직 쓸 수 없어요. Modrinth에서 찾아보세요. (런처 주인용: API 열쇠를 데이터 폴더의 curseforge-api-key.txt에 한 줄로 넣고 다시 열면 돼요)</p>
        ) : (
          <p className="versions">{PROVIDER_NAME[provider]}에서 {target}에 맞는 {text.noun}만 보여 줘요.</p>
        )}
        {chosen ? null : (
          <>
            <div className="inst-pack-tools">
              <label className="search-box">
                <span className="icon" aria-hidden="true">
                  {''}
                </span>
                <input type="search" value={query} placeholder={text.query} aria-label={text.query} onChange={(e) => setQuery(e.target.value)} />
              </label>
              <div className="inst-sort">
                <Dropdown
                  value={effectiveSort}
                  onChange={(v) => {
                    sortTouched.current = true;
                    setSort(v);
                  }}
                  ariaLabel="정렬"
                  fit
                  options={SORTS}
                />
              </div>
              {categories.length > 0 && (
                <button className={`outline-button${showCats || picked.length ? ' active' : ''}`} type="button" aria-expanded={showCats} onClick={() => setShowCats((s) => !s)}>
                  분류{picked.length ? ` (${picked.length})` : ''}
                </button>
              )}
            </div>
            {showCats && (
              <div className="filter-chips inst-cats" role="group" aria-label="분류">
                {categories.map((c) => (
                  <button key={c.id} type="button" className={picked.includes(c.id) ? 'filter-chip active' : 'filter-chip'} aria-pressed={picked.includes(c.id)} onClick={() => toggleCategory(c.id)}>
                    {provider === 'modrinth' ? categoryLabel(c.name) : c.name}
                  </button>
                ))}
                {picked.length > 0 && (
                  <button type="button" className="link-button" onClick={() => setPickedCats([])}>
                    분류 모두 해제
                  </button>
                )}
              </div>
            )}
          </>
        )}
        {chosen ? (
          <div className="inst-pack-detail">
            <button className="link-button" type="button" disabled={busy} onClick={() => setChosen(null)}>
              ← 목록으로
            </button>
            <div className="inst-pack-row">
              <InstIcon icon={chosen.icon} />
              <div>
                <strong>{chosen.title}</strong>
                <p className="versions">{chosen.description}</p>
              </div>
            </div>
            <div className="inst-field">
              <span id={`${labelId}-version`}>버전</span>
              <Dropdown
                value={version}
                onChange={setVersion}
                labelledBy={`${labelId}-version`}
                disabled={!versions.length || busy}
                options={shownVersions.map((v) => ({ value: v.id, label: `${v.number || v.name}${v.type !== 'release' ? ` (${TYPE_LABEL[v.type] ?? v.type})` : ''} · ${v.date.slice(0, 10)}` }))}
              />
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
          </div>
        ) : (
          <ul className="inst-pack-list">
            {hits.map((h) => (
              <li key={h.id}>
                <button type="button" className="inst-pack-row inst-pack-hit" onClick={() => choose(h)}>
                  <InstIcon icon={h.icon} />
                  <span className="inst-pack-text">
                    <strong>{h.title}</strong>
                    <span className="versions">{h.description}</span>
                    <span className="versions">
                      {h.author ? `${h.author} · ` : ''}받은 수 {count(h.downloads ?? 0)}
                      {h.follows ? ` · 팔로워 ${count(h.follows)}` : ''}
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
          {note}{' '}
          {openUrl && (
            <button className="link-button" type="button" onClick={() => invoke('packs_open_link', { url: openUrl })}>
              CurseForge 페이지 열기
            </button>
          )}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" disabled={busy} onClick={onClose}>
            닫기
          </button>
          {chosen && (
            <button className="outline-button inst-primary" type="button" disabled={!version || busy} onClick={install}>
              {busy ? '받는 중...' : '받기'}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
