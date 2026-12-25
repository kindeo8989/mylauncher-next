// 찾기: 찾기 칸 왼쪽의 종류(모드팩·모드·셰이더 팩·리소스 팩·데이터 팩·월드)를 골라 찾는다. 모드팩은 새 인스턴스로 설치하고, 나머지는 넣을 인스턴스를 고른다(find/TargetDialog).
// 인스턴스를 정해서 받을 때(openFind에 id)는 인스턴스의 받기 화면 instances/tabs/ContentMarket으로 간다.
// 왼쪽은 필터(받을 곳·버전·모드 로더·분류), 오른쪽은 찾기 줄과 목록(줄/카드). 줄에 올리면 [설치](가장 새 정식 버전)와 [버전 고르기], 누르면 상세(find/PackDetail).
// "모두"는 Modrinth와 CurseForge를 같이 찾아 섞는다 (CurseForge 열쇠가 없으면 Modrinth만). 월드는 CurseForge만.
// 화면은 숨겨져도 남아 있어서 돌아오면 찾던 것이 그대로다. 다른 화면에서 열 때는 playFlow.openFind({ kind: 'modpacks' }).
import { useEffect, useRef, useState } from 'react';
import { inTauri, invoke } from '../lib/tauri';
import { backToInstances, openNewInstance, packStarted } from '../lib/play/playFlow';
import { showToast } from '../lib/toast';
import { confirmPackInstall, confirmPackServer } from './find/confirmInstall';
import { samePackLine, samePackNames } from './find/installConfirm';
import { getInstances } from '../lib/instances/instancesStore';
import { openServers } from '../lib/play/serverFlow';
import { reloadServers, useServersShown } from '../lib/play/serverStore';
import { Dropdown } from '../components/Dropdown';
import { LOADERS, PLUGIN_LOADERS, loaderLabel, type McVersion, type ModVersion, type PackVersion } from './instances/types';
import { hitVersionLine, sortFrom, sortOk } from './find/labels';
import { ProviderIcon } from '../components/ProviderIcon';
import { G, Ico } from '../components/Ico';
import { josa } from '../lib/josa';
import { CategoryGroups, FilterHead, FindBar, FindResults, Group, RadioGroup, useFindLayout, usePageBack, useReturnFocus, type RowGet } from './find/list';
import { settleChild } from '../lib/animOnce';
import { useApp } from '../app/AppContext';
import { NO_CATS, keyOf, sourcesFor, useFindSearch, type CatProvider, type Found, type Provider, type SearchResult } from './find/useFindSearch';
import PackDetail, { type DetailTab } from './find/PackDetail';
import AuthorPage, { type AuthorRef } from './find/AuthorPage';
import TargetDialog from './find/TargetDialog';
import VersionPickDialog, { type PickQuery, type PickSite } from './find/VersionPickDialog';
import type { FindKind } from './instances/content';
import { fitVersions } from './instances/packButton';

type Source = 'all' | Provider;
type Cat = { id: string; name: string };

// 찾을 수 있는 종류. 모드팩만 새 인스턴스로 설치하고, 나머지는 넣을 인스턴스를 고른다 (Rust의 find_search는 모드팩을 받지 않는다)
const KINDS = [
  { id: 'modpacks', label: '모드팩' },
  { id: 'mods', label: '모드' },
  { id: 'plugins', label: '플러그인' }, // 플러그인 서버(Paper 등)용. Rust에는 모드(mods)로 묻고 플러그인 로더를 함께 보낸다
  { id: 'shaderpacks', label: '셰이더 팩' },
  { id: 'resourcepacks', label: '리소스 팩' },
  { id: 'datapacks', label: '데이터 팩' },
  { id: 'worlds', label: '월드' },
] as const;
type Kind = (typeof KINDS)[number]['id'];
const kindOf = (id: string): Kind => KINDS.find((k) => k.id === id)?.id ?? 'modpacks';

