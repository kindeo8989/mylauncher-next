// 버전 고르기 창: Modrinth와 CurseForge에 같이 있는 것(Found.alt)의 [설치]·[받기]를 누르면 뜬다.
// 위에서 받을 곳을 한 번 고르고(마지막 고른 곳을 기억), 아래 표에서 버전의 [설치]를 누른다. 누를 곳은 그 버튼 하나뿐.
// 두 곳의 버전 목록은 한 목록으로 합친다(find/merge.ts). "있는 곳" 칸의 아이콘은 그 버전이 어디에 있는지 보이는 표시일 뿐이다.
// 고른 곳에 없는 버전은 [설치] 대신 "CurseForge에만 있어요". 처음에는 모든 종류를 보이고, 가장 새 정식 버전에 "추천".
// 무엇을 할지는 onPick이 정한다 (모드팩 설치·넣을 곳 고르기·인스턴스에 받기).
// 두 곳에서 같은 쪽(50개씩)을 받아 합친다. 마인크래프트 버전·로더는 사이트에서 거르고(load에 넘긴다), 종류는 보고 있는 쪽 안에서.
// 쪽 경계에 걸친 같은 버전은 두 줄로 보일 수 있다 (한쪽 사이트에만 그 버전이 더 올라와 있으면 쪽이 어긋난다).
import { useEffect, useMemo, useRef, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { G, Ico } from '../../components/Ico';
import { ProviderIcon } from '../../components/ProviderIcon';
import { newsDate } from '../../lib/news/newsFeed';
import { afterFade, closeDialog } from '../../lib/ui';
import { invoke } from '../../lib/tauri';
import { LOADERS, loaderLabel, type McVersion } from '../instances/types';
import { TYPE_LABEL } from './labels';
import { Pager, keep, saved } from './list';
import { mergeVersions, type Site, type SiteVersion, type VersionRow } from './merge';
import { PROVIDER_NAME, type Found } from './useFindSearch';

export type PickSite = { provider: Site; id: string };
// 받을 쪽과 고른 마인크래프트 버전·로더 ('' = 고르지 않음). all: [모두 보기]를 눌러 찾기 화면의 필터를 풀었다
export type PickQuery = { page: number; mc: string; loader: string; all: boolean };
type Loaded<V> = { ok: boolean; error?: string; versions?: V[]; total?: number };
const PAGE = 50; // 한 쪽 (Rust packs::VERSION_PAGE와 같다)

const SITES: Site[] = ['modrinth', 'curseforge'];
const TYPE_RANK: Record<string, number> = { release: 0, beta: 1, alpha: 2 };
const mcLine = (mc: string[]) => (mc.length > 3 ? `${mc.slice(0, 3).join(', ')} 외 ${mc.length - 3}개` : mc.join(', '));
const nums = (v: string) => v.split(/\D+/).filter(Boolean).map(Number);
// 마인크래프트 버전: 새것부터
const mcDesc = (a: string, b: string) => {
  const x = nums(a);
  const y = nums(b);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? -1) !== (y[i] ?? -1)) return (y[i] ?? -1) - (x[i] ?? -1);
  return b.localeCompare(a);
};

interface Props<V extends SiteVersion> {
  hit: Found;
  verb: string; // 설치 / 받기
  note?: string; // 찾기 화면의 필터로 거른 조건 ("1.20.1 · Fabric에 맞는 버전만 보여요."). 있으면 [모두 보기]
  // 마인크래프트 버전·로더 칸. 없으면(인스턴스에 받을 때: 그 인스턴스에 맞는 것만 온다) 칸이 없다. mc·loader는 찾기 화면 필터 값 ("필터대로"에 보인다)
  filters?: { mc: string; loader: string; loaders: boolean };
  load: (site: PickSite, q: PickQuery) => Promise<Loaded<V>>;
  onPick: (site: PickSite, v: V) => void;
  onClose: () => void;
}

