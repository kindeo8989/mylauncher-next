// 홈 = 지금 고른 인스턴스의 화면. 늘 위에 인스턴스 머리(이름·버전·플레이)가 있다.
// 개요는 스크롤 한 장: 사진 + 이름 + 정보 줄 + 큰 플레이 → 안내 → 콘텐츠 카드 → 서버 소식/모드팩 → 스크린샷.
// 카드의 [관리]는 같은 화면 안에서 그 칸을 연다 (머리 아래에 내용). 다른 화면에서 열 때는 playFlow.openInstanceManage → mylauncher:home-tab.
import { memo, useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { listen } from '@tauri-apps/api/event';
import HeroSlides from '../components/HeroSlides';
import UpdatePill from '../components/UpdatePill';
import NewsPanel from '../components/NewsPanel';
import PlayButton, { type PlayMenuItem } from '../components/PlayButton';
import { NetPill, ServerPill } from '../components/HomePills';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { getPlayView, subscribePlay } from '../lib/playStore';
import { getMods, subscribeMods } from '../lib/modsStore';
import { instanceChanged, openNewInstance } from '../lib/playFlow';
import type { ContentMode } from './instances/ContentView';
import { PROVIDER_LABEL, loaderLabel, type InstModsResult, type InstPacksResult, type InstShot, type InstShotsResult, type InstWorldsResult, type Instance, type ListResult, type PackState } from './instances/types';
import { AskDialog, InstIcon, type Ask } from './instances/parts';
import { InstanceTabBody, TABS, fixedVersion, type ManageTab } from './instances/InstanceTabs';
import InstanceSettings from './instances/InstanceSettings';

// 지금 고른 인스턴스 (목록이나 선택이 바뀌면 다시 읽는다)
function useCurrentInstance() {
  const [inst, setInst] = useState<Instance | null>(null);
  const reload = useCallback(async () => {
    if (!inTauri) return;
    try {
      const r = await invoke<ListResult>('instances_list');
      if (r.ok) setInst(r.instances?.find((i) => i.id === r.active) ?? null);
    } catch {
      // 못 읽으면 예전 것을 그대로 둔다
    }
  }, []);
  useEffect(() => {
    reload();
    window.addEventListener('mylauncher:instance', reload);
    window.addEventListener('mylauncher:instances', reload);
    return () => {
      window.removeEventListener('mylauncher:instance', reload);
      window.removeEventListener('mylauncher:instances', reload);
    };
  }, [reload]);
  return { inst, reload };
}

// 모드팩을 받는 동안에는 파일을 바꾸는 버튼을 막는다 (게임이 켜져 있을 때는 Rust가 거부한다)
function usePacksBusy() {
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!inTauri) return;
    const stop = listen<PackState>('packs:state', (e) => setBusy(e.payload.state === 'running'));
    return () => {
      stop.then((f) => f());
    };
  }, []);
  return busy;
}

type Kind = 'mods' | 'resourcepacks' | 'shaderpacks' | 'worlds';
const KINDS: { id: Kind; label: string; icon: string; unit: string }[] = [
  { id: 'mods', label: '모드', icon: '', unit: '개' },
  { id: 'resourcepacks', label: '리소스 팩', icon: '', unit: '개' },
  { id: 'shaderpacks', label: '셰이더 팩', icon: '', unit: '개' },
  { id: 'worlds', label: '월드', icon: '', unit: '개' },
];
const CONTENT_TABS: ManageTab[] = ['mods', 'resourcepacks', 'shaderpacks', 'worlds', 'shots'];
const SUB_TABS: ManageTab[] = [...CONTENT_TABS, 'settings']; // 칸 줄: 콘텐츠 + 설정
const SETTING_TABS: ManageTab[] = ['settings', 'version'];

