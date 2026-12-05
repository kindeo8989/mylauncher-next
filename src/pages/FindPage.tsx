// 모드팩 찾기: 모드팩을 찾아 새 인스턴스로 설치한다. (모드·리소스 팩·셰이더 팩은 인스턴스의 받기 화면 instances/ContentMarket)
// 왼쪽은 필터(받을 곳·버전·모드 로더·분류), 오른쪽은 찾기 줄과 목록(줄/카드). 줄에 올리면 [설치](가장 새 정식 버전)와 [버전 고르기], 누르면 상세(find/PackDetail).
// "모두"는 Modrinth와 CurseForge를 같이 찾아 섞는다 (CurseForge 열쇠가 없으면 Modrinth만).
// 화면은 숨겨져도 남아 있어서 돌아오면 찾던 것이 그대로다. 다른 화면에서 열 때는 playFlow.openFind({ kind: 'modpacks' }).
import { useEffect, useRef, useState } from 'react';
import { inTauri, invoke } from '../lib/tauri';
import { backToInstances, openNewInstance, packStarted } from '../lib/playFlow';
import { showToast } from '../lib/toast';
import { Dropdown } from '../components/Dropdown';
import { LOADERS, loaderLabel, type McVersion, type PackVersion } from './instances/types';
import { hitVersionLine, sortFrom, sortOk } from './find/labels';
import { ProviderIcon } from '../components/ProviderIcon';
import { CategoryGroups, FilterHead, FindBar, FindResults, Group, RadioGroup, useFindLayout, usePageBack, useReturnFocus } from './find/list';
import { NO_CATS, keyOf, sourcesFor, useFindSearch, type CatProvider, type Found, type Provider, type SearchResult } from './find/useFindSearch';
import PackDetail, { type DetailTab } from './find/PackDetail';

type Source = 'all' | Provider;

