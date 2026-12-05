// 인스턴스의 받기 화면: 모드·리소스 팩·셰이더 팩을 찾아 이 인스턴스에 넣는다. 모드팩 찾기와 같은 모양(왼쪽 필터 + 오른쪽 목록, 누르면 상세).
// 이 인스턴스의 마인크래프트 버전(모드는 모드 로더도)에 맞는 것만 찾고, 받을 때 Rust가 다시 확인한다.
// 여러 개를 잇달아 누르면 차례로 받는다 (같은 의존 모드를 두 번 받지 않게 한 번에 하나씩).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import BackButton from '../../components/BackButton';
import InstArt from '../../components/InstArt';
import { ago } from '../../lib/instancesStore';
import { josa } from '../../lib/josa';
import { showToast } from '../../lib/toast';
import { inTauri, invoke } from '../../lib/tauri';
import PackDetail, { type DetailTab } from '../find/PackDetail';
import { ProviderIcon } from '../../components/ProviderIcon';
import { CategoryGroups, FilterHead, FindBar, FindResults, RadioGroup, keep, saved, useFindLayout, usePageBack, useReturnFocus } from '../find/list';
import { sortFrom, sortOk } from '../find/labels';
import { NO_CATS, keyOf, sourcesFor, useFindSearch, type CatProvider, type Found, type SearchResult } from '../find/useFindSearch';
import { WORD, fitLine, marketOk, modName, nameKey, type MarketKind } from './content';
import type { FindResult, InstModsResult, InstPacksResult, Instance, ModVersion } from './types';
import { useFileDrop } from './useFileDrop';

type Source = 'all' | CatProvider;
const KINDS: MarketKind[] = ['mods', 'resourcepacks', 'shaderpacks'];