export default function FindPage({ active }: { active: boolean }) {
  const [kind, setKind] = useState<Kind>('modpacks');
  const [pickedSource, setSource] = useState<Source>('all');
  const [cfReady, setCfReady] = useState(true);
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState('relevance');
  const sortTouched = useRef(false);
  const fromInstance = useRef(false); // 상세를 인스턴스 개요의 [보기]로 열었다
  const [mcList, setMcList] = useState<string[]>([]);
  const [mcFilter, setMcFilter] = useState('');
  const [loaderFilter, setLoaderFilter] = useState('');
  const [catCache, setCatCache] = useState<Record<string, Cat[]>>({}); // 종류+받을 곳마다 따로 기억 (종류를 오갈 때 다시 받지 않게)
  const [cats, setCats] = useState(NO_CATS);
  const [chosen, setChosen] = useState<Found | null>(null);
  const [author, setAuthor] = useState<AuthorRef | null>(null); // 상세의 [만든 사람]을 눌러 연 제작자 페이지 (그 위에 상세를 또 열 수 있다)
  const [startTab, setStartTab] = useState<DetailTab>('intro');
  const [fromList, setFromList] = useState(false); // 상세를 찾기 목록에서 열었다 (제작자 화면·인스턴스 개요에서 연 것은 필터를 넘기지 않는다)
  const [starting, setStarting] = useState(''); // [설치]를 눌러 시작하는 중인 모드팩
  const [target, setTarget] = useState<{ hit: Found; version?: PackVersion } | null>(null); // 넣을 곳 고르기 창 (모드·팩·월드)
  const [picker, setPicker] = useState<Found | null>(null); // 두 사이트에 같이 있는 것의 버전 고르기 창
  const layout = useFindLayout();
  const { grid, side } = layout;

  const canServe = useServersShown(); // 만든 서버가 있는 사람에게만 플러그인·[서버 파일 받기]를 보인다
  const kindWord = KINDS.find((k) => k.id === kind)!.label;
  const packs = kind === 'modpacks';
  const plugins = kind === 'plugins';
  const rustKind: FindKind | 'modpacks' = plugins ? 'mods' : kind; // Rust·받기 창이 아는 종류 이름
  const showLoader = kind === 'modpacks' || kind === 'mods' || plugins; // 셰이더·리소스·데이터 팩·월드는 모드 로더가 없다
  const source: Source = kind === 'worlds' ? 'curseforge' : pickedSource; // 월드는 CurseForge에만 있다 (받을 곳을 고르지 못한다)
  // 모드·모드팩에는 모드 로더만, 플러그인에는 플러그인 로더만 보낸다 (플러그인은 로더를 안 고르면 Paper 계열 전부)
  const modLoader = LOADERS.some((l) => l.id === loaderFilter) ? loaderFilter : '';
  const pluginLoader = PLUGIN_LOADERS.some((l) => l.id === loaderFilter) ? loaderFilter : 'paper';
  const loaderValue = plugins ? pluginLoader : showLoader ? modLoader : '';
  const categories: Record<CatProvider, Cat[]> = { modrinth: catCache[`${kind}:modrinth`] ?? [], curseforge: catCache[`${kind}:curseforge`] ?? [] };
  const noneTitle = `맞는 ${josa(kindWord, '이/가')} 없어요`;
  const effSort = sortTouched.current ? sort : 'relevance';
  const filterable = source !== 'ftb';
  const cfBlocked = source === 'curseforge' && !cfReady;
  // 분류를 고를 수 있는 곳
  const catSources: CatProvider[] = source === 'all' ? (cfReady ? ['curseforge', 'modrinth'] : ['modrinth']) : source === 'ftb' || cfBlocked ? [] : [source];

  const find = useFindSearch({
    active,
    paused: Boolean(chosen || author),
    from: source === 'all' ? sortFrom(effSort, sourcesFor(catSources, cats)) : [source],
    byDownloads: effSort === 'downloads',
    blocked: cfBlocked ? (kind === 'worlds' ? '월드는 CurseForge에서만 받을 수 있는데, 지금은 CurseForge를 쓸 수 없어요.' : 'CurseForge는 아직 쓸 수 없어요. 다른 곳에서 찾아보세요.') : '',
    none: noneTitle,
    key: JSON.stringify([kind, cfReady, source, query, effSort, mcFilter, loaderValue, cats]),
    fetch: (p, offset) =>
      packs
        ? invoke<SearchResult>('packs_search', { provider: p, query, offset, ...(p === 'ftb' ? {} : { sort: effSort, mc: mcFilter, loader: loaderValue, categories: cats[p] }) })
        : invoke<SearchResult>('find_search', { provider: p, kind: rustKind, query, offset, sort: effSort, mc: mcFilter, loader: loaderValue, categories: p === 'ftb' ? [] : cats[p] }),
  });

  // 다른 화면에서 "모드팩 찾기"로 열면 처음 목록으로
  useEffect(() => {
    const onFind = (e: Event) => {
      fromInstance.current = false;
      setChosen(null);
      setAuthor(null);
      // 종류를 정해서 열었으면 그 종류로 (모드·셰이더 팩·리소스 팩은 인스턴스를 못 정했을 때만 이 화면으로 온다)
      const d = (e as CustomEvent<{ kind?: string; query?: string } | undefined>).detail;
      if (d?.query !== undefined) setQuery(d.query);
      const k = d?.kind;
      if (!k) return;
      const next = kindOf(k);
      setKind((old) => {
        if (old === next) return old;
        setCats(NO_CATS);
        sortTouched.current = false;
        setSort('relevance');
        return next;
      });
      if (next !== 'modpacks') setSource((s) => (s === 'ftb' ? 'all' : s));
    };
    window.addEventListener('mylauncher:find', onFind);
    return () => window.removeEventListener('mylauncher:find', onFind);
  }, []);

  // 다른 화면(인스턴스 개요)에서 모드팩 상세를 바로 열어 달라고 보낸다
  useEffect(() => {
    const onPack = (e: Event) => {
      fromInstance.current = true;
      setKind('modpacks'); // 인스턴스 개요의 [보기]는 모드팩 상세다
      setStartTab('intro');
      setFromList(false);
      setAuthor(null);
      setChosen((e as CustomEvent<Found>).detail);
    };
    window.addEventListener('mylauncher:find-pack', onPack);
    return () => window.removeEventListener('mylauncher:find-pack', onPack);
  }, []);

  // F5: 목록을 처음부터 다시 찾는다. 상세·제작자 페이지를 보는 중이면 다시 확인할 것이 없다(false)
  const { registerRefresh } = useApp();
  const inDetail = Boolean(chosen || author);
  const { search } = find;
  useEffect(() => registerRefresh('find', () => (inDetail ? false : search(true))), [registerRefresh, inDetail, search]);

  // 다른 탭으로 나가면 열려 있던 상세·제작자 페이지는 닫는다 (돌아오면 찾기 목록이 보인다. 필터·검색은 그대로)
  useEffect(() => {
    if (active) return;
    fromInstance.current = false;
    setChosen(null);
    setAuthor(null);
  }, [active]);

  // 상세를 보는 중에 뒤로 가면 목록으로
  // 인스턴스 개요의 [보기]로 열었으면 목록이 아니라 그 인스턴스 화면으로 돌아간다
  // 제작자 페이지에서 연 상세는 뒤로 가면 제작자 페이지로, 제작자 페이지에서 뒤로 가면 목록으로
  usePageBack(Boolean(chosen || author), 'find', (fromHistory) => {
    if (!chosen) return setAuthor(null);
    const toInstance = fromInstance.current;
    fromInstance.current = false;
    setChosen(null);
    if (!toInstance) return;
    if (fromHistory) return false; // 앞 화면(인스턴스)으로 기록을 따라 돌아간다
    backToInstances();
  });
  useReturnFocus(Boolean(chosen || author));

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
    if (!active || !inTauri) return;
    let stale = false;
    for (const p of ['modrinth', 'curseforge'] as const) {
      const key = `${kind}:${p}`;
      if (catCache[key]?.length || (p === 'curseforge' && !cfReady)) continue;
      const ask = kind === 'modpacks' ? invoke<{ ok: boolean; categories?: Cat[] }>('packs_categories', { provider: p }) : invoke<{ ok: boolean; categories?: Cat[] }>('inst_find_categories', { provider: p, kind: rustKind, plugin: plugins });
      ask.then((r) => !stale && r.ok && r.categories?.length && setCatCache((c) => ({ ...c, [key]: r.categories! }))).catch(() => {});
    }
    return () => {
      stale = true;
    };
  }, [active, cfReady, kind, catCache]);

  // 종류를 바꾸면 검색어는 두고 분류·정렬은 처음으로. 모드팩이 아니면 FTB가 없으니 받을 곳을 모두로
  const pickKind = (k: Kind) => {
    if (k === kind) return;
    setKind(k);
    setCats(NO_CATS);
    sortTouched.current = false;
    setSort('relevance');
    if (k !== 'modpacks' && source === 'ftb') setSource('all');
  };

  const pickSource = (p: Source) => {
    setSource(p);
    setCats(NO_CATS);
    if (!sortOk(sort, p)) {
      sortTouched.current = false;
      setSort('downloads');
    }
  };
  const reset = () => {
    setMcFilter('');
    setLoaderFilter('');
    setCats(NO_CATS);
  };
  const choose = (h: Found, tab: DetailTab = 'intro', list = true) => {
    setStartTab(tab);
    setFromList(list);
    setChosen(h);
  };

  // 상세의 분류 꼬리표 → 그 분류의 id (받아 둔 분류 목록에 있는 것만. CurseForge는 이름, Modrinth는 id가 이름과 같다)
  const catOf = (h: Found, tag: string): string | null => {
    if (h.provider === 'ftb') return null;
    const list = catCache[`${kind}:${h.provider}`] ?? [];
    return (h.provider === 'curseforge' ? list.find((c) => c.name === tag) : list.find((c) => c.id === tag))?.id ?? null;
  };
  const pickTag = (h: Found, tag: string) => {
    const id = catOf(h, tag);
    if (!id) return;
    fromInstance.current = false;
    setChosen(null);
    setAuthor(null);
    setQuery('');
    setMcFilter('');
    setLoaderFilter('');
    setCats({ ...NO_CATS, [h.provider]: [id] });
    setSource((s) => (s === 'all' || s === h.provider ? s : (h.provider as Source)));
  };
  // 제작자 페이지로 갈 수 있는 모드팩인지 (Modrinth는 이름, CurseForge는 검색 결과의 제작자 id가 있어야 한다. FTB는 없다)
  const authorOf = (h: Found): AuthorRef | null => {
    if (h.provider === 'modrinth' && h.org) return { provider: 'modrinth', who: h.org.id, name: h.org.name, org: true }; // 단체 것은 올린 사람의 목록에 없다
    if (!h.author) return null;
    if (h.provider === 'modrinth') return /^[A-Za-z0-9_-]{1,40}$/.test(h.author) ? { provider: 'modrinth', who: h.author, name: h.author } : null;
    if (h.provider === 'curseforge') return h.authorId && /^\d{1,12}$/.test(h.authorId) ? { provider: 'curseforge', who: h.authorId, name: h.author } : null;
    return null;
  };
  // 제작자 페이지의 카드: 다른 종류(모드 등)면 찾기 화면의 종류도 그것으로 바꿔서 연다 (받기 방식이 종류마다 달라서)
  const openFromAuthor = (h: Found) => {
    if (h.kind && h.kind !== kind) pickKind(kindOf(h.kind));
    choose(h, 'intro', false);
  };
  const openAuthor = (h: Found) => {
    const a = authorOf(h);
    if (!a) return;
    fromInstance.current = false;
    setChosen(null);
    setAuthor(a);
  };

  // 줄의 [설치]: 가장 새 정식 버전을 (확인 창을 거쳐) 설치한다 (버전을 고르려면 줄을 눌러 상세에서)
  const quickInstall = async (h: Found) => {
    if (h.alt) return setPicker(h); // 두 사이트에 같이 있으면 버전과 받을 곳을 고르게 한다
    setStarting(keyOf(h));
    try {
      const v = await invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider: h.provider, projectId: h.id });
      // 필터에서 고른 버전·모드 로더에 맞는 것 중에서 고른다
      const fits = fitVersions(v.versions ?? [], mcFilter, modLoader);
      const pickVersion = fits.find((x) => x.type === 'release') ?? fits[0];
      if (!v.ok || !pickVersion) return showToast(v.error ?? '받을 수 있는 버전이 없어요.', true);
      // 같은 마인크래프트 버전에 모드 로더가 여럿이면 저절로 고르지 않고 물어본다
      const loaders = new Set(fits.filter((x) => x.type === pickVersion.type && x.mc[0] === pickVersion.mc[0]).flatMap((x) => (x.loaders ?? []).filter((l) => LOADERS.some((k) => k.id === l))));
      if (!modLoader && loaders.size > 1) {
        showToast('모드 로더가 여러 개인 모드팩이에요. 받을 버전을 골라 주세요.');
        return choose(h, 'versions');
      }
      confirmPackInstall(h, pickVersion, () => void startInstall(h, pickVersion));
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setStarting('');
    }
  };

  // 확인을 받은 뒤 실제로 설치를 시작한다
  const startInstall = async (h: Found, pickVersion: PackVersion) => {
    setStarting(keyOf(h));
    try {
      const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider: h.provider, projectId: h.id, versionId: pickVersion.id, title: h.title, icon: h.icon });
      if (!r.ok) return showToast(r.error ?? '시작하지 못했어요.', true);
      packStarted(h.title, h.icon);
      showToast(`${[pickVersion.mc[0], ...(pickVersion.loaders ?? []).slice(0, 1).map(loaderLabel)].filter(Boolean).join(' · ')} 버전을 설치해요.`);
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setStarting('');
    }
  };

  // 줄의 [서버 파일 받기]: 필터에 맞는 가장 새 정식 버전을 (확인 창을 거쳐) 내 PC의 서버로 만든다
  const quickServer = async (h: Found) => {
    setStarting(keyOf(h));
    try {
      const v = await invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider: h.provider, projectId: h.id });
      const fits = (v.versions ?? []).filter((x) => (!mcFilter || x.mc.includes(mcFilter)) && (!modLoader || !x.loaders?.length || x.loaders.includes(modLoader)));
      const pickVersion = fits.find((x) => x.type === 'release') ?? fits[0];
      if (!v.ok || !pickVersion) return showToast(v.error ?? '받을 수 있는 버전이 없어요.', true);
      confirmPackServer(h, pickVersion, () => void startServer(h, pickVersion));
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setStarting('');
    }
  };

  // 확인을 받은 뒤 실제로 서버를 만든다
  const startServer = async (h: Found, pickVersion: PackVersion) => {
    setStarting(keyOf(h));
    try {
      const r = await invoke<{ ok: boolean; error?: string; created?: string }>('server_from_pack', { provider: h.provider, projectId: h.id, versionId: pickVersion.id, title: h.title });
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

  const filterCount = (mcFilter ? 1 : 0) + (plugins ? (loaderFilter ? 1 : 0) : loaderValue ? 1 : 0) + cats.modrinth.length + cats.curseforge.length;

  const rowGet = (h: Found): RowGet =>
    packs
      ? { label: starting === keyOf(h) ? '시작하는 중…' : '설치', title: h.alt ? 'Modrinth·CurseForge 중에서 버전을 골라 새 인스턴스로 설치해요' : '가장 새 정식 버전을 새 인스턴스로 설치해요', disabled: starting !== '', busy: starting === keyOf(h) }
      : { label: '받기', title: plugins ? '넣을 플러그인 서버를 골라 받아요' : '넣을 인스턴스를 골라 받아요', disabled: false };

  const getInto = (h: Found, version?: PackVersion) => (h.alt && !version ? setPicker(h) : setTarget({ hit: h, version }));

  // 버전 고르기 창 (두 사이트에 같이 있는 것): 창에서 고른 마인크래프트 버전·로더, 안 골랐으면 찾기 화면의 필터([모두 보기]면 거르지 않고). 한 쪽 50개씩
  const pickNote = [mcFilter, plugins ? '' : modLoader && loaderLabel(modLoader)].filter(Boolean).join(' · ');
  // 버전 고르기 창의 [설치]가 곧 확인이라, 같은 모드팩이 있으면 그 창에서 알린다 (두 사이트 것 모두)
  const pickHave = packs && picker ? [picker, ...(picker.alt ? [picker.alt] : [])].flatMap((p) => samePackNames(getInstances().list, p.provider, p.id)) : [];
  const pickLoad = (s: PickSite, q: PickQuery) => {
    const mc = q.mc || (q.all ? '' : mcFilter);
    const loader = plugins ? loaderValue : q.loader || (q.all ? '' : modLoader);
    return packs
      ? invoke<{ ok: boolean; error?: string; versions?: ModVersion[]; total?: number }>('packs_versions', { provider: s.provider, projectId: s.id, mc, loader, page: q.page })
      : invoke<{ ok: boolean; error?: string; versions?: ModVersion[]; total?: number }>('find_versions', { provider: s.provider, kind: rustKind, projectId: s.id, mc, loader, page: q.page });
  };
  // 고른 곳의 것으로 바꿔서 (모드팩은 새 인스턴스로 설치, 나머지는 넣을 곳 고르기 창)
  const pickDone = async (h: Found, s: PickSite, v: ModVersion) => {
    const one: Found = { ...h, provider: s.provider, id: s.id, downloads: s.provider === h.provider ? h.downloads : (h.alt?.downloads ?? 0), alt: undefined };
    if (!packs) return setTarget({ hit: one, version: { ...v, loaders: v.loaders ?? [] } });
    setStarting(keyOf(h));
    try {
      const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider: s.provider, projectId: s.id, versionId: v.id, title: h.title, icon: h.icon });
      if (!r.ok) return showToast(r.error ?? '시작하지 못했어요.', true);
      packStarted(h.title, h.icon);
      showToast(`${v.number || v.name} 버전을 설치해요.`);
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setStarting('');
    }
  };

  return (
    <>
      {author && (
        <AuthorPage key={`${author.provider}:${author.org ? 'org:' : ''}${author.who}`} active={active} hidden={Boolean(chosen)} author={author} onOpen={openFromAuthor} />
      )}
      {chosen && (
        <PackDetail
          key={keyOf(chosen)}
          active={active}
          hit={chosen}
          start={startTab}
          find={packs ? undefined : { kind: rustKind as FindKind, mc: mcFilter, loader: loaderValue, pick: (v) => getInto(chosen, v) }}
          want={packs && fromList ? { mc: mcFilter, loader: modLoader } : undefined}
          jump={{ tag: { can: (t) => catOf(chosen, t) !== null, pick: (t) => pickTag(chosen, t) }, author: authorOf(chosen) ? () => openAuthor(chosen) : undefined }}
        />
      )}
      {picker && (
        <VersionPickDialog<ModVersion>
          key={keyOf(picker)}
          hit={picker}
          verb={packs ? '설치' : '받기'}
          note={[pickNote && `${pickNote}에 맞는 버전만 보여요.`, pickHave.length > 0 && samePackLine(pickHave)].filter(Boolean).join(' ') || undefined}
          filters={{ mc: mcFilter, loader: modLoader, loaders: packs || kind === 'mods' }}
          load={pickLoad}
          onPick={(s, v) => pickDone(picker, s, v)}
          onClose={() => setPicker(null)}
        />
      )}
      {target && packs === false && <TargetDialog hit={target.hit} kind={rustKind as FindKind} plugin={plugins} version={target.version} onClose={() => setTarget(null)} />}
      <section className={`page fp${side ? '' : ' wide'}`} data-page="find" hidden={!active || Boolean(chosen || author)}>
        {side && (
          <aside className="fs" aria-label="필터" onAnimationEnd={settleChild}>
            <FilterHead count={filterCount} onReset={reset} />
            <div className="fs-scroll">
              {kind === 'worlds' ? (
                <p className="versions fs-hint">월드는 CurseForge에서만 받을 수 있어요</p>
              ) : plugins ? (
                <p className="versions fs-hint">플러그인은 Modrinth에서 받아요</p>
              ) : (
                <RadioGroup<Source>
                  title="받을 곳"
                  name="find-source"
                  value={source}
                  options={[
                    { id: 'all', label: '모두' },
                    { id: 'modrinth', label: 'Modrinth', icon: <ProviderIcon provider="modrinth" /> },
                    { id: 'curseforge', label: 'CurseForge', off: !cfReady, icon: <ProviderIcon provider="curseforge" /> },
                    ...(packs ? [{ id: 'ftb' as const, label: 'FTB', icon: <ProviderIcon provider="ftb" /> }] : []),
                  ]}
                  onPick={pickSource}
                />
              )}
              {filterable && (
                <>
                  <Group title="마인크래프트 버전">
                    <span id="market-mc" className="sr-only">
                      마인크래프트 버전
                    </span>
                    <Dropdown value={mcFilter} onChange={setMcFilter} labelledBy="market-mc" options={[{ value: '', label: '모든 버전' }, ...mcList.map((v) => ({ value: v, label: v }))]} />
                  </Group>
                  {plugins ? (
                    <RadioGroup<string> title="서버 종류" name="find-plugin-loader" value={pluginLoader} options={PLUGIN_LOADERS} onPick={setLoaderFilter} />
                  ) : (
                    showLoader && <RadioGroup<string> title="모드 로더" name="find-loader" value={modLoader} options={[{ id: '', label: '모두' }, ...LOADERS.filter((l) => l.id !== 'vanilla')]} onPick={setLoaderFilter} />
                  )}
                  <CategoryGroups from={catSources} categories={categories} cats={cats} setCats={setCats} />
                </>
              )}
            </div>
          </aside>
        )}
        <div className="fm">
          <FindBar
            layout={layout}
            filterCount={filterCount}
            query={query}
            setQuery={setQuery}
            kindPicker={
              <>
                <span id="find-kind" className="sr-only">
                  찾을 종류
                </span>
                <Dropdown className="fm-kind" fit value={kind} onChange={(v) => pickKind(kindOf(v))} labelledBy="find-kind" options={KINDS.filter((k) => canServe || k.id !== 'plugins').map((k) => ({ value: k.id, label: k.label }))} />
              </>
            }
            placeholder={`${kindWord} 이름으로 찾기`}
            sort={filterable ? effSort : null}
            setSort={(v) => {
              sortTouched.current = true;
              setSort(v);
            }}
            source={source === 'all' && !cfReady ? 'modrinth' : source}
          >
            {packs && (
              <button type="button" className="outline-button fm-new" title="파일 불러오기" aria-label="파일 불러오기" onClick={() => openNewInstance('import')}>
                <Ico g={G.file} />
                <span>파일 불러오기</span>
              </button>
            )}
          </FindBar>
          <FindResults
            find={find}
            grid={grid}
            onOpen={(h) => choose(h)}
            authorLink={(h) => (authorOf(h) ? () => openAuthor(h) : undefined)}
            onVersions={(h) => choose(h, 'versions')}
            onGet={packs ? quickInstall : (h) => getInto(h)}
            onServer={packs && canServe ? quickServer : undefined}
            get={rowGet}
            info={hitVersionLine}
            noneTitle={noneTitle}
            onClear={query || filterCount ? () => (setQuery(''), reset()) : undefined}
          />
        </div>
      </section>
    </>
  );
}