// 이 인스턴스의 모드·팩·월드 개수와 최근 스크린샷 (개요의 카드·사진 줄)
function useCounts(inst: Instance, active: boolean) {
  const [counts, setCounts] = useState<Partial<Record<Kind, { total: number; on: number; faces: { letter: string; icon: string | null }[] }>>>({});
  const [shots, setShots] = useState<InstShot[] | null>(null);
  useEffect(() => {
    if (!active || !inTauri) return;
    let stale = false;
    const id = inst.id;
    const put = (k: Kind, list: { name?: string | null; file?: string; enabled?: boolean; icon?: string | null }[] | undefined) =>
      !stale &&
      setCounts((c) => ({
        ...c,
        [k]: {
          total: list?.length ?? 0,
          on: list?.filter((x) => x.enabled !== false).length ?? 0,
          // 홈 카드의 작은 그림: 모드 아이콘이 있으면 그 그림, 없으면 이름 첫 글자
          faces: (list ?? []).slice(0, 6).map((x) => ({ letter: (x.name || x.file || '').trim().charAt(0).toUpperCase(), icon: x.icon ?? null })),
        },
      }));
    setCounts({});
    setShots(null);
    invoke<InstModsResult>('inst_mods_list', { id }).then((r) => put('mods', r.mods), () => {});
    invoke<InstPacksResult>('inst_packs_list', { id, kind: 'resourcepacks' }).then((r) => put('resourcepacks', r.packs), () => {});
    invoke<InstPacksResult>('inst_packs_list', { id, kind: 'shaderpacks' }).then((r) => put('shaderpacks', r.packs), () => {});
    invoke<InstWorldsResult>('inst_worlds_list', { id }).then((r) => put('worlds', r.worlds), () => {});
    invoke<InstShotsResult>('inst_shots_list', { id }).then((r) => !stale && setShots(r.shots ?? []), () => {});
    return () => {
      stale = true;
    };
  }, [inst.id, active]);
  return { counts, shots };
}

// 스크린샷 미리보기 한 장 (보일 때 받아 온다)
function ShotThumb({ id, shot }: { id: string; shot: InstShot }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    invoke<string | null>('inst_shots_thumb', { id, name: shot.name })
      .then((d) => alive && typeof d === 'string' && d.startsWith('data:image/jpeg;base64,') && setUrl(d))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [id, shot.name]);
  return (
    <button type="button" className="ihome-shot" title="눌러서 사진 앱으로 크게 보기" onClick={() => invoke('inst_shots_open', { id, name: shot.name })}>
      {url && <img src={url} alt="" />}
    </button>
  );
}

// 인스턴스 머리: 아이콘 · 이름(› 지금 칸) · 버전 · 플레이. 모든 인스턴스 화면에서 같은 자리.
function InstanceHeader({ inst, here, onHome, menu, hidden = false }: { inst: Instance; here: string; onHome: () => void; menu: PlayMenuItem[]; hidden?: boolean }) {
  // hidden: 개요 맨 위에서는 보이지 않으니 키보드로도 잡히지 않게 (inert)
  return (
    <header className="ihead" inert={hidden}>
      <InstIcon icon={inst.icon} server={Boolean(inst.managed)} name={inst.name} />
      <div className="ihead-crumb">
        {here ? (
          <>
            <button type="button" className="ihead-name link" onClick={onHome} title="개요로">
              {inst.name}
            </button>
            <span className="icon ihead-sep" aria-hidden="true">
              {''}
            </span>
            <span className="ihead-here">{here}</span>
          </>
        ) : (
          <span className="ihead-name">{inst.name}</span>
        )}
      </div>
      <span className="ichip">{inst.mcVersion}</span>
      <span className="ichip">{inst.loader === 'vanilla' ? '바닐라' : `${loaderLabel(inst.loader)} ${inst.loaderVersion}`}</span>
      <span className="ihead-space"></span>
      <PlayButton items={menu} />
    </header>
  );
}

// 사진 칸 안쪽(슬라이드·알약). 사진 슬라이드는 처음 한 번만 그린다.
const HeroPhoto = memo(function HeroPhoto() {
  return <HeroSlides />;
});

