// 모드팩 상세: 사진 머리(이름·정보·설치) + 칸(소개 · 들어 있는 것 · 바뀐 점 · 스크린샷 · 버전).
// content를 주면 인스턴스에 넣을 모드·리소스 팩·셰이더 팩의 상세가 된다 (들어 있는 것이 없고, 그 인스턴스에 맞는 버전만 보인다).
// 칸마다 처음 열 때 받아 온다. 들어 있는 것은 모드팩을 통째로 받지 않고 목록만 읽는다 (Rust packs/detail.rs).
import { useEffect, useMemo, useRef, useState } from 'react';
import NetImg from '../../components/NetImg';
import BackButton from '../../components/BackButton';
import { Dropdown } from '../../components/Dropdown';
import { ChangelogIco, G, Ico, ServerIco } from '../../components/Ico';
import { packStarted } from '../../lib/play/playFlow';
import { openServers } from '../../lib/play/serverFlow';
import { reloadServers, useServersShown } from '../../lib/play/serverStore';
import { invoke } from '../../lib/tauri';
import { josa } from '../../lib/josa';
import TranslatableText from '../../components/TranslatableText';
import SocialRow from './SocialRow';
import { showToast } from '../../lib/toast';
import { confirmPackInstall, confirmPackServer } from './confirmInstall';
import { fitVersions } from '../instances/packButton';
import { InstIcon } from '../instances/parts';
import { LOADERS, count, isPluginLoader, loaderLabel, type McVersion, type PackVersion } from '../instances/types';
import { TYPE_LABEL, categoryLabel, rawTags, hitVersionLine } from './labels';
import { Pager } from './list';
import { PROVIDER_NAME, makerOf, type Found } from './useFindSearch';
import TabIndicator from '../../components/TabIndicator';
import { settleDetail } from '../../lib/animOnce';
import { useLast } from '../../lib/useLast';
import { DetailTab, ContentTarget, Detail, TABS, SHOW, PAGE, VersionPage, VerSort, TYPE_RANK, mcDesc, day, versionName } from './detailTypes';
import { Contents } from './PackContents';
import { Changes, LogDialog } from './PackChanges';
import PackMenu from './PackMenu';
export type { DetailTab } from './detailTypes';

// 찾기 화면에서 모드·리소스 팩·셰이더 팩을 볼 때 (인스턴스를 아직 안 정함): 찾기 화면의 필터에 맞는 버전을 보이고, [받기]는 넣을 곳 고르기 창(pick)을 연다
export interface FindTarget {
  kind: string;
  mc: string;
  loader: string;
  pick: (version?: PackVersion) => void;
}

// 찾기 화면에서 열었을 때만: 분류 이름을 누르면 그 분류로 찾기(can이 맞다고 한 것만 눌린다), 제작자 이름을 누르면 제작자 페이지(없으면 그냥 글자)
export interface Jump {
  tag: { can: (tag: string) => boolean; pick: (tag: string) => void };
  author?: () => void;
}

