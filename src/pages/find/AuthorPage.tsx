// 제작자 페이지: 상세의 [만든 사람]을 누르면 열리는 화면 (CurseForge의 제작자 화면처럼).
// 위에 사진·이름·받은 수·가입한 때, 아래에 그 제작자의 프로젝트 카드(모드팩·모드·…). 정렬·종류 거르기가 있고, 카드를 누르면 그 상세.
// Modrinth는 제작자 이름(단체가 올린 것은 단체 id), CurseForge는 숫자 id로 찾는다 (Rust packs_by_author, 모든 종류 최대 100개를 한 번에).
// 가입일은 Modrinth만 준다. 사진은 둘 다 (CurseForge는 Rust가 받아 data: 주소로 넘긴다).
import { useEffect, useMemo, useState } from 'react';
import NetImg from '../../components/NetImg';
import BackButton from '../../components/BackButton';
import { Dropdown } from '../../components/Dropdown';
import { G, Ico } from '../../components/Ico';
import { invoke } from '../../lib/tauri';
import { josa } from '../../lib/josa';
import { settleSelf } from '../../lib/animOnce';
import { InstIcon } from '../instances/parts';
import { count, type Hit } from '../instances/types';
import { PROVIDER_NAME, type CatProvider, type Found } from './useFindSearch';

export interface AuthorRef {
  provider: CatProvider;
  who: string; // Modrinth는 이름, CurseForge는 숫자 id
  name: string; // 화면에 보일 이름
  org?: boolean; // Modrinth 단체 (who는 단체 id)
}

interface AuthorResult {
  ok: boolean;
  error?: string;
  hits?: Hit[];
  profile?: { icon: string | null; created: string | null };
}

// Rust가 각 줄에 붙이는 kind의 화면 이름 (보이는 순서)
const KIND_NAME: Record<string, string> = { modpacks: '모드팩', mods: '모드', plugins: '플러그인', shaderpacks: '셰이더 팩', resourcepacks: '리소스 팩', datapacks: '데이터 팩', worlds: '월드' };

// 가입한 지 얼마나 됐는지 ("3년", "5개월", "한 달 안")
const since = (iso: string | null | undefined) => {
  const t = iso ? Date.parse(iso) : NaN;
  if (Number.isNaN(t)) return '';
  const months = Math.floor((Date.now() - t) / (30.4 * 86_400_000));
  return months >= 12 ? `${Math.floor(months / 12)}년` : months >= 1 ? `${months}개월` : '한 달 안';
};

// 정렬 4가지: 다운로드(받은 수)·업데이트 × 높은(최근) 순·낮은(오래된) 순
const SORTS = [
  { value: 'downloads-desc', label: '다운로드 높은 순' },
  { value: 'downloads-asc', label: '다운로드 낮은 순' },
  { value: 'updated-desc', label: '업데이트 최신 순' },
  { value: 'updated-asc', label: '업데이트 오래된 순' },
];