export default function HomePage({ active }: { active: boolean }) {
  const { inst, reload } = useCurrentInstance();
  const busy = usePacksBusy();
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const modResult = useSyncExternalStore(subscribeMods, getMods).result;
  // RPG 서버에서 받아야 할 서버 모드 수 (홈 모드 카드에 '0'이 아니라 이 수를 보인다)
  const serverPending = modResult && modResult.ok && !modResult.unmanaged ? modResult.required.filter((m) => m.status !== 'installed').length + modResult.optional.filter((m) => m.pending === 'download').length : 0;
  const { showPage } = useApp();
  const [tab, setTab] = useState<ManageTab>('overview');
  const [mode, setMode] = useState<ContentMode>('installed'); // 콘텐츠 칸을 '설치됨'으로 열지 '받기'로 열지
  const [openSeq, setOpenSeq] = useState(0); // 밖에서 다시 열 때마다 칸을 새로 시작한다
  const openTab = (t: ManageTab, m: ContentMode = 'installed') => {
    setTab(t);
    setMode(m);
    setOpenSeq((n) => n + 1);
  };
  const [ask, setAsk] = useState<Ask | null>(null);
  const [note, setNote] = useState('');
  const [scrolled, setScrolled] = useState(false);
  const page = useRef<HTMLElement>(null);
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));

  // 다른 화면이 칸을 열어 달라고 보낸다 (모든 인스턴스의 "관리", 설정 화면의 "인스턴스 설정 열기" 등)
  useEffect(() => {
    // detail: 'mods' 같은 칸 이름, 또는 'mods:market'처럼 받기로 열기
    const onTab = (e: Event) => {
      const [t, m] = String((e as CustomEvent<string>).detail).split(':');
      setTab(t as ManageTab);
      setMode(m === 'market' ? 'market' : 'installed');
      setOpenSeq((n) => n + 1);
      page.current?.scrollTo({ top: 0 }); // 같은 칸을 다시 열어도 맨 위부터
      setScrolled(false); // 맨 위로 왔으니 위에 붙는 머리도 숨긴다 (이미 맨 위면 스크롤 신호가 오지 않는다)
    };
    window.addEventListener('mylauncher:home-tab', onTab);
    return () => window.removeEventListener('mylauncher:home-tab', onTab);
  }, []);
  useEffect(() => {
    setNote('');
    page.current?.scrollTo({ top: 0 });
    setScrolled(false);
  }, [inst?.id, tab]);

  const tabs = inst ? TABS.filter((t) => t.id !== 'version' || !fixedVersion(inst)) : [];
  const shown: ManageTab = tabs.some((t) => t.id === tab) ? tab : 'overview';
  const { counts, shots } = useCounts(inst ?? ({ id: '' } as Instance), active && Boolean(inst) && shown === 'overview');

  const changed = (r: ListResult) => {
    if (!r.ok) return setNote(r.error ?? '바꾸지 못했어요.');
    window.dispatchEvent(new Event('mylauncher:instances'));
    instanceChanged();
  };
  const rename = async (i: Instance) => {
    const name = await askUser({ title: '이름 바꾸기', text: '', okLabel: '바꾸기', input: i.name });
    if (name && name.trim()) changed(await invoke<ListResult>('instance_rename', { id: i.id, name }));
  };
  const remove = async (i: Instance) => {
    const ok = await askUser({ title: `'${i.name}' 인스턴스를 지울까요?`, text: '인스턴스 폴더를 월드·모드·스크린샷과 함께 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.', okLabel: '휴지통으로 보내기', danger: true });
    if (ok === null) return;
    const r = await invoke<ListResult>('instance_delete', { id: i.id });
    changed(r);
    if (r.ok) setTab('overview');
  };

  if (!inst)
    return (
      <section className="page ihome" data-page="home" hidden={!active} ref={page}>
        <div className="ihome-empty versions">인스턴스를 불러오는 중…</div>
      </section>
    );

  // 플레이 옆 메뉴에는 플레이와 가까운 일만 (설정·이름·지우기는 '설정' 칸에)
  const menu: PlayMenuItem[] = [{ label: '인스턴스 폴더 열기', icon: '', onClick: () => invoke('instance_open_folder', { id: inst.id }) }];
  const vanilla = inst.loader === 'vanilla';
  const source = inst.source && inst.source.provider !== 'file' ? `${PROVIDER_LABEL[inst.source.provider] ?? inst.source.provider} ${inst.source.versionName}` : '';
  const label = TABS.find((t) => t.id === shown)?.label ?? '';
  // 칸 줄 (콘텐츠 칸과 설정 칸에 같이)
  const subTabs = (
    <nav className="isubtabs" aria-label={`${inst.name} 메뉴`}>
      {tabs
        .filter((t) => SUB_TABS.includes(t.id) && !(t.id === 'mods' && vanilla))
        .map((t) => {
          const on = shown === t.id || (t.id === 'settings' && shown === 'version');
          return (
            <button key={t.id} type="button" className={on ? 'active' : ''} aria-current={on ? 'page' : undefined} onClick={() => openTab(t.id)}>
              {t.label}
            </button>
          );
        })}
    </nav>
  );

  // ---- 개요가 아닌 칸: 머리 + 칸 줄 + 내용 ----
  if (shown !== 'overview') {
    const isSettings = SETTING_TABS.includes(shown);
    if (isSettings)
      return (
        <section className="page ihome ihome-sub" data-page="home" hidden={!active} ref={page}>
          <InstanceHeader inst={inst} here="설정" onHome={() => setTab('overview')} menu={menu} />
          {subTabs}
          {note && (
            <p className="versions bad isub-note" role="status">
              {note}
            </p>
          )}
          <div key={openSeq} className="isub-body">
            <InstanceSettings inst={inst} start={shown} busy={busy} askUser={askUser} onChanged={(r) => (changed(r), reload())} onRename={() => rename(inst)} onRemove={() => remove(inst)} />
          </div>
          <AskDialog ask={ask} onDone={() => setAsk(null)} />
        </section>
      );
    return (
      <section className="page ihome ihome-sub" data-page="home" hidden={!active} ref={page}>
        <InstanceHeader inst={inst} here={label} onHome={() => setTab('overview')} menu={menu} />
        {subTabs}
        {note && (
          <p className="versions bad isub-note" role="status">
            {note}
          </p>
        )}
        <div key={openSeq} className={`isub-body${shown === 'mods' && inst.managed ? ' fill' : ''}`}>
          <InstanceTabBody inst={inst} tab={shown} mode={mode} active={active} busy={busy} askUser={askUser} onChanged={(r) => (changed(r), reload())} />
        </div>
        <AskDialog ask={ask} onDone={() => setAsk(null)} />
      </section>
    );
  }

  // ---- 개요: 스크롤 한 장 ----
  const card = (k: (typeof KINDS)[number]) => {
    const c = counts[k.id];
    const off = k.id === 'mods' && vanilla;
    const canGet = !(k.id === 'mods' && (inst.managed || off)) && k.id !== 'worlds';
    const pendingHere = k.id === 'mods' && inst.managed ? serverPending : 0;
    // 아직 하나도 안 받았으면 큰 숫자를 '받을 모드 수'로 (0 옆에 36이 나오지 않게)
    const notYet = pendingHere > 0 && (c?.total ?? 0) === 0;
    const sub = notYet ? '아직 안 받음 · 플레이하면 받아요' : pendingHere ? `${pendingHere}개 새로 받을 것 · 플레이하면 받아요` : k.id === 'worlds' ? '저장된 세계' : c && c.total ? `${c.on}개 켜짐` : '아직 없어요';
    return (
      <div key={k.id} className={`card icard${off ? ' off' : ''}`}>
        <div className="icard-top">
          <span className="icon" aria-hidden="true">
            {k.icon}
          </span>
          <h3>{k.label}</h3>
        </div>
        {off ? (
          <p className="versions">바닐라에는 모드를 넣을 수 없어요. 버전에서 모드 로더를 고르면 돼요.</p>
        ) : (
          <>
            <div className="icard-num">
              {c ? (notYet ? pendingHere : c.total) : '…'}
              <small>{c ? sub : ''}</small>
            </div>
            <div className="icard-faces" aria-hidden="true">
              {(c?.faces ?? []).map((f, i) => (
                <span key={i}>{f.icon ? <img src={f.icon} alt="" /> : f.letter}</span>
              ))}
            </div>
          </>
        )}
        <div className="icard-acts">
          {off ? (
            <button type="button" className="outline-button" onClick={() => setTab('version')}>
              모드 로더 고르기
            </button>
          ) : (
            <>
              <button type="button" className="outline-button" onClick={() => openTab(k.id)}>
                관리
              </button>
              {canGet && (
                <button type="button" className="outline-button" onClick={() => openTab(k.id, 'market')}>
                  <span className="icon" aria-hidden="true">
                    {''}
                  </span>
                  받기
                </button>
              )}
            </>
          )}
        </div>
      </div>
    );
  };

  return (
    <section className={`page ihome${scrolled ? ' scrolled' : ''}`} data-page="home" hidden={!active} ref={page} onScroll={(e) => setScrolled(e.currentTarget.scrollTop > (e.currentTarget.querySelector<HTMLElement>('.ihero')?.offsetHeight ?? 400) - 200)}>
      <InstanceHeader inst={inst} here="" onHome={() => {}} menu={menu} hidden={!scrolled} />
      <div className="ihero">
        <div className="ihero-photo">
          <HeroPhoto />
        </div>
        <div className="ihero-icons">
          <button type="button" className="glass" title="인스턴스 폴더 열기" aria-label="인스턴스 폴더 열기" onClick={() => invoke('instance_open_folder', { id: inst.id })}>
            <span className="icon" aria-hidden="true">
              {''}
            </span>
          </button>
          <button type="button" className="glass" title="인스턴스 설정" aria-label="인스턴스 설정" onClick={() => openTab('settings')}>
            <span className="icon" aria-hidden="true">
              {''}
            </span>
          </button>
        </div>
        <div className="ihero-who">
          <div className="ihero-pills">
            {inst.managed && <ServerPill />}
            <NetPill />
            <UpdatePill />
          </div>
          <h1 data-info="title">{inst.name}</h1>
          <dl className="ihero-facts">
            <div>
              <dt>버전</dt>
              <dd>마인크래프트 {inst.mcVersion}</dd>
            </div>
            <div>
              <dt>모드 로더</dt>
              <dd>{vanilla ? '없음 (바닐라)' : `${loaderLabel(inst.loader)} ${inst.loaderVersion}`}</dd>
            </div>
            {source && (
              <div>
                <dt>모드팩</dt>
                <dd>{source}</dd>
              </div>
            )}
            {inst.managed && (
              <div>
                <dt>모드</dt>
                <dd>서버가 맞춰 줘요</dd>
              </div>
            )}
          </dl>
        </div>
        <div className="ihero-play">
          <PlayButton big items={menu} />
          {view && view.step !== 'play' && !view.busy ? (
            // 플레이까지 남은 차례: 로그인 → 받기 → 플레이 (큰 버튼은 지금 차례 하나만 말한다)
            <>
              <ol className="ihero-steps" aria-label="플레이까지 남은 차례">
                {(
                  [
                    ['login', '로그인'],
                    ['download', '받기'],
                    ['play', '플레이'],
                  ] as const
                ).map(([id, text], i) => {
                  const cur = ['login', 'download', 'play'].indexOf(view.step);
                  const state = i < cur ? 'done' : i === cur ? 'now' : 'todo';
                  return (
                    <li key={id} className={state} aria-current={state === 'now' ? 'step' : undefined}>
                      <span className="icon" aria-hidden="true">
                        {state === 'done' ? '' : String(i + 1)}
                      </span>
                      {text}
                    </li>
                  );
                })}
              </ol>
              <p className="ihero-status" aria-live="polite">
                {view.sub}
              </p>
            </>
          ) : (
            <p className="ihero-status" aria-live="polite">
              {view?.busy && !view.playing ? '' : (view?.title ?? '')}
              {view?.errorLink && (
                <button type="button" className="link-button" onClick={() => showPage('log')}>
                  로그 보기
                </button>
              )}
            </p>
          )}
        </div>
      </div>

      {inst.managed && view?.update === 'new' && !view.fresh && (
        <div className="isect">
          <div className="inotice">
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <span>서버 모드{serverPending ? ` ${serverPending}개가` : '가'} 새로 나왔어요. 다음에 플레이할 때 자동으로 받아요.</span>
            <span className="ihead-space"></span>
            <button type="button" className="outline-button" onClick={() => setTab('mods')}>
              무엇이 바뀌나요
            </button>
          </div>
        </div>
      )}
      {view?.packUpdate && !inst.managed && (
        <div className="isect">
          <div className="inotice">
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <span>모드팩 새 버전 {view.packUpdate}이(가) 나왔어요.</span>
            <span className="ihead-space"></span>
            <button type="button" className="outline-button" onClick={() => openNewInstance('list')}>
              업데이트하러 가기
            </button>
          </div>
        </div>
      )}
      {note && (
        <div className="isect">
          <p className="versions bad" role="status">
            {note}
          </p>
        </div>
      )}

      <div className="isect">
        <div className="isect-head">
          <h2>콘텐츠</h2>
        </div>
        <div className="icards">{KINDS.map(card)}</div>
      </div>

      {inst.managed && (
        <div className="isect">
          <NewsPanel />
        </div>
      )}

      <div className="isect">
        <div className="isect-head">
          <h2>스크린샷</h2>
          <span className="ihead-space"></span>
          {shots && shots.length > 0 && (
            <button type="button" className="link-button" onClick={() => setTab('shots')}>
              모두 보기 ({shots.length}장)
            </button>
          )}
          <button type="button" className="link-button" onClick={() => invoke('inst_shots_open_folder', { id: inst.id })}>
            폴더 열기
          </button>
        </div>
        {shots === null ? (
          <p className="versions">불러오는 중…</p>
        ) : shots.length ? (
          <div className="ihome-shots">
            {shots.slice(0, 4).map((s) => (
              <ShotThumb key={s.name} id={inst.id} shot={s} />
            ))}
          </div>
        ) : (
          <div className="card ihome-none">
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <span className="versions">게임에서 F2를 누르면 스크린샷이 여기에 모여요.</span>
          </div>
        )}
      </div>
      <AskDialog ask={ask} onDone={() => setAsk(null)} />
    </section>
  );
}