export default function VersionPickDialog<V extends SiteVersion>({ hit, verb, note, filters, load, onPick, onClose }: Props<V>) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [all, setAll] = useState(false);
  const [lists, setLists] = useState<Partial<Record<Site, Loaded<V>>>>({});
  const sites = useMemo<PickSite[]>(() => [{ provider: hit.provider as Site, id: hit.id }, ...(hit.alt ? [{ provider: hit.alt.provider, id: hit.alt.id }] : [])], [hit]);
  const [site, setSite] = useState<Site>(() => {
    const last = saved('pickSite', 'modrinth');
    return sites.some((s) => s.provider === last) ? (last as Site) : sites[0].provider;
  });
  const [vMc, setVMc] = useState('');
  const [vLoader, setVLoader] = useState('');
  const [vType, setVType] = useState(''); // 고른 종류 ('' = 모든 종류, 처음 값)
  const [page, setPage] = useState(0);
  const [mcAll, setMcAll] = useState<string[]>([]);
  const [made, setMade] = useState<{ mc: string[]; loaders: string[] } | null>(null); // 두 곳 상세에 적힌 지원 마인크래프트 버전·로더를 합친 것
  const scroll = useRef<HTMLDivElement>(null);

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  useEffect(() => {
    let stale = false;
    setLists({});
    for (const s of sites)
      load(s, { page, mc: vMc, loader: vLoader, all })
        .catch((e): Loaded<V> => ({ ok: false, error: String(e) }))
        .then((r) => !stale && setLists((m) => ({ ...m, [s.provider]: r })));
    return () => {
      stale = true;
    };
    // load는 부르는 쪽이 매번 새로 만든다. 창을 연 동안에는 조건이 바뀌지 않는다
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sites, all, page, vMc, vLoader]);
  const withFilters = Boolean(filters);
  useEffect(() => {
    if (!withFilters) return;
    invoke<{ ok: boolean; versions?: McVersion[] }>('versions_minecraft')
      .then((r) => r.ok && r.versions && setMcAll(r.versions.filter((v) => v.type === 'release').map((v) => v.id)))
      .catch(() => {});
  }, [withFilters]);
  // 고르기 칸에 이 모드가 지원하는 버전·로더만 보이려고 두 곳의 상세를 받는다
  useEffect(() => {
    if (!withFilters) return;
    let stale = false;
    Promise.all(sites.map((s) => invoke<{ ok: boolean; mc?: string[]; loaders?: string[] }>('packs_detail', { provider: s.provider, projectId: s.id }).catch(() => null))).then((rs) => {
      if (stale) return;
      const ok = rs.filter((r) => r?.ok);
      setMade({ mc: [...new Set(ok.flatMap((r) => r!.mc ?? []))], loaders: [...new Set(ok.flatMap((r) => r!.loaders ?? []))] });
    });
    return () => {
      stale = true;
    };
  }, [withFilters, sites]);
  const goPage = (n: number) => {
    setPage(n);
    scroll.current?.scrollTo({ top: 0 });
  };
  const pickMc = (v: string) => (setVMc(v), setPage(0));
  const pickLoader = (v: string) => (setVLoader(v), setPage(0));

  const loading = sites.some((s) => !lists[s.provider]);
  const failed = sites.filter((s) => lists[s.provider] && !lists[s.provider]!.ok);
  const merged = useMemo(() => mergeVersions<V>(Object.fromEntries(sites.map((s) => [s.provider, lists[s.provider]?.ok ? (lists[s.provider]!.versions ?? []) : []]))), [sites, lists]);
  const countOf = (p: Site) => lists[p]?.total ?? lists[p]?.versions?.length ?? 0;
  const pages = Math.max(1, ...sites.map((s) => Math.ceil(countOf(s.provider) / PAGE)));
  // 줄에 보일 버전: 고른 곳의 것, 없으면 다른 곳의 것
  const shownOf = (r: VersionRow<V>) => (r[site] ?? r.modrinth ?? r.curseforge)!;

  // 마인크래프트 버전: 정식 버전 전체(받지 못했으면 받은 쪽에 있는 것). 로더: 모드·모드팩만
  // 이 모드가 지원하는 것만 (상세를 못 받았으면 정식 버전 전체·받은 쪽에 있는 것)
  const mcChoices = useMemo(() => (filters ? [...new Set([...(made?.mc.length ? made.mc : mcAll.length ? mcAll : merged.flatMap((r) => shownOf(r).mc.filter(Boolean))), ...(vMc ? [vMc] : [])])].sort(mcDesc) : []), [filters, made, mcAll, merged, vMc, site]); // eslint-disable-line react-hooks/exhaustive-deps
  const loaderChoices = filters?.loaders ? LOADERS.filter((l) => l.id !== 'vanilla' && (!made?.loaders.length || made.loaders.includes(l.id) || l.id === vLoader)).map((l) => l.id as string) : [];
  const typeChoices = useMemo(() => [...new Set(merged.map((r) => shownOf(r).type))].sort((a, b) => (TYPE_RANK[a] ?? 9) - (TYPE_RANK[b] ?? 9)), [merged, site]); // eslint-disable-line react-hooks/exhaustive-deps
  const type = vType;

  const rows = merged.filter((r) => {
    const v = shownOf(r);
    return !type || v.type === type;
  });
  const rec = rows.find((r) => r[site]?.type === 'release') ?? rows.find((r) => r[site]);
  const other = (p: Site) => SITES.find((x) => x !== p)!;
  const idOf = (p: Site) => sites.find((s) => s.provider === p)!.id;

  const pickSite = (p: Site) => {
    setSite(p);
    keep('pickSite', p);
  };
  const pick = async (v: V) => {
    await closeDialog(dialog.current!);
    onPick({ provider: site, id: idOf(site) }, v);
  };

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog vp-dialog" aria-labelledby="vp-title" onClose={() => afterFade(dialog.current, onClose)}>
      <div className="notice-dialog-body">
        <h2 id="vp-title">
          '{hit.title}' {verb}
        </h2>
        <p className="versions">Modrinth와 CurseForge에 다 있어요. 받을 곳을 고르고 버전의 [{verb}]를 누르세요.</p>
        <div className="vp-bar">
          <div className="fs-kinds vp-from" role="group" aria-label="받을 곳">
            {SITES.filter((p) => sites.some((s) => s.provider === p)).map((p) => (
              <button key={p} type="button" className={site === p ? 'on' : ''} aria-pressed={site === p} onClick={() => pickSite(p)}>
                <ProviderIcon provider={p} size={16} />
                {PROVIDER_NAME[p]}
                {!loading && <small>{countOf(p)}</small>}
              </button>
            ))}
          </div>
          {mcChoices.length > 1 && <Dropdown fit tall value={vMc} onChange={pickMc} ariaLabel="마인크래프트 버전" options={[{ value: '', label: filters?.mc && !all ? `필터대로 (${filters.mc})` : '모든 마인크래프트 버전' }, ...mcChoices.map((m) => ({ value: m, label: m }))]} />}
          {loaderChoices.length > 1 && <Dropdown fit value={vLoader} onChange={pickLoader} ariaLabel="모드 로더" options={[{ value: '', label: filters?.loader && !all ? `필터대로 (${loaderLabel(filters.loader)})` : '모든 모드 로더' }, ...loaderChoices.map((l) => ({ value: l, label: loaderLabel(l) }))]} />}
          {typeChoices.length > 1 && <Dropdown fit value={type} onChange={setVType} ariaLabel="종류" options={[{ value: '', label: '모든 종류' }, ...typeChoices.map((t) => ({ value: t, label: `${TYPE_LABEL[t] ?? t}만` }))]} />}
          {!loading && <Pager page={page} pages={pages} onPage={goPage} />}
        </div>
        {note && (
          <p className="versions">
            {all ? '모든 버전을 보여요. ' : `${note} `}
            <button type="button" className="link-button" onClick={() => (setAll(!all), setPage(0))}>
              {all ? '필터에 맞는 것만' : '모두 보기'}
            </button>
          </p>
        )}
        {failed.map((s) => (
          <p key={s.provider} className="versions bad">
            {PROVIDER_NAME[s.provider]}: {lists[s.provider]?.error ?? '버전 목록을 받지 못했어요.'}
          </p>
        ))}
        <div className="vp-scroll" ref={scroll}>
          {loading ? (
            <p className="versions">버전 목록을 받는 중…</p>
          ) : !rows.length ? (
            <p className="versions">{merged.length ? '고른 조건에 맞는 버전이 없어요.' : failed.length ? '' : '맞는 버전이 없어요.'}</p>
          ) : (
            <table className="pd-table vp-table">
              <thead>
                <tr>
                  <th>버전</th>
                  <th>종류</th>
                  <th>올린 날</th>
                  <th>있는 곳</th>
                  <th aria-label={verb}></th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => {
                  const v = shownOf(r);
                  const name = (r.modrinth ?? r.curseforge)!; // 이름은 짧은 쪽(Modrinth 번호)으로
                  const here = r[site];
                  const loaders = (v.loaders ?? []).filter((l) => l && l !== 'minecraft').map(loaderLabel);
                  return (
                    <tr key={`${r.modrinth?.id ?? ''}|${r.curseforge?.id ?? ''}`} className={here ? '' : 'vp-off'}>
                      <td>
                        <strong title={name.number || name.name}>
                          {name.number || name.name}
                          {r === rec && <span className="vp-rec">추천</span>}
                        </strong>
                        <small>{[mcLine(v.mc), loaders.join(', ')].filter(Boolean).join(' · ')}</small>
                      </td>
                      <td>
                        <span className={`pd-type ${v.type}`}>{TYPE_LABEL[v.type] ?? v.type}</span>
                      </td>
                      <td>{newsDate(v.date.slice(0, 10))}</td>
                      <td className="vp-where">
                        {SITES.map((p) =>
                          r[p] ? (
                            <span key={p} title={`${PROVIDER_NAME[p]}에 있어요${r[p]!.type !== v.type ? ` (${TYPE_LABEL[r[p]!.type] ?? r[p]!.type})` : ''}`}>
                              <ProviderIcon provider={p} size={16} />
                            </span>
                          ) : (
                            <span key={p} className="vp-none" aria-hidden="true" />
                          ),
                        )}
                      </td>
                      <td className="pd-act">
                        {here ? (
                          <button type="button" className="outline-button" title={`${PROVIDER_NAME[site]}에서 ${verb}해요`} onClick={() => pick(here)}>
                            <Ico g={G.down} />
                            {verb}
                          </button>
                        ) : (
                          <span className="vp-only">{PROVIDER_NAME[other(site)]}에만 있어요</span>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => closeDialog(dialog.current!)}>
            닫기
          </button>
        </div>
      </div>
    </dialog>
  );
}
