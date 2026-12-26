// 인스턴스의 받기 화면: 모드·리소스 팩·셰이더 팩을 찾아 이 인스턴스에 넣는다. 모드팩 찾기와 같은 모양(왼쪽 필터 + 오른쪽 목록, 누르면 상세).
// 이 인스턴스의 마인크래프트 버전(모드는 모드 로더도)에 맞는 것만 찾고, 받을 때 Rust가 다시 확인한다.
// 여러 개를 잇달아 누르면 차례로 받는다 (같은 의존 모드를 두 번 받지 않게 한 번에 하나씩).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import BackButton from '../../../components/BackButton';
import InstArt from '../../../components/InstArt';
import { ago } from '../../../lib/instances/instancesStore';
import { josa } from '../../../lib/josa';
import { showToast } from '../../../lib/toast';
import { inTauri, invoke } from '../../../lib/tauri';
import PackDetail, { type DetailTab } from '../../find/PackDetail';
import VersionPickDialog, { type PickQuery, type PickSite } from '../../find/VersionPickDialog';
import { ProviderIcon } from '../../../components/ProviderIcon';
import { CategoryGroups, FilterHead, FindBar, FindResults, RadioGroup, keep, saved, useFindLayout, usePageBack, useReturnFocus } from '../../find/list';
import { settleChild } from '../../../lib/animOnce';
import { sortFrom, sortOk } from '../../find/labels';
import { NO_CATS, keyOf, sourcesFor, useFindSearch, type CatProvider, type Found, type SearchResult } from '../../find/useFindSearch';
import { wordOf, fitLine, marketOk, modName, alreadyHave, onlineOf, type FindKind, type MarketKind } from '../content';
import { installContent } from '../contentInstall';
import { isPluginLoader, type InstModsResult, type InstPacksResult, type Instance, type ModOnline, type ModVersion } from '../types';
import { useFileDrop } from '../useFileDrop';
import { takeStartFilter } from '../../../lib/searchJump';

type Source = 'all' | CatProvider;
const KINDS: MarketKind[] = ['mods', 'resourcepacks', 'shaderpacks'];