export default function AuthorPage({ active, hidden, author, onOpen }: { active: boolean; hidden: boolean; author: AuthorRef; onOpen: (h: Found) => void }) {
  const [result, setResult] = useState<AuthorResult | null>(null);
  const [sort, setSort] = useState('downloads-desc');
  const [picked, setPicked] = useState<string[]>([]); // 보일 종류 (비면 모두)
  useEffect(() => {
    let stale = false;
    invoke<AuthorResult>('packs_by_author', { provider: author.provider, who: author.who, org: author.org ?? false })
      .then((r) => !stale && setResult(r))
      .catch((e) => !stale && setResult({ ok: false, error: String(e) }));
    return () => {
      stale = true;
    };
  }, [author.provider, author.who, author.org]);

  const all = useMemo(() => (result?.hits ?? []).map((h): Found => ({ ...h, provider: author.provider })), [result, author.provider]);
  const kinds = useMemo(() => Object.keys(KIND_NAME).map((k) => ({ id: k, n: all.filter((h) => h.kind === k).length })).filter((k) => k.n > 0), [all]);
  const shown = useMemo(() => {
    const [key, dir] = sort.split('-');
    const desc = dir === 'desc';
    const by = (a: Found, b: Found) => (key === 'downloads' ? (a.downloads ?? 0) - (b.downloads ?? 0) : (Date.parse(a.updated ?? '') || 0) - (Date.parse(b.updated ?? '') || 0));
    return all.filter((h) => !picked.length || picked.includes(h.kind ?? '')).sort((a, b) => (desc ? by(b, a) : by(a, b)));
  }, [all, picked, sort]);

  const downloads = all.reduce((sum, h) => sum + (h.downloads ?? 0), 0);
  const member = since(result?.profile?.created);
  const facts = [PROVIDER_NAME[author.provider], all.length > 0 && `받은 수 ${count(downloads)}`, member && `가입한 지 ${member}`].filter(Boolean);
  const icon = result?.profile?.icon ?? null;
  const banner = icon ?? all[0]?.icon ?? null;
  // 전체('')를 누르거나 모든 종류를 다 체크하면 거르지 않는 상태(전체)로
  const togglePick = (k: string) =>
    setPicked((p) => {
      if (!k) return [];
      const next = p.includes(k) ? p.filter((x) => x !== k) : [...p, k];
      return next.length >= kinds.length ? [] : next;
    });

  return (
    <section className="page pd fa" data-page="find" hidden={!active || hidden} aria-label={`${author.name}의 프로젝트`} onAnimationEnd={settleSelf}>
      <header className="pd-head">
        {banner && <NetImg className="pd-banner blur" src={banner} alt="" draggable={false} />}
        <BackButton className="back-sq pd-back" />
        <div className="pd-title">
          <InstIcon icon={icon} name={author.name} />
          <div className="pd-who">
            <h1 title={author.name}>
              {author.name}
              <span className="fa-badge">{author.org ? '단체' : '제작자'}</span>
            </h1>
            <p>
              {facts.map((f, n) => (
                <span key={n}>{f}</span>
              ))}
            </p>
          </div>
        </div>
      </header>
      <div className="fa-body">
        <div className="fa-bar">
          <span className="fa-tab">프로젝트{result?.ok ? ` ${all.length}` : ''}</span>
          {all.length > 0 && (
            <div className="fa-tools">
              <Dropdown fit className="fa-sort" value={sort} onChange={setSort} ariaLabel="정렬" options={SORTS} />
              {kinds.length > 1 && (
                <Dropdown
                  fit
                  className="fa-kinds"
                  value=""
                  onChange={() => {}}
                  ariaLabel="종류 거르기"
                  options={[{ value: '', label: '전체', icon: <span className="dd-count">{all.length}</span> }, ...kinds.map((k) => ({ value: k.id, label: KIND_NAME[k.id], icon: <span className="dd-count">{k.n}</span> }))]}
                  multi={{ values: picked.length ? picked : [''], onToggle: togglePick, label: picked.length ? `종류 ${picked.length}` : '종류' }}
                />
              )}
            </div>
          )}
        </div>
        {!result ? (
          <p className="versions fa-note">불러오는 중…</p>
        ) : !result.ok ? (
          <p className="versions fa-note">{result.error ?? '제작자의 목록을 받지 못했어요.'}</p>
        ) : all.length === 0 ? (
          <p className="versions fa-note">이 제작자의 프로젝트가 없어요.</p>
        ) : (
          <ul className="fa-grid">
            {shown.map((h) => (
              <li key={`${h.kind}:${h.id}`}>
                <button type="button" className="fa-card" title={h.description} onClick={() => onOpen(h)}>
                  <span className="fa-art">
                    <InstIcon icon={h.icon} name={h.title} />
                    {h.kind && <span className="fa-kind">{KIND_NAME[h.kind]}</span>}
                  </span>
                  <strong>{h.title}</strong>
                  <span>
                    <Ico g={G.down} />
                    {count(h.downloads ?? 0)}
                  </span>
                </button>
              </li>
            ))}
            {shown.length === 0 && <li className="versions fa-note">{josa(picked.map((k) => KIND_NAME[k]).join('·'), '이/가')} 없어요.</li>}
          </ul>
        )}
      </div>
    </section>
  );
}