export default function FindPage({ active }: { active: boolean }) {
  const [source, setSource] = useState<Source>('all');
  const [cfReady, setCfReady] = useState(true);
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState('relevance');
  const sortTouched = useRef(false);
  const fromInstance = useRef(false); // 상세를 인스턴스 개요의 [보기]로 열었다
  const [mcList, setMcList] = useState<string[]>([]);
  const [mcFilter, setMcFilter] = useState('');
  const [loaderFilter, setLoaderFilter] = useState('');
  const [categories, setCategories] = useState<Record<CatProvider, { id: string; name: string }[]>>({ modrinth: [], curseforge: [] });
  const [cats, setCats] = useState(NO_CATS);
  const [chosen, setChosen] = useState<Found | null>(null);
  const [startTab, setStartTab] = useState<DetailTab>('intro');
  const [starting, setStarting] = useState(''); // [설치]를 눌러 시작하는 중인 모드팩
  const layout = useFindLayout();
  const { grid, side } = layout;

  const effSort = sortTouched.current ? sort : 'relevance';
  const filterable = source !== 'ftb';
  const cfBlocked = source === 'curseforge' && !cfReady;
  // 분류를 고를 수 있는 곳
  const catSources: CatProvider[] = source === 'all' ? (cfReady ? ['curseforge', 'modrinth'] : ['modrinth']) : source === 'ftb' || cfBlocked ? [] : [source];

  const find = useFindSearch({
    active,
    paused: Boolean(chosen),
    from: source === 'all' ? sortFrom(effSort, sourcesFor(catSources, cats)) : [source],
    byDownloads: effSort === 'downloads',
    blocked: cfBlocked ? 'CurseForge는 아직 쓸 수 없어요. 다른 곳에서 찾아보세요.' : '',
    none: '맞는 모드팩이 없어요',
    key: JSON.stringify([cfReady, source, query, effSort, mcFilter, loaderFilter, cats]),
    fetch: (p, offset) => invoke<SearchResult>('packs_search', { provider: p, query, offset, ...(p === 'ftb' ? {} : { sort: effSort, mc: mcFilter, loader: loaderFilter, categories: cats[p] }) }),
  });

  // 다른 화면에서 "모드팩 찾기"로 열면 처음 목록으로
  useEffect(() => {
    const onFind = () => {
      fromInstance.current = false;
      setChosen(null);
    };
    window.addEventListener('mylauncher:find', onFind);
    return () => window.removeEventListener('mylauncher:find', onFind);
  }, []);

  // 다른 화면(인스턴스 개요)에서 모드팩 상세를 바로 열어 달라고 보낸다
  useEffect(() => {
    const onPack = (e: Event) => {
      fromInstance.current = true;
      setStartTab('intro');
      setChosen((e as CustomEvent<Found>).detail);
    };
    window.addEventListener('mylauncher:find-pack', onPack);
    return () => window.removeEventListener('mylauncher:find-pack', onPack);
  }, []);

  // 상세를 보는 중에 뒤로 가면 목록으로
  // 인스턴스 개요의 [보기]로 열었으면 목록이 아니라 그 인스턴스 화면으로 돌아간다
  usePageBack(Boolean(chosen), 'find', (fromHistory) => {
    const toInstance = fromInstance.current;
    fromInstance.current = false;
    setChosen(null);
    if (!toInstance) return;
    if (fromHistory) return false; // 앞 화면(인스턴스)으로 기록을 따라 돌아간다
    backToInstances();
  });
  useReturnFocus(Boolean(chosen));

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
      if (categories[p].length || (p === 'curseforge' && !cfReady)) continue;
      invoke<{ ok: boolean; categories?: { id: string; name: string }[] }>('packs_categories', { provider: p })
        .then((r) => !stale && r.ok && r.categories?.length && setCategories((c) => ({ ...c, [p]: r.categories! })))
        .catch(() => {});
    }
    return () => {
      stale = true;
    };
  }, [active, cfReady, categories]);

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
  const choose = (h: Found, tab: DetailTab = 'intro') => {
    setStartTab(tab);
    setChosen(h);
  };

  // 줄의 [설치]: 가장 새 정식 버전을 바로 설치한다 (버전을 고르려면 줄을 눌러 상세에서)
  const quickInstall = async (h: Found) => {
    setStarting(keyOf(h));
    try {
      const v = await invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider: h.provider, projectId: h.id });
      // 필터에서 고른 버전·모드 로더에 맞는 것 중에서 고른다
      const fits = (v.versions ?? []).filter((x) => (!mcFilter || x.mc.includes(mcFilter)) && (!loaderFilter || !x.loaders?.length || x.loaders.includes(loaderFilter)));
      const pickVersion = fits.find((x) => x.type === 'release') ?? fits[0];
      if (!v.ok || !pickVersion) return showToast(v.error ?? '받을 수 있는 버전이 없어요.', true);
      // 같은 마인크래프트 버전에 모드 로더가 여럿이면 저절로 고르지 않고 물어본다
      const loaders = new Set(fits.filter((x) => x.type === pickVersion.type && x.mc[0] === pickVersion.mc[0]).flatMap((x) => (x.loaders ?? []).filter((l) => LOADERS.some((k) => k.id === l))));
      if (!loaderFilter && loaders.size > 1) {
        showToast('모드 로더가 여러 개인 모드팩이에요. 받을 버전을 골라 주세요.');
        return choose(h, 'versions');
      }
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

  const filterCount = (mcFilter ? 1 : 0) + (loaderFilter ? 1 : 0) + cats.modrinth.length + cats.curseforge.length;

  return (
    <>
      {chosen && <PackDetail key={keyOf(chosen)} active={active} hit={chosen} start={startTab} />}
      <section className={`page fp${side ? '' : ' wide'}`} data-page="find" hidden={!active || Boolean(chosen)}>
        {side && (
          <aside className="fs" aria-label="필터">
            <FilterHead count={filterCount} onReset={reset} />
            <div className="fs-scroll">
              <RadioGroup<Source>
                title="받을 곳"
                name="find-source"
                value={source}
                options={[
                  { id: 'all', label: '모두' },
                  { id: 'modrinth', label: 'Modrinth', icon: <ProviderIcon provider="modrinth" /> },
                  { id: 'curseforge', label: 'CurseForge', off: !cfReady, icon: <ProviderIcon provider="curseforge" /> },
                  { id: 'ftb', label: 'FTB', icon: <ProviderIcon provider="ftb" /> },
                ]}
                onPick={pickSource}
              />
              {filterable && (
                <>
                  <Group title="마인크래프트 버전">
                    <span id="market-mc" className="sr-only">
                      마인크래프트 버전
                    </span>
                    <Dropdown value={mcFilter} onChange={setMcFilter} labelledBy="market-mc" options={[{ value: '', label: '모든 버전' }, ...mcList.map((v) => ({ value: v, label: v }))]} />
                  </Group>
                  <RadioGroup<string> title="모드 로더" name="find-loader" value={loaderFilter} options={[{ id: '', label: '모두' }, ...LOADERS.filter((l) => l.id !== 'vanilla')]} onPick={setLoaderFilter} />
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
            placeholder="모드팩 이름으로 찾기"
            sort={filterable ? effSort : null}
            setSort={(v) => {
              sortTouched.current = true;
              setSort(v);
            }}
            source={source === 'all' && !cfReady ? 'modrinth' : source}
          >
            <button type="button" className="outline-button fm-new" onClick={() => openNewInstance('import')}>
              파일 불러오기
            </button>
          </FindBar>
          <FindResults
            find={find}
            grid={grid}
            onOpen={(h) => choose(h)}
            onVersions={(h) => choose(h, 'versions')}
            onGet={quickInstall}
            get={(h) => ({ label: starting === keyOf(h) ? '시작하는 중…' : '설치', title: '가장 새 정식 버전을 새 인스턴스로 설치해요', disabled: starting !== '', busy: starting === keyOf(h) })}
            info={hitVersionLine}
            noneTitle="맞는 모드팩이 없어요"
            onClear={query || filterCount ? () => (setQuery(''), reset()) : undefined}
          />
        </div>
      </section>
    </>
  );
}