// kinds: 왼쪽에서 고를 수 있는 종류 (기본은 인스턴스의 모드·리소스 팩·셰이더 팩). page: 이 화면이 속한 화면 이름 (뒤로 가기가 그 화면으로 돌아오게. 서버 화면은 servers)
export default function ContentMarket({ inst, kind, active, startQuery, onKind, onClose, kinds: kindList, page = 'instances' }: { inst: Instance; kind: FindKind; active: boolean; startQuery: string; onKind: (kind: FindKind) => void; onClose: () => void; kinds?: FindKind[]; page?: string }) {
  const id = inst.id;
  const w = wordOf(inst, kind);
  const [source, setSource] = useState<Source>(() => (['modrinth', 'curseforge'].includes(saved('marketSource', 'all')) ? (saved('marketSource', 'all') as Source) : 'all'));
  const [cfAvail, setCfReady] = useState(true);
  const plugin = kind === 'mods' && isPluginLoader(inst.loader); // 플러그인 서버: CurseForge의 Bukkit 플러그인 분류에서 찾는다
  const cfReady = cfAvail;
  const [query, setQuery] = useState(() => takeStartFilter(`${inst.id}:${kind}:market`) ?? startQuery);
  const [sort, setSort] = useState('relevance');
  const sortTouched = useRef(false);
  const [categories, setCategories] = useState<Record<CatProvider, { id: string; name: string }[]>>({ modrinth: [], curseforge: [] });
  const [cats, setCats] = useState(NO_CATS);
  const [chosen, setChosen] = useState<Found | null>(null);
  const [picker, setPicker] = useState<Found | null>(null); // 두 사이트에 같이 있는 것의 버전 고르기 창
  const [startTab, setStartTab] = useState<DetailTab>('intro');
  const [files, setFiles] = useState<{ file: string; name: string }[]>([]); // 이미 들어 있는 것 (파일 이름과 보이는 이름)
  const [online, setOnline] = useState<Record<string, ModOnline>>({}); // 그 파일들이 사이트의 무엇인지 (프로젝트 번호)
  const [got, setGot] = useState<Set<string>>(new Set()); // 이 화면에서 받은 것
  const [waiting, setWaiting] = useState<string[]>([]); // 받는 중·차례를 기다리는 것 (맨 앞이 받는 중)
  const [failed, setFailed] = useState<{ title: string; text: string; openUrl?: string } | null>(null);
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  const titles = useRef(new Map<string, string>()); // 줄 선 것의 이름 (취소 줄에 보인다)
  const cancelled = useRef(new Set<string>()); // 차례가 오기 전에 취소한 것
  const [batch, setBatch] = useState({ total: 0, done: 0, failed: 0 }); // "N/M 완료, 실패 K"
  const gone = useRef(false); // 이 화면을 닫았는지 (줄 선 받기는 닫아도 이어진다)
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
    };
  }, []);
  const layout = useFindLayout();
  const { grid, side } = layout;

  // CurseForge를 쓸 수 없게 됐으면 Modrinth에서 찾는다
  const worlds = kind === 'worlds'; // 월드는 CurseForge에만 있다
  const listed = kind === 'mods' || kind === 'resourcepacks' || kind === 'shaderpacks'; // 이미 들어 있는 것을 읽을 수 있는 종류
  const all: CatProvider[] = worlds ? (cfReady ? ['curseforge'] : []) : cfReady ? ['curseforge', 'modrinth'] : ['modrinth'];
  const from = worlds ? all : source === 'all' || (source === 'curseforge' && !cfReady) ? all : [source];
  const effSort = sortTouched.current ? sort : 'relevance';
  const find = useFindSearch({
    active,
    paused: Boolean(chosen),
    from: sortFrom(effSort, sourcesFor(from, cats)),
    byDownloads: effSort === 'downloads',
    blocked: worlds && !cfReady ? '월드는 CurseForge에서만 찾을 수 있어요. 이 PC에서는 CurseForge를 쓸 수 없어요.' : '',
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
      invoke<{ ok: boolean; categories?: { id: string; name: string }[] }>('inst_find_categories', { provider, kind, plugin })
        .then((r) => !stale && r.ok && r.categories && setCategories((c) => ({ ...c, [provider]: r.categories! })))
        .catch(() => {});
    return () => {
      stale = true;
    };
  }, [kind, plugin]);

  // 이미 들어 있는 것
  const readNames = useCallback((r: InstModsResult & InstPacksResult) => {
    if (r.ok) setFiles([...(r.mods ?? []).map((m) => ({ file: m.file, name: modName(m) })), ...(r.packs ?? []).map((p) => ({ file: p.name, name: p.name.replace(/\.zip$/i, '') }))]);
  }, []);
  useEffect(() => {
    setFiles([]);
    setOnline({});
    if (!inTauri || !listed) return;
    let stale = false;
    const load = () => {
      invoke<InstModsResult & InstPacksResult>(kind === 'mods' ? 'inst_mods_list' : 'inst_packs_list', { id, kind })
        .then((r) => !stale && readNames(r))
        .catch(() => {});
      // 이름은 사이트와 파일이 다를 수 있어서("Iris Shaders"와 "Iris") 번호를 알아 온다. 기억해 둔 것을 쓰고 새 파일만 묻는다
      invoke<{ ok: boolean; mods?: Record<string, ModOnline> }>(kind === 'mods' ? 'inst_mods_online' : 'inst_packs_online', { id, kind })
        .then((r) => !stale && r.ok && r.mods && setOnline(r.mods))
        .catch(() => {});
    };
    const onFiles = (e: Event) => (e as CustomEvent<string>).detail === id && load();
    load();
    window.addEventListener('mylauncher:inst-files', onFiles);
    return () => {
      stale = true;
      window.removeEventListener('mylauncher:inst-files', onFiles);
    };
  }, [id, kind, listed, readNames]);
  const have = useMemo(
    () =>
      files.map((f) => {
        const o = onlineOf(online, f.file);
        return { names: [f.name, ...(o?.name ? [o.name] : [])], ids: o?.ids ?? {} };
      }),
    [files, online],
  );
  const has = (h: Found) => got.has(keyOf(h)) || alreadyHave(h.title, [h, ...(h.alt ? [h.alt] : [])], have);
  // 버전 고르기 창: 두 곳에서 이 인스턴스에 맞는 버전만
  const pickLoad = (s: PickSite, q: PickQuery) => invoke<{ ok: boolean; error?: string; versions?: ModVersion[]; total?: number }>('inst_find_versions', { provider: s.provider, id, kind, projectId: s.id, page: q.page });

  // 받기: 누른 차례대로 하나씩. versionId가 없으면 이 인스턴스에 맞는 가장 새 정식 버전. site가 있으면 그곳(버전 고르기 창에서 고른 곳)에서
  const run = async (h: Found, versionId?: string, site?: PickSite) => {
    const key = keyOf(h);
    const r = await installContent({ provider: site?.provider ?? h.provider, id, kind, projectId: site?.id ?? h.id, title: h.title, versionId });
    if (r.ok) {
      setGot((s) => new Set(s).add(key));
      setFailed(null);
    } else if (gone.current) {
      // 아래의 실패 줄을 보일 화면이 없으니 안내로 알린다
      const url = r.openUrl;
      showToast(`'${inst.name}'에 ${josa(`'${h.title}'`, '을/를')} 넣지 못했어요. ${r.error}`, true, url ? { label: 'CurseForge 페이지 열기', run: () => void invoke('packs_open_link', { url }) } : undefined);
    } else setFailed({ title: h.title, text: r.error, openUrl: r.openUrl });
    setBatch((b) => ({ ...b, done: b.done + 1, failed: b.failed + (r.ok ? 0 : 1) }));
    setWaiting((l) => l.filter((x) => x !== key));
  };
  const install = (h: Found, versionId?: string, site?: PickSite) => {
    const key = keyOf(h);
    if (waiting.includes(key)) return Promise.resolve();
    setWaiting((l) => [...l, key]);
    titles.current.set(key, h.title);
    setBatch((b) => (waiting.length ? { ...b, total: b.total + 1 } : { total: 1, done: 0, failed: 0 })); // 줄이 비어 있었으면 새로 센다
    const job = chain.current.then(() => (cancelled.current.delete(key) ? undefined : run(h, versionId, site)));
    chain.current = job;
    return job;
  };
  // 아직 차례가 안 온 것만 뺄 수 있다 (이미 받는 중인 파일을 멈추는 명령은 Rust에 없다)
  const cancelQueued = (key: string) => {
    cancelled.current.add(key);
    setWaiting((l) => l.filter((x) => x !== key));
    setBatch((b) => ({ ...b, total: Math.max(b.done, b.total - 1) }));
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
  useFileDrop(active && listed, onDrop);

  // 뒤로: 상세 → 목록 → 인스턴스 화면
  usePageBack(active, page, () => (chosen ? setChosen(null) : onClose()));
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
  const kinds = useMemo<FindKind[]>(() => kindList ?? KINDS.filter((k) => marketOk(inst, k)), [inst, kindList]);

  const queue = waiting.length > 0 && (
    <div className="fm-queue" role="status">
      <span>
        {titles.current.get(waiting[0]) ?? waiting[0]} 받는 중 · {batch.done}/{batch.total} 완료{batch.failed ? `, 실패 ${batch.failed}` : ''}
      </span>
      {waiting.slice(1).map((key) => (
        <span key={key} className="fm-queue-row">
          <small>{titles.current.get(key) ?? key} · 기다리는 중</small>
          <button type="button" className="link-button" aria-label={`${titles.current.get(key) ?? key} 받기 취소`} onClick={() => cancelQueued(key)}>
            취소
          </button>
        </span>
      ))}
    </div>
  );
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
          content={{ id, kind, name: inst.name, mc: inst.mcVersion, fit, have: has(chosen), state: stateOf(chosen), install: (v) => install(chosen, v), problem, page }}
        />
      )}
      {picker && <VersionPickDialog<ModVersion> key={keyOf(picker)} hit={picker} verb="받기" load={pickLoad} onPick={(s, v) => install(picker, v.id, s)} onClose={() => setPicker(null)} />}
      <section className={`page fp${side ? '' : ' wide'}`} data-page={page} hidden={!active || Boolean(chosen)} ref={root}>
        {side && (
          <aside className="fs" aria-label="받을 것 고르기" onAnimationEnd={settleChild}>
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
                    {wordOf(inst, k).noun}
                  </button>
                ))}
              </div>
            )}
            <FilterHead count={filterCount} onReset={() => setCats(NO_CATS)} />
            <div className="fs-scroll">
              <RadioGroup<Source>
                title="받을 곳"
                name="content-source"
                value={worlds ? 'curseforge' : source === 'curseforge' && !cfReady ? 'all' : source}
                options={[
                  { id: 'all', label: '모두' },
                  { id: 'modrinth', label: 'Modrinth', off: worlds, icon: <ProviderIcon provider="modrinth" /> },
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
            source={worlds ? 'curseforge' : !cfReady ? 'modrinth' : source}
          />
          <FindResults
            find={find}
            grid={grid}
            onOpen={(h) => choose(h)}
            onVersions={(h) => choose(h, 'versions')}
            onGet={(h) => (h.alt ? setPicker(h) : install(h))}
            get={(h) => {
              const state = stateOf(h);
              return { label: state || (got.has(keyOf(h)) ? '넣었어요' : has(h) ? '이미 있어요' : '받기'), title: `${fit}에 맞는 ${h.alt ? '버전을 Modrinth·CurseForge 중에서 골라' : '가장 새 정식 버전을'} 받아요${kind === 'mods' ? '. 꼭 필요한 모드도 같이 받아요' : ''}`, disabled: state !== '', busy: state !== '', done: !state && has(h) };
            }}
            info={(h) => (h.updated ? `${ago(h.updated)} 업데이트` : '')}
            noneTitle={`맞는 ${josa(w.noun, '이/가')} 없어요`}
            onClear={query || filterCount ? () => (setQuery(''), setCats(NO_CATS)) : undefined}
          />
          {/* 받기 줄과 실패 안내는 목록 아래에 둔다: 위에 끼우면 누르려던 [받기]가 밀려난다 */}
          {(queue || problem) && (
            <div className="fm-dock">
              {queue}
              {problem}
            </div>
          )}
        </div>
      </section>
    </>
  );
}