export default function PackDetail({ active, hit, start, content, find, jump, want }: { active: boolean; hit: Found; start: DetailTab; content?: ContentTarget; find?: FindTarget; jump?: Jump; want?: { mc: string; loader: string } }) {
  const word = content || find ? '받기' : '설치';
  const [relax, setRelax] = useState(false); // 필터에 맞는 것만 보이다가 모든 버전을 본다 (찾기 화면)
  const [tab, setTab] = useState<DetailTab>(start);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [error, setError] = useState('');
  const [versions, setVersions] = useState<PackVersion[] | null>(null);
  const [version, setVersion] = useState(''); // 들어 있는 것·바뀐 점에서 보는 버전
  const [all, setAll] = useState(false);
  // want: 모드팩을 찾기 필터에 맞춰 연다. [설치]는 맞는 버전을 고르고 버전 칸도 처음에 걸러 둔다 (칸에서 '전체'로 풀 수 있다)
  const [vMc, setVMc] = useState(want?.mc ?? ''); // 버전 칸에서 고른 마인크래프트 버전·로더·종류 ('' = 전체)
  const [vLoader, setVLoader] = useState(want?.loader ?? '');
  const [vType, setVType] = useState('');
  const [vSort, setVSort] = useState<{ key: VerSort; desc: boolean }>({ key: 'date', desc: true });
  const [vPage, setVPage] = useState(0); // 버전 칸의 쪽 (0부터)
  const [pageList, setPageList] = useState<PackVersion[] | null>(null); // 버전 칸에 보이는 한 쪽
  const [vTotal, setVTotal] = useState<number | null>(null); // 거른 뒤 전체 수
  const [mcAll, setMcAll] = useState<string[]>([]); // 마인크래프트 정식 버전 전체 (고르기 칸)
  const verTop = useRef<HTMLDivElement>(null);
  const [starting, setStarting] = useState('');
  const [big, setBig] = useState<number | null>(null);
  const shot = useLast(big); // 닫히며 흐려지는 동안에도 마지막 사진을 보인다
  const viewer = useRef<HTMLDialogElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const head = useRef<HTMLElement>(null);
  const [headGone, setHeadGone] = useState(false); // 머리가 위로 사라지면 칸 줄에 뒤로 버튼을 보인다
  useEffect(() => {
    if (!head.current) return;
    const io = new IntersectionObserver(([e]) => setHeadGone(!e.isIntersecting && e.boundingClientRect.height > 0), { root: scroller.current });
    io.observe(head.current);
    return () => io.disconnect();
  }, []);

  // 열면 뒤로 버튼에서 시작한다 (목록이 사라져 초점을 잃지 않게)
  useEffect(() => {
    if (active) head.current?.querySelector<HTMLElement>('.pd-back')?.focus({ preventScroll: true });
  }, []);

  const [target] = useState(content && { id: content.id, kind: content.kind });
  useEffect(() => {
    let stale = false;
    invoke<Detail>('packs_detail', { provider: hit.provider, projectId: hit.id })
      .then((r) => !stale && (r.ok ? setDetail(r) : setError(r.error ?? '소개를 불러오지 못했어요.')))
      .catch((e) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [hit.provider, hit.id]);
  const findMc = find && !relax ? find.mc : '';
  const findLoader = find && !relax ? find.loader : '';
  useEffect(() => {
    let stale = false;
    (target
      ? invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('inst_find_versions', { provider: hit.provider, projectId: hit.id, ...target })
      : find
        ? invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('find_versions', { provider: hit.provider, kind: find.kind, projectId: hit.id, mc: findMc, loader: findLoader })
        : invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider: hit.provider, projectId: hit.id })
    )
      .then((r) => {
        if (stale) return;
        setVersions(r.versions ?? []);
        if (!r.ok) return showToast(r.error ?? '버전 목록을 받지 못했어요.', true);
        const all = r.versions ?? [];
        const fits = want ? fitVersions(all, want.mc, want.loader) : all;
        const from = fits.length ? fits : all; // 맞는 것이 없어도 '들어 있는 것'·'바뀐 점'은 볼 수 있게
        setVersion((from.find((v) => v.type === 'release') ?? from[0])?.id ?? '');
      })
      .catch((e) => !stale && (setVersions([]), showToast(String(e), true)));
    return () => {
      stale = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hit.provider, hit.id, target, findMc, findLoader]);
  const [logOf, setLogOf] = useState<PackVersion | null>(null); // 바뀐 점 창으로 보는 버전
  const pageName = content ? (content.page ?? 'instances') : 'find';
  useEffect(() => {
    scroller.current?.scrollTo({ top: 0 });
  }, [tab]);

  // 버전 칸: 한 쪽(50개)씩 받는다. 마인크래프트 버전·로더는 사이트에서 거른다 (모든 쪽에 걸쳐 맞게). 종류·정렬은 그 쪽 안에서
  const onVersions = tab === 'versions';
  const loadedKey = useRef(''); // 이미 받아 둔 쪽이면 칸을 오갈 때 다시 받지 않는다
  useEffect(() => {
    if (!onVersions) return;
    const mc = vMc || findMc;
    const loader = vLoader || findLoader;
    const key = JSON.stringify([hit.provider, hit.id, target, mc, loader, vPage]);
    if (key === loadedKey.current) return;
    loadedKey.current = key;
    let stale = false;
    let done = false;
    setPageList(null);
    (target
      ? invoke<VersionPage>('inst_find_versions', { provider: hit.provider, projectId: hit.id, ...target, page: vPage })
      : find
        ? invoke<VersionPage>('find_versions', { provider: hit.provider, kind: find.kind, projectId: hit.id, mc, loader, page: vPage })
        : invoke<VersionPage>('packs_versions', { provider: hit.provider, projectId: hit.id, mc, loader, page: vPage })
    )
      .catch((e): VersionPage => ({ ok: false, error: String(e) }))
      .then((r) => {
        if (stale) return;
        done = true;
        setPageList(r.versions ?? []);
        setVTotal(r.ok ? (r.total ?? r.versions?.length ?? 0) : null);
        if (!r.ok) showToast(r.error ?? '버전 목록을 받지 못했어요.', true);
      });
    return () => {
      stale = true;
      if (!done) loadedKey.current = '';
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [onVersions, hit.provider, hit.id, target, findMc, findLoader, vMc, vLoader, vPage]);
  useEffect(() => {
    if (!onVersions || content || mcAll.length) return;
    invoke<{ ok: boolean; versions?: McVersion[] }>('versions_minecraft')
      .then((r) => r.ok && r.versions && setMcAll(r.versions.filter((v) => v.type === 'release').map((v) => v.id)))
      .catch(() => {});
  }, [onVersions, content, mcAll.length]);
  const goPage = (n: number) => {
    setVPage(n);
    verTop.current?.scrollIntoView({ block: 'start' });
  };

  const list = versions ?? [];
  const fits = want ? fitVersions(list, want.mc, want.loader) : list;
  const latest = fits.find((v) => v.type === 'release') ?? fits[0];
  const noFit = list.length > 0 && !latest; // 버전은 있는데 필터에 맞는 것이 없다
  const shown = pageList ?? [];
  // 고르기 칸: 마인크래프트 버전은 정식 버전 전체(받지 못했으면 받은 목록에 있는 것), 로더는 모드·모드팩만, 종류는 이 쪽에 있는 것만.
  // 인스턴스에 넣을 때는 그 인스턴스에 맞는 것만 오니 마인크래프트 버전·로더 칸이 없다
  // 마인크래프트 버전·로더는 이 모드가 지원하는 것만 (상세에 없으면 정식 버전 전체·받은 목록에 있는 것)
  const mcChoices = useMemo(() => (content ? [] : [...new Set([...(detail?.mc?.length ? detail.mc : mcAll.length ? mcAll : list.flatMap((v) => v.mc.filter(Boolean))), ...(vMc ? [vMc] : [])])].sort(mcDesc)), [content, detail, mcAll, list, vMc]);
  const loaderChoices = content || (find && (find.kind !== 'mods' || isPluginLoader(find.loader))) ? [] : LOADERS.filter((l) => l.id !== 'vanilla' && (!detail?.loaders?.length || detail.loaders.includes(l.id) || l.id === vLoader)).map((l) => l.id as string);
  const typeChoices = useMemo(() => [...new Set([...shown.map((v) => v.type), ...(vType ? [vType] : [])])].sort((a, b) => (TYPE_RANK[a] ?? 9) - (TYPE_RANK[b] ?? 9)), [shown, vType]);
  // 정식·베타·알파를 모두 보인다 (종류 칸의 점 색으로 구별). 고른 것만 남기고 고른 순서로 (같으면 받은 순서 그대로)
  const rows = useMemo(() => {
    const by = (a: PackVersion, b: PackVersion) =>
      vSort.key === 'name'
        ? versionName(a).localeCompare(versionName(b), undefined, { numeric: true })
        : vSort.key === 'downloads'
          ? (a.downloads ?? 0) - (b.downloads ?? 0)
          : vSort.key === 'type'
            ? (TYPE_RANK[a.type] ?? 9) - (TYPE_RANK[b.type] ?? 9)
            : (Date.parse(a.date) || 0) - (Date.parse(b.date) || 0);
    return shown.filter((v) => !vType || v.type === vType).sort((a, b) => (vSort.desc ? by(b, a) : by(a, b)));
  }, [shown, vType, vSort]);
  const pages = vTotal ? Math.ceil(vTotal / PAGE) : 1;
  // 들어 있는 것·바뀐 점: 처음 받은 목록 + 버전 칸에서 넘겨 본 쪽 (뒤쪽 버전의 [바뀐 점]도 열리게)
  const known = useMemo(() => [...list, ...shown.filter((v) => !list.some((x) => x.id === v.id))], [list, shown]);
  const pickMc = (v: string) => (setVMc(v), setVPage(0));
  const pickLoader = (v: string) => (setVLoader(v), setVPage(0));
  const picked = Boolean(vMc || vLoader || vType);
  const verHead = (id: VerSort, label: string, className?: string) => (
    <th className={className} aria-sort={vSort.key === id ? (vSort.desc ? 'descending' : 'ascending') : undefined}>
      <button type="button" onClick={() => setVSort((x) => (x.key === id ? { key: id, desc: !x.desc } : { key: id, desc: id === 'date' || id === 'downloads' }))}>
        {label}
        <Ico g={vSort.key !== id ? '' : vSort.desc ? G.chevDown : G.chevUp} />
      </button>
    </th>
  );
  const gallery = detail?.gallery ?? [];
  const banner = detail?.banner ?? gallery[0]?.url ?? null;
  const tags = useMemo(() => (detail?.tags?.length ? detail.tags : rawTags(hit.tags)), [detail, hit]);
  const tagsEl = tags.length > 0 && (
    <p className="fr-tags">
      {tags.map((t) =>
        jump?.tag.can(t) ? (
          <button key={t} type="button" title={`'${categoryLabel(t)}' 분류로 찾기`} onClick={() => jump.tag.pick(t)}>
            {categoryLabel(t)}
          </button>
        ) : (
          <span key={t}>{categoryLabel(t)}</span>
        ),
      )}
    </p>
  );

  const install = async (v: PackVersion | undefined) => {
    if (!v) return;
    if (find) return find.pick(v); // 넣을 곳 고르기 창에서 이어서
    if (content) {
      setStarting(v.id);
      await content.install(v.id);
      return setStarting('');
    }
    confirmPackInstall(hit, v, () => void startPack(v)); // 목록의 [설치]와 같은 확인 창
  };

  const startPack = async (v: PackVersion) => {
    setStarting(v.id);
    try {
      const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider: hit.provider, projectId: hit.id, versionId: v.id, title: hit.title, icon: hit.icon });
      if (!r.ok) return showToast(r.error ?? '시작하지 못했어요.', true);
      packStarted(hit.title, hit.icon);
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setStarting('');
    }
  };

  const canServe = useServersShown(); // 만든 서버가 있는 사람에게만 [서버 파일 받기]를 보인다
  // 이 모드팩으로 내 PC에 서버 만들기 (가장 새 정식 버전, 먼저 확인 창). 서버 화면에서 진행을 본다.
  const makeServer = async (v: PackVersion) => {
    setStarting(v.id);
    try {
      const r = await invoke<{ ok: boolean; error?: string; created?: string }>('server_from_pack', { provider: hit.provider, projectId: hit.id, versionId: v.id, title: hit.title });
      if (!r.ok) return showToast(r.error ?? '서버를 만들지 못했어요.', true);
      reloadServers();
      showToast('서버를 만들었어요. 모드를 받고 서버 파일을 설치하는 중이에요.');
      openServers(r.created, 'console');
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setStarting('');
    }
  };

  // 크게 보기
  useEffect(() => {
    const d = viewer.current;
    if (!d) return;
    if (big !== null && !d.open) d.showModal();
    if (big === null && d.open) d.close();
  }, [big]);
  // 지원하는 마인크래프트 버전. 인스턴스에 넣을 때는 그 인스턴스의 버전이 맨 앞에
  const mcOf = (v: PackVersion) => {
    const mc = v.mc.filter(Boolean);
    return content && mc.includes(content.mc) ? [content.mc, ...mc.filter((m) => m !== content.mc)] : mc;
  };
  const step = (n: number) => setBig((b) => (b === null ? b : (b + n + gallery.length) % gallery.length));

  const maker = makerOf(hit);
  const meta = [
    maker &&
      (jump?.author ? (
        <>
          만든 사람{' '}
          <button type="button" className="pd-author" title={`${maker}의 다른 작품 보기`} onClick={jump.author}>
            {maker}
          </button>
        </>
      ) : (
        `만든 사람 ${maker}`
      )),
    PROVIDER_NAME[hit.provider],
    hit.downloads ? `받은 수 ${count(hit.downloads)}` : '',
    content || find ? '' : hitVersionLine(hit),
    detail?.updated && `업데이트 ${day(detail.updated)}`,
  ].filter(Boolean);

  return (
    <section className="page pd" data-page={pageName} hidden={!active} ref={scroller} onAnimationEnd={settleDetail}>
      <header className="pd-head" ref={head}>
        <NetImg className="pd-banner" src={banner} alt="" draggable={false} fallback={<NetImg className="pd-banner blur" src={hit.icon} alt="" draggable={false} />} />
        <BackButton className="back-sq pd-back" />
        {detail?.page && (
          <PackMenu page={detail.page} links={detail.links ?? []} word={word} canInstall={Boolean(latest) && starting === '' && !content?.state && !(content?.have && !content.state)} onInstall={() => (find ? find.pick() : install(latest))} />
        )}
        <div className="pd-title">
          <InstIcon icon={hit.icon} name={hit.title} />
          <div className="pd-who">
            <h1 title={hit.title}>{hit.title}</h1>
            <p>
              {meta.map((m, n) => (
                <span key={n}>{m}</span>
              ))}
            </p>
            {tagsEl}
            {noFit && want && (
              <p role="status">
                {[want.mc, want.loader && loaderLabel(want.loader)].filter(Boolean).join(' · ')}에 맞는 버전을 찾지 못했어요. 버전 칸에서 골라 주세요.
              </p>
            )}
          </div>
          {content?.have && !content.state ? (
            <span className="pd-have">
              <Ico g={G.check} />
              이미 있어요
            </span>
          ) : (
            <span className="pd-get">
              <button type="button" className="pd-install" disabled={!latest || starting !== '' || Boolean(content?.state)} title={!latest ? undefined : find ? `${josa(versionName(latest), '을/를')} 받을 인스턴스를 골라요` : content ? `'${content.name}'에 ${josa(versionName(latest), '을/를')} 받아요${content.kind === 'mods' ? '. 꼭 필요한 모드도 같이 받아요' : ''}` : `${josa(versionName(latest), '을/를')} 새 인스턴스로 설치해요. 게임 파일과 모드를 같이 받아요.`} onClick={() => (find ? find.pick() : install(latest))}>
                <Ico g={G.down} />
                {content?.state || (starting ? '시작하는 중…' : word)}
              </button>
              {canServe && !content && !find ? (
                <button type="button" className="pd-more pd-server" title={latest ? `서버 파일 받기: ${josa(versionName(latest), '을/를')} 내 PC의 서버로 만들어요. 서버 파일을 받고 손님 전용 모드는 빼요.` : undefined} aria-label="서버 파일 받기" disabled={!latest || starting !== ''} onClick={() => latest && confirmPackServer(hit, latest, () => void makeServer(latest))}>
                  <ServerIco />
                </button>
              ) : (
                <button type="button" className="pd-more" title="버전 고르기" aria-label="버전 고르기" onClick={() => setTab('versions')}>
                  <Ico g={G.note} />
                </button>
              )}
            </span>
          )}
        </div>
      </header>
      <nav className="pd-tabs" aria-label={`${hit.title} 메뉴`}>
        <TabIndicator />
        {headGone && <BackButton className="back-sq pd-tab-back" />}
        {TABS.filter((t) => !(content || find) || t.id !== 'contents').map((t) => (
          <button key={t.id} type="button" className={tab === t.id ? 'on' : ''} aria-current={tab === t.id ? 'page' : undefined} onClick={() => {
              setTab(t.id);
            }}>
            {t.label}
            {t.id === 'shots' && gallery.length > 0 && ` ${gallery.length}`}
            {t.id === 'versions' && (vTotal ?? list.length) > 0 && ` ${vTotal ?? list.length}`}
          </button>
        ))}
      </nav>
      <div className="pd-body m-swap" key={tab}>
        {content?.problem}
        {tab === 'intro' && (
          <div className="pd-intro">
            <p className="pd-sum">{hit.description}</p>
            {detail && <SocialRow body={detail.body} format={detail.format} links={detail.links} />}
            {detail ? detail.body.trim() ? <div className="m-load"><TranslatableText text={detail.body} format={detail.format} /></div> : null : <p className="versions">{error || '소개를 불러오는 중…'}</p>}
          </div>
        )}
        {tab === 'contents' && <Contents hit={hit} versions={known} version={version} setVersion={setVersion} />}
        {tab === 'changes' && <Changes hit={hit} versions={known} version={version} setVersion={setVersion} />}
        {tab === 'shots' &&
          (gallery.length ? (
            <ul className="pd-shots">
              {gallery.map((g, n) => (
                <li key={g.url}>
                  <button type="button" aria-label={`${g.title || '스크린샷'} 크게 보기`} onClick={() => setBig(n)}>
                    <NetImg src={g.thumb} alt="" loading="lazy" draggable={false} fallback={<span className="pd-noshot">사진을 받지 못했어요</span>} />
                  </button>
                  {g.title && <span>{g.title}</span>}
                </li>
              ))}
            </ul>
          ) : (
            <p className="versions pd-wait">{detail ? '올려 둔 스크린샷이 없어요.' : error || '불러오는 중…'}</p>
          ))}
        {tab === 'versions' && (
          <>
            {content && (
              <p className="versions pd-fit">
                '{content.name}'에 맞는 버전만 보여요 · {content.fit}
              </p>
            )}
            {find && (find.mc || (find.kind === 'mods' && find.loader)) && (
              <p className="versions pd-fit">
                {relax ? '모든 버전을 보여요. ' : `${[find.mc, find.kind === 'mods' && find.loader ? loaderLabel(find.loader) : ''].filter(Boolean).join(' · ')}에 맞는 버전만 보여요. `}
                <button type="button" className="link-button" onClick={() => (setRelax(!relax), setVPage(0))}>
                  {relax ? '필터에 맞는 것만' : '모두 보기'}
                </button>
              </p>
            )}
            {(shown.length > 0 || picked || pages > 1) && (
              <div className="pd-filters" role="group" aria-label="버전 거르기" ref={verTop}>
                {mcChoices.length > 1 && <Dropdown fit tall value={vMc} onChange={pickMc} ariaLabel="마인크래프트 버전" options={[{ value: '', label: findMc ? `필터대로 (${findMc})` : '모든 마인크래프트 버전' }, ...mcChoices.map((m) => ({ value: m, label: m }))]} />}
                {loaderChoices.length > 1 && <Dropdown fit value={vLoader} onChange={pickLoader} ariaLabel="모드 로더" options={[{ value: '', label: findLoader ? `필터대로 (${loaderLabel(findLoader)})` : '모든 모드 로더' }, ...loaderChoices.map((l) => ({ value: l, label: loaderLabel(l) }))]} />}
                {typeChoices.length > 1 && <Dropdown fit value={vType} onChange={setVType} ariaLabel="종류" options={[{ value: '', label: '모든 종류' }, ...typeChoices.map((t) => ({ value: t, label: TYPE_LABEL[t] ?? t }))]} />}
                {picked && (
                  <button type="button" className="link-button" onClick={() => (setVMc(''), setVLoader(''), setVType(''), setVPage(0))}>
                    고른 것 지우기
                  </button>
                )}
                <Pager page={vPage} pages={pages} onPage={goPage} />
              </div>
            )}
            {pageList === null ? (
              <p className="versions pd-wait">불러오는 중…</p>
            ) : (
              <table className="pd-table">
                <thead>
                  <tr>
                    {verHead('name', '이름')}
                    {verHead('type', '종류', 'pd-mid')}
                    {verHead('date', '올린 날', 'pd-mid')}
                    {shown.some((v) => v.downloads) && verHead('downloads', '받은 수', 'pd-mid')}
                    <th aria-label="설치"></th>
                  </tr>
                </thead>
                <tbody>
                  {(all ? rows : rows.slice(0, SHOW)).map((v) => (
                    <tr key={v.id}>
                      <td>
                        <strong>{versionName(v)}</strong>
                        <span className="fr-tags">
                          {(v.loaders ?? []).filter(Boolean).map((l) => (
                            <span key={l}>{loaderLabel(l)}</span>
                          ))}
                          {mcOf(v).slice(0, 3).map((m) => (
                            <span key={m}>{m}</span>
                          ))}
                          {mcOf(v).length > 3 && <span title={mcOf(v).slice(3).join(', ')}>+{mcOf(v).length - 3}</span>}
                        </span>
                      </td>
                      <td className="pd-mid">
                        <span className={`pd-type ${v.type}`}>{TYPE_LABEL[v.type] ?? v.type}</span>
                      </td>
                      <td className="pd-mid">{day(v.date)}</td>
                      {shown.some((x) => x.downloads) && <td className="pd-mid">{v.downloads ? count(v.downloads) : ''}</td>}
                      <td className="pd-act">
                        <button
                          type="button"
                          className="pd-log"
                          title="바뀐 점"
                          aria-label={`${versionName(v)} 바뀐 점`}
                          onClick={() => setLogOf(v)}
                        >
                          <ChangelogIco />
                        </button>
                        <button type="button" className="outline-button" disabled={starting !== '' || Boolean(content?.state)} onClick={() => install(v)}>
                          <Ico g={G.down} />
                          {starting === v.id ? (content ? content.state || '받는 중…' : '시작하는 중…') : word}
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {pageList !== null && !rows.length && <p className="versions pd-wait">{picked ? '고른 조건에 맞는 버전이 없어요.' : content ? '이 인스턴스에 맞는 버전이 없어요.' : find && !relax && (find.mc || find.loader) ? '필터에 맞는 버전이 없어요. 모두 보기를 눌러 보세요.' : '받을 수 있는 버전이 없어요.'}</p>}
            {!all && rows.length > SHOW && (
              <button type="button" className="outline-button pd-all" onClick={() => setAll(true)}>
                모두 보기 ({rows.length}개)
              </button>
            )}
          </>
        )}
      </div>
      {logOf && <LogDialog key={logOf.id} hit={hit} version={logOf} onClose={() => setLogOf((cur) => (cur === logOf ? null : cur))} />}
      <dialog
        ref={viewer}
        className="pd-viewer"
        aria-label="스크린샷 크게 보기"
        onClose={() => setBig(null)}
        onClick={(e) => e.target === viewer.current && setBig(null)}
        onKeyDown={(e) => {
          if (e.key === 'ArrowRight') step(1);
          if (e.key === 'ArrowLeft') step(-1);
        }}
      >
        {shot !== null && gallery[shot] && (
          <>
            <NetImg key={shot} className="m-swap" src={gallery[shot].url} alt={gallery[shot].title ?? ''} draggable={false} fallback={<span className="pd-noshot">사진을 받지 못했어요</span>} />
            <div className="pd-vbar">
              <button type="button" aria-label="이전 사진" onClick={() => step(-1)}>
                <Ico g={G.left} />
              </button>
              <span>
                {gallery[shot].title || ''} {shot + 1} / {gallery.length}
              </span>
              <button type="button" aria-label="다음 사진" onClick={() => step(1)}>
                <Ico g={G.right} />
              </button>
              <button type="button" aria-label="닫기" onClick={() => setBig(null)}>
                <Ico g={''} />
              </button>
            </div>
          </>
        )}
      </dialog>
    </section>
  );
}