export default function ContentMarket({ inst, kind, active, startQuery, onKind, onClose }: { inst: Instance; kind: MarketKind; active: boolean; startQuery: string; onKind: (kind: MarketKind) => void; onClose: () => void }) {
  const id = inst.id;
  const w = WORD[kind];
  const [source, setSource] = useState<Source>(() => (['modrinth', 'curseforge'].includes(saved('marketSource', 'all')) ? (saved('marketSource', 'all') as Source) : 'all'));
  const [cfReady, setCfReady] = useState(true);
  const [query, setQuery] = useState(startQuery);
  const [sort, setSort] = useState('relevance');
  const sortTouched = useRef(false);
  const [categories, setCategories] = useState<Record<CatProvider, { id: string; name: string }[]>>({ modrinth: [], curseforge: [] });
  const [cats, setCats] = useState(NO_CATS);
  const [chosen, setChosen] = useState<Found | null>(null);
  const [startTab, setStartTab] = useState<DetailTab>('intro');
  const [names, setNames] = useState<Set<string>>(new Set()); // 이미 들어 있는 것의 이름
  const [got, setGot] = useState<Set<string>>(new Set()); // 이 화면에서 받은 것
  const [waiting, setWaiting] = useState<string[]>([]); // 받는 중·차례를 기다리는 것 (맨 앞이 받는 중)
  const [failed, setFailed] = useState<{ title: string; text: string; openUrl?: string } | null>(null);
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  const layout = useFindLayout();
  const { grid, side } = layout;

  // CurseForge를 쓸 수 없게 됐으면 Modrinth에서 찾는다
  const all: CatProvider[] = cfReady ? ['curseforge', 'modrinth'] : ['modrinth'];
  const from = source === 'all' || (source === 'curseforge' && !cfReady) ? all : [source];
  const effSort = sortTouched.current ? sort : 'relevance';
  const find = useFindSearch({
    active,
    paused: Boolean(chosen),
    from: sortFrom(effSort, sourcesFor(from, cats)),
    byDownloads: effSort === 'downloads',
    blocked: '',
    none: `맞는 ${josa(w.noun, '이/가')} 없어요`,
    key: JSON.stringify([cfReady, source, query, effSort, cats, inst.mcVersion, inst.loader]),
    fetch: (provider, offset) => invoke<SearchResult>('inst_find_search', { provider, id, kind, query: query.trim(), offset, sort: effSort, categories: cats[provider as CatProvider] }),
  });

  useEffect(() => {
    if (!inTauri) return;
    let stale = false;
    invoke<{ curseforge: boolean }>('packs_providers')
      .then((r) => !stale && setCfReady(r.curseforge))
      .catch(() => {});
    for (const provider of ['modrinth', 'curseforge'] as const)
      invoke<{ ok: boolean; categories?: { id: string; name: string }[] }>('inst_find_categories', { provider, kind })
        .then((r) => !stale && r.ok && r.categories && setCategories((c) => ({ ...c, [provider]: r.categories! })))
        .catch(() => {});
    return () => {
      stale = true;
    };
  }, [kind]);

  // 이미 들어 있는 것
  const readNames = useCallback((r: InstModsResult & InstPacksResult) => {
    if (r.ok) setNames(new Set([...(r.mods ?? []).map(modName), ...(r.packs ?? []).map((p) => p.name.replace(/\.zip$/i, ''))].map(nameKey)));
  }, []);
  useEffect(() => {
    if (!inTauri) return;
    let stale = false;
    const load = () =>
      invoke<InstModsResult & InstPacksResult>(kind === 'mods' ? 'inst_mods_list' : 'inst_packs_list', { id, kind })
        .then((r) => !stale && readNames(r))
        .catch(() => {});
    const onFiles = (e: Event) => (e as CustomEvent<string>).detail === id && load();
    load();
    window.addEventListener('mylauncher:inst-files', onFiles);
    return () => {
      stale = true;
      window.removeEventListener('mylauncher:inst-files', onFiles);
    };
  }, [id, kind, readNames]);
  const has = (h: Found) => got.has(keyOf(h)) || names.has(nameKey(h.title));

  // 받기: 누른 차례대로 하나씩. versionId가 없으면 이 인스턴스에 맞는 가장 새 정식 버전
  const run = async (h: Found, versionId?: string) => {
    const key = keyOf(h);
    try {
      let vid = versionId;
      if (!vid) {
        const v = await invoke<{ ok: boolean; error?: string; versions?: ModVersion[] }>('inst_find_versions', { provider: h.provider, id, kind, projectId: h.id });
        vid = (v.versions?.find((x) => x.type === 'release') ?? v.versions?.[0])?.id;
        if (!v.ok || !vid) return setFailed({ title: h.title, text: v.error ?? '이 인스턴스에 맞는 버전이 없어요.' });
      }
      const r = await invoke<FindResult>('inst_find_install', { provider: h.provider, id, kind, projectId: h.id, versionId: vid });
      if (!r.ok) return setFailed({ title: h.title, text: r.error ?? '받지 못했어요.', openUrl: r.openUrl });
      setGot((s) => new Set(s).add(key));
      setFailed(null);
      const more = (r.added?.length ?? 1) - 1;
      const skipped = r.skipped?.length ? ` (건너뜀: ${r.skipped.join(' / ')})` : '';
      showToast(more > 0 ? `${josa(`'${h.title}'`, '과/와')} 꼭 필요한 모드 ${more}개를 넣었어요.${skipped}` : `${josa(`'${h.title}'`, '을/를')} 넣었어요.${skipped}`);
      window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: id }));
    } catch (e) {
      setFailed({ title: h.title, text: String(e) });
    } finally {
      setWaiting((l) => l.filter((x) => x !== key));
    }
  };
  const install = (h: Found, versionId?: string) => {
    const key = keyOf(h);
    if (waiting.includes(key)) return Promise.resolve();
    setWaiting((l) => [...l, key]);
    const job = chain.current.then(() => run(h, versionId));
    chain.current = job;
    return job;
  };
  const stateOf = (h: Found) => {
    const n = waiting.indexOf(keyOf(h));
    return n < 0 ? '' : n === 0 ? '받는 중…' : '기다리는 중';
  };

  // 파일을 창에 끌어다 놓으면 이 인스턴스에 넣는다
  const onDrop = useCallback(
    async (files: string[]) => {
      const r = await invoke<InstModsResult & InstPacksResult>(kind === 'mods' ? 'inst_mods_add_paths' : 'inst_packs_add_paths', { id, kind, files }).catch((e): InstModsResult & InstPacksResult => ({ ok: false, error: String(e) }) as InstModsResult & InstPacksResult);
      if (!r.ok) return showToast(r.error ?? '넣지 못했어요.', true);
      showToast([r.added?.length ? `${r.added.length}개를 넣었어요.` : '', r.skipped?.length ? `건너뜀: ${r.skipped.join(' / ')}` : ''].filter(Boolean).join(' '));
      readNames(r);
    },
    [id, kind, readNames],
  );
  useFileDrop(active, onDrop);

  // 뒤로: 상세 → 목록 → 인스턴스 화면
  usePageBack(active, 'instances', () => (chosen ? setChosen(null) : onClose()));
  useReturnFocus(Boolean(chosen));
  // 열면 찾기 칸에서 시작한다
  const root = useRef<HTMLElement>(null);
  useEffect(() => {
    root.current?.querySelector<HTMLElement>('.fm-bar input')?.focus({ preventScroll: true });
  }, []);

  const choose = (h: Found, tab: DetailTab = 'intro') => {
    setStartTab(tab);
    setChosen(h);
  };
  const filterCount = cats.modrinth.length + cats.curseforge.length;
  const fit = fitLine(inst, kind);
  const kinds = useMemo(() => KINDS.filter((k) => marketOk(inst, k)), [inst]);

  const problem = failed && (
    <p className="versions bad fm-fail" role="status">
      <span>
        {failed.title}: {failed.text}
      </span>
      {failed.openUrl && (
        <button type="button" className="link-button" onClick={() => invoke('packs_open_link', { url: failed.openUrl })}>
          CurseForge 페이지 열기
        </button>
      )}
      <button type="button" className="link-button" onClick={() => setFailed(null)}>
        닫기
      </button>
    </p>
  );

  return (
    <>
      {chosen && (
        <PackDetail
          key={keyOf(chosen)}
          active={active}
          hit={chosen}
          start={startTab}
          content={{ id, kind, name: inst.name, mc: inst.mcVersion, fit, have: has(chosen), state: stateOf(chosen), install: (v) => install(chosen, v), problem }}
        />
      )}
      <section className={`page fp${side ? '' : ' wide'}`} data-page="instances" hidden={!active || Boolean(chosen)} ref={root}>
        {side && (
          <aside className="fs" aria-label="받을 것 고르기">
            <div className="fs-inst">
              <BackButton className="back-sq" />
              <InstArt inst={inst} />
              <span>
                <strong title={inst.name}>{inst.name}</strong>
                <small>{fitLine(inst, inst.loader === 'vanilla' ? 'resourcepacks' : 'mods').replace('마인크래프트 ', '')}</small>
              </span>
            </div>
            {kinds.length > 1 && (
              <div className="fs-kinds" role="group" aria-label="받을 것의 종류">
                {kinds.map((k) => (
                  <button key={k} type="button" className={k === kind ? 'on' : ''} aria-pressed={k === kind} onClick={() => k !== kind && onKind(k)}>
                    {WORD[k].noun}
                  </button>
                ))}
              </div>
            )}
            <FilterHead count={filterCount} onReset={() => setCats(NO_CATS)} />
            <div className="fs-scroll">
              <RadioGroup<Source>
                title="받을 곳"
                name="content-source"
                value={source === 'curseforge' && !cfReady ? 'all' : source}
                options={[
                  { id: 'all', label: '모두' },
                  { id: 'modrinth', label: 'Modrinth', icon: <ProviderIcon provider="modrinth" /> },
                  { id: 'curseforge', label: 'CurseForge', off: !cfReady, icon: <ProviderIcon provider="curseforge" /> },
                ]}
                onPick={(p) => {
                  setSource(p);
                  keep('marketSource', p);
                  setCats(NO_CATS);
                  if (!sortOk(sort, p)) {
                    sortTouched.current = false;
                    setSort('downloads');
                  }
                }}
              />
              <CategoryGroups from={from} categories={categories} cats={cats} setCats={setCats} />
            </div>
          </aside>
        )}
        <div className="fm">
          <FindBar
            lead={!side && <BackButton className="back-sq" />}
            layout={layout}
            filterCount={filterCount}
            query={query}
            setQuery={setQuery}
            placeholder={`받을 ${w.noun} 찾기`}
            sort={effSort}
            setSort={(v) => {
              sortTouched.current = true;
              setSort(v);
            }}
            source={!cfReady ? 'modrinth' : source}
          />
          <FindResults
            find={find}
            grid={grid}
            top={problem}
            onOpen={(h) => choose(h)}
            onVersions={(h) => choose(h, 'versions')}
            onGet={(h) => install(h)}
            get={(h) => {
              const state = stateOf(h);
              return { label: state || (has(h) ? '이미 있어요' : '받기'), title: `${fit}에 맞는 가장 새 정식 버전을 받아요${kind === 'mods' ? '. 꼭 필요한 모드도 같이 받아요' : ''}`, disabled: state !== '', busy: state !== '', done: !state && has(h) };
            }}
            info={(h) => (h.updated ? `${ago(h.updated)} 업데이트` : '')}
            noneTitle={`맞는 ${josa(w.noun, '이/가')} 없어요`}
            onClear={query || filterCount ? () => (setQuery(''), setCats(NO_CATS)) : undefined}
          />
        </div>
      </section>
    </>
  );
}
