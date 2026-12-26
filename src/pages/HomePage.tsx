// 홈 = 사진 무대: 고른 인스턴스의 사진이 화면을 가득 채우고, 이름·플레이와 아래 선반(인스턴스 카드)만 얹힌다.
// 선반에서 고르면 사진·이름이 바뀐다 (←→). 맨 앞은 card-duel 칸(브라우저 카드 게임), 인스턴스는 RPG 서버까지 모두 최근에 한 순서. 오른쪽 위에는 접을 수 있는 소식 판.
import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import NetImg from '../components/NetImg';
import { useApp } from '../app/AppContext';
import FeaturedPackCard from '../components/FeaturedPackCard';
import HeroSlides from '../components/HeroSlides';
import HomeBackdrop from '../components/HomeBackdrop';
import HomeParticles from '../components/HomeParticles';
import SeasonDeco from '../components/SeasonDeco';
import PhotoFade from '../components/PhotoFade';
import { usePresence } from '../lib/usePresence';
import UpdatePill from '../components/UpdatePill';
import PlayButton, { type PlayMenuItem } from '../components/PlayButton';
import { NetPill } from '../components/HomePills';
import { CardsIco, G, Ico } from '../components/Ico';
import { CARD_DUEL_NAME, openCardDuel } from '../lib/cardDuel';
import { reducedMotion } from '../lib/spring';
import { invoke } from '../lib/tauri';
import { getPlayView, subscribePlay } from '../lib/play/playStore';
import { getPackTask, subscribePackTask } from '../lib/instances/packTaskStore';
import { useWaitingPack } from '../lib/instances/packWaiting';
import { getServer, subscribeServer } from '../lib/statusStores';
import { getSettingsData, getSettingsNow, subscribeSettings } from '../lib/settings/settingsStore';
import { loadModList } from '../lib/mods/modsStore';
import { holdPlay, openInstanceManage, openLogs, playInstance, selectInstance } from '../lib/play/playFlow';
import { ago, playTime, reloadInstances, useInstances } from '../lib/instances/instancesStore';
import { usePhoto } from '../lib/instances/photos';
import { pickBackground } from '../lib/settings/background';
import { useTimeLook } from '../lib/settings/timeStore';
import { useBackgrounds } from '../lib/settings/backgroundStore';
import InstArt from '../components/InstArt';
import EmptyHome from './EmptyHome';
import { kindLabel, markRead, openNews, relevant, useNewsFeed, type NewsItem } from '../lib/news/newsFeed';
import { useWorlds, worldMenu } from '../lib/instances/worlds';
import { byRecent } from '../lib/order';
import { showToast } from '../lib/toast';
import { topDialog } from '../lib/ui';
import { loaderLabel, type Instance } from './instances/types';

// 버전 · 접속자 · 최근에 한 날 · 모두 한 시간 (홈과 인스턴스 머리가 같이 쓴다)
export function StatusLine({ inst }: { inst: Instance }) {
  const { status } = useSyncExternalStore(subscribeServer, getServer);
  const version = `${inst.mcVersion}${inst.loader === 'vanilla' ? '' : ` · ${loaderLabel(inst.loader)}`}`;
  const parts = [version, inst.lastPlayed ? `${ago(inst.lastPlayed)} 플레이` : '아직 안 해 봤어요', playTime(inst.playSeconds)].filter(Boolean);
  const names = (status?.sample ?? []).map((p) => p.name).join(', ');
  return (
    <>
      {inst.managed && (
        <span className="st-server" title={names ? `접속 중: ${names}` : undefined}>
          <span className={`st-dot${status ? (status.online ? ' on' : ' off') : ''}`} aria-hidden="true"></span>
          {!status ? '서버 확인 중…' : !status.online ? '서버가 꺼져 있어요' : status.players != null ? `접속자 ${status.players}명` : '서버 켜짐'}
        </span>
      )}
      {parts.map((p) => (
        <span key={p}>{p}</span>
      ))}
    </>
  );
}

// ---- 소식 판: 종류마다 가장 새 것 하나씩 (전체 공지는 크게, 나머지는 한 줄). RPG 패치노트는 RPG 서버가 있는 사람에게만 ----
const OPEN_KEY = 'homeNewsOpen';
const DUEL_ID = '\u0000card-duel'; // ←→ 고르기에서 card-duel 칸을 가리키는 표 (인스턴스 id와 겹치지 않게)
function NewsBox({ server }: { server: boolean }) {
  const feed = useNewsFeed();
  const loading = feed.loading;
  const items = relevant(feed.items, server);
  const [open, setOpenState] = useState(() => localStorage.getItem(OPEN_KEY) !== 'off');
  const setOpen = (on: boolean) => {
    setOpenState(on);
    localStorage.setItem(OPEN_KEY, on ? 'on' : 'off');
  };
  const unread = items.filter((i) => !i.read).length;
  const box = useRef<HTMLElement>(null);
  const pres = usePresence(open, box); // 접을 때 사라지는 움직임이 끝난 뒤 알약으로 바뀐다
  if (pres.hidden)
    return (
      <button type="button" className="np-pill" onClick={() => setOpen(true)}>
        <Ico g={G.bell} />
        소식{unread > 0 && ` ${unread}`}
        {unread > 0 && <span className="un" aria-hidden="true"></span>}
      </button>
    );
  // 모드팩 소식은 소식 화면에 없다: 그 인스턴스의 "바뀐 점"을 연다 (여러 버전이 한 장에 있으므로 그 모드팩 것은 모두 읽은 것으로)
  const openItem = async (i: NewsItem) => {
    if (i.kind !== 'pack' || !i.instId) return openNews({ id: i.id });
    markRead(items.filter((x) => x.kind === 'pack' && x.instId === i.instId).map((x) => x.id));
    const err = await openInstanceManage(i.instId, 'changes');
    if (err) showToast(err, true);
  };
  const first = (k: NewsItem['kind']) => items.find((i) => i.kind === k);
  const big = first('notice') ?? items[0];
  const rows = [first('server'), first('launcher'), ...(server ? [] : [first('pack')])].filter((i): i is NewsItem => Boolean(i && i !== big));
  return (
    <aside ref={box} className={`np m-drop${pres.closing ? ' closing' : ''}`} aria-label="소식">
      <header>
        <h2>소식</h2>
        <button type="button" onClick={() => openNews()}>
          모두 보기
        </button>
        <button type="button" onClick={() => setOpen(false)}>
          접기
        </button>
      </header>
      {big ? (
        <button type="button" className="np-big" onClick={() => void openItem(big)}>
          <NetImg src={big.image ?? 'images/home/6.webp'} fallback={<img src="images/home/6.webp" alt="" draggable={false} />} alt="" draggable={false} />
          <span>
            <small>
              {kindLabel(big.kind)} · {big.label}
              {!big.read && <span className="un" role="img" aria-label="안 읽음"></span>}
            </small>
            <strong>{big.title}</strong>
          </span>
        </button>
      ) : (
        <p className="np-empty">{loading ? '불러오는 중…' : '지금은 소식이 없어요.'}</p>
      )}
      {rows.map((i, n) => (
        <button key={i.id} type="button" className="np-row m-stagger" style={{ '--i': n + 1 } as CSSProperties} onClick={() => void openItem(i)}>
          <small>{kindLabel(i.kind)}</small>
          <span>{i.title}</span>
          {!i.read && <span className="un" role="img" aria-label="안 읽음"></span>}
        </button>
      ))}
    </aside>
  );
}

// early: 처음 설정 화면이 사라지는 동안 배경 사진만 먼저 보인다 (글자는 아직 없다: 설정 화면에 비치지 않게)
export default function HomePage({ active, early = false }: { active: boolean; early?: boolean }) {
  const { list, active: activeId, loaded } = useInstances();
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const pack = useSyncExternalStore(subscribePackTask, getPackTask); // 모드팩 설치 중이면 무엇을 설치하는지 적는다
  const meta = useSyncExternalStore(subscribeSettings, getSettingsData);
  const { showPage } = useApp();
  // 화살표로 빠르게 넘길 때: 화면은 바로 바꾸고, 실제로 고르는 일은 잠깐 멈췄을 때 한 번만 한다
  const [preview, setPreview] = useState<string | null>(null);
  const wanted = useRef<string | null>(null);
  const timer = useRef(0);
  const shelf = useRef<HTMLDivElement>(null);
  const [arrows, setArrows] = useState({ l: false, r: false });

  // RPG 서버도 고정하지 않고 모두 최근 순서 (하거나 만든 때. 인스턴스 화면의 "최근 순"과 같다). 선반 맨 앞은 늘 card-duel 칸
  const order = [...list].sort(byRecent);
  // card-duel 칸을 고른 동안 (인스턴스가 아니라서 Rust의 "고른 인스턴스"는 바꾸지 않고 홈 화면에서만 기억한다)
  const [duel, setDuel] = useState(false);
  const inst = order.find((i) => i.id === (preview ?? activeId)) ?? order.find((i) => i.id === activeId) ?? order[0] ?? null;
  const photo = usePhoto(inst, true);
  // RPG 서버 인스턴스를 고른 동안에는 마지막 일반 사진을 아래에 그대로 둔다 (다시 돌아올 때 교차 흐림이 되도록)
  const lastPhoto = useRef<string | undefined>(undefined);
  if (inst && !inst.managed && photo) lastPhoto.current = photo;
  const shown = inst?.managed ? lastPhoto.current : photo;
  const hasServer = list.some((i) => i.managed);
  // 직접 고른 배경이 있으면 위에 얹는다 (인스턴스 것 > 시간대 것 > 전체 설정 것 > 지금 방식)
  const backgrounds = useBackgrounds();
  const settings = useSyncExternalStore(subscribeSettings, getSettingsNow);
  const time = useTimeLook(); // 시간대별 분위기가 켜져 있으면 지금 시간대의 배경
  const custom = pickBackground(backgrounds, inst?.background, settings?.homeBg, time.bg);
  const worlds = useWorlds(inst && !preview ? inst : null, active);
  const waiting = useWaitingPack(activeId); // 다른 모드팩을 받는 중이라 고른 인스턴스를 못 켜는지

  const choose = useCallback(
    (id: string, delay = 0) => {
      setDuel(false);
      if (id === (wanted.current ?? activeId)) return;
      if (wanted.current === null) holdPlay(true);
      wanted.current = id;
      setPreview(id);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(async () => {
        const err = await selectInstance(id);
        await reloadInstances(); // 고른 것이 목록에 반영된 뒤에 미리보기를 끝낸다 (옛 사진이 깜빡이지 않게)
        if (wanted.current !== id) return; // 그 사이에 다른 것을 골랐다
        wanted.current = null;
        holdPlay(false);
        setPreview(null);
        if (err) showToast(err, true);
      }, delay);
    },
    [activeId],
  );

  const playNow = async (i: Instance) => {
    const err = await playInstance(i.id);
    if (err) showToast(err, true);
  };

  // 화살표: 한 화면쯤 넘긴다. 끝에 닿아도 마우스가 올라가 있는 동안은 자리를 지킨다(.off) — 바로 사라지면 연달아 누를 때 밑의 카드가 눌린다
  const page = (dir: 1 | -1) => shelf.current?.scrollBy({ left: dir * shelf.current.clientWidth * 0.8, behavior: reducedMotion() ? 'auto' : 'smooth' });
  // 선반: 앞뒤로 더 있으면 화살표
  const measure = useCallback(() => {
    const c = shelf.current;
    if (c) setArrows({ l: c.scrollLeft > 8, r: c.scrollLeft + c.clientWidth < c.scrollWidth - 8 });
  }, []);
  useEffect(() => {
    if (!active) return;
    measure();
    window.addEventListener('resize', measure);
    return () => window.removeEventListener('resize', measure);
  }, [active, list, measure]);
  useEffect(() => {
    if (active) shelf.current?.querySelector('.it.on')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    const t = window.setTimeout(measure, 300);
    return () => window.clearTimeout(t);
  }, [inst?.id, duel, active, measure]);

  // 홈에서 ←→: 선반 고르기 (글자 칸·메뉴·창이 열려 있을 때는 빼고)
  const keyRef = useRef<(e: KeyboardEvent) => void>(() => {});
  keyRef.current = (e) => {
    if (!active || e.altKey || e.ctrlKey || e.shiftKey || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
    if (topDialog() || document.querySelector('[aria-haspopup][aria-expanded="true"]') || (e.target as HTMLElement).closest('input, textarea, select, [role="menu"]')) return;
    const ids = [DUEL_ID, ...order.map((i) => i.id)]; // 맨 앞은 card-duel 칸
    const at = ids.indexOf(duel ? DUEL_ID : (inst?.id ?? ''));
    const next = ids[at + (e.key === 'ArrowRight' ? 1 : -1)];
    if (!next) return;
    e.preventDefault();
    const onShelf = (document.activeElement as HTMLElement | null)?.closest('.it');
    if (next === DUEL_ID) setDuel(true);
    else choose(next, 180);
    if (onShelf) setTimeout(() => shelf.current?.querySelector<HTMLElement>('.it.on > button')?.focus(), 0);
  };
  useEffect(() => {
    const on = (e: KeyboardEvent) => keyRef.current(e);
    document.addEventListener('keydown', on);
    return () => document.removeEventListener('keydown', on);
  }, []);

  // 켜자마자 Enter로 플레이할 수 있게 초점을 플레이에 둔다 (테두리는 보이지 않게). 처음 한 번만.
  const ready = Boolean(inst && view);
  useEffect(() => {
    if (ready && document.activeElement === document.body) document.getElementById('play-main')?.focus({ preventScroll: true, focusVisible: false } as FocusOptions);
  }, [ready]);

  if (!inst && loaded) return <EmptyHome active={active} early={early} />;
  if (!inst)
    return (
      <section className="page hm" data-page="home" hidden={!active}>
        <p className="hm-empty">인스턴스를 불러오는 중…</p>
      </section>
    );

  const copyAddress = async () => {
    const s = getServer().status?.address ?? meta?.info.server ?? '';
    const ok = s && (await window.launcher.copyText(s));
    showToast(ok ? `서버 주소를 복사했어요: ${s}` : '서버 주소를 복사하지 못했어요.', !ok);
  };
  const recheck = async () => {
    showToast('서버 모드를 다시 확인하고 있어요…');
    await loadModList(true);
  };
  const menu: PlayMenuItem[] = [
    ...worldMenu(inst, worlds),
    ...(inst.managed
      ? [
          { label: '서버 주소 복사', icon: G.copy, onClick: copyAddress },
          { label: '서버 모드 다시 확인', icon: G.refresh, onClick: recheck },
        ]
      : []),
    { label: '인스턴스 폴더 열기', icon: G.folder, onClick: () => invoke('instance_open_folder', { id: inst.id }) },
  ];
  const go = (tab: string) => openInstanceManage(inst.id, tab);
  // 플레이 아래 한 줄: 받는 중·게임 중·오류일 때만 말한다
  const line = !view || preview ? '' : waiting ? `'${waiting}' 받는 중이라 지금은 켤 수 없어요` : view.busy ? (pack ? `${pack.name} · ${pack.text}` : view.sub) : view.mark === 'error' || view.update === 'failed' ? view.title : '';

  return (
    <section className={`page hm${early ? ' early' : ''}`} data-page="home" hidden={!active && !early}>
      <div className="hm-bg" aria-hidden="true">
        {/* 두 겹을 계속 켜 두고 서로 흐려지게 바꾼다 (통째로 갈아 끼우면 어두운 바탕이 번쩍인다) */}
        {hasServer && (
          <div className={`hm-layer${inst.managed ? ' on' : ''}`}>
            <HeroSlides />
          </div>
        )}
        <div className={`hm-layer${inst.managed ? '' : ' on'}`}>
          <PhotoFade src={shown} />
        </div>
        {/* 직접 고른 배경이 다 덮으면 위의 두 겹은 CSS가 쉬게 한다 (02-home.css) */}
        <HomeBackdrop item={custom} active={active || early} />
      </div>
      <div className="hm-shade" aria-hidden="true"></div>
      <HomeParticles active={active} />
      <SeasonDeco />

      <div className="hm-who">
        <div className="hm-text">
          <div className="hm-pills">
            <NetPill />
            <UpdatePill />
          </div>
          {duel ? (
            <>
              <h1 key="h:duel" className="m-swap">{CARD_DUEL_NAME}</h1>
              <p key="s:duel" className="hm-status m-swap">
                <span>브라우저 카드 게임</span>
                <span>1~8인</span>
                <span>인터넷 필요</span>
              </p>
            </>
          ) : (
            <>
              <h1 key={`h:${inst.id}`} className="m-swap" title={inst.name}>{inst.name}</h1>
              <p key={`s:${inst.id}`} className="hm-status m-swap">
                <StatusLine inst={inst} />
              </p>
            </>
          )}
          {!duel && !preview && inst.managed && view?.update === 'new' && !view.fresh && !view.busy && (
            <button type="button" className="hm-new" onClick={() => go('mods')}>
              <Ico g={G.down} />
              새 서버 모드가 있어요
            </button>
          )}
          {!duel && !preview && !inst.managed && view?.packUpdate && (
            <button type="button" className="hm-new" onClick={() => go('version')}>
              <Ico g={G.down} />
              모드팩 {view.packUpdate} 버전이 나왔어요
            </button>
          )}
        </div>
        <div className="hm-acts">
          {duel ? (
            // card-duel: 관리·메뉴 없이 게임 창을 여는 버튼 하나 (플레이 버튼과 같은 모양)
            <div className="hm-play">
              <div className="play2 big">
                <button type="button" className="play2-main" id="play-main" onClick={() => void openCardDuel()}>
                  <Ico g={G.play} />
                  <span>게임 열기</span>
                </button>
              </div>
            </div>
          ) : (
          <>
          <button type="button" className="hm-g" title="이 인스턴스의 모드·월드·설정" onClick={() => go('overview')}>
            <Ico g={G.tune} />
            관리
          </button>
          <div className="hm-play" inert={preview !== null}>
            <PlayButton big items={menu} />
            <p className="hm-line" aria-live="polite">
              {line}
              {view?.errorLink && !preview && (
                <button type="button" className="link-button" onClick={() => openLogs(true)}>
                  로그 보기
                </button>
              )}
            </p>
          </div>
          </>
          )}
        </div>
      </div>

      <div className="hm-shelf">
        <div className="hm-rail">
          <button type="button" className={`hm-arr l${arrows.l ? '' : ' off'}`} tabIndex={-1} aria-hidden={!arrows.l} aria-label="앞쪽 인스턴스" onClick={() => page(-1)}>
            <Ico g={G.left} />
          </button>
          <div
            className={`hm-scr${arrows.l ? ' fade-l' : ''}${arrows.r ? ' fade-r' : ''}`}
            onTransitionEnd={measure}
            ref={shelf}
            role="listbox"
            aria-label="인스턴스 (화살표 ←→로 고르기)"
            onScroll={measure}
            onWheel={(e) => {
              if (shelf.current && !e.shiftKey) shelf.current.scrollLeft += e.deltaY;
            }}
          >
            <div className={`it duel${duel ? ' on' : ''}`}>
              <button type="button" role="option" aria-selected={duel} tabIndex={duel ? 0 : -1} onClick={() => setDuel(true)}>
                <span className="it-im it-all">
                  <CardsIco size={32} />
                </span>
                <span className="it-name">{CARD_DUEL_NAME}</span>
                <small>브라우저 카드 게임</small>
              </button>
              {!duel && (
                <button type="button" className="it-play" tabIndex={-1} title="바로 열기" aria-label={`${CARD_DUEL_NAME} 바로 열기`} onClick={() => void openCardDuel()}>
                  <Ico g={G.play} />
                </button>
              )}
            </div>
            {order.map((i) => {
              const on = !duel && i.id === inst.id;
              return (
                <div key={i.id} className={`it${on ? ' on' : ''}`}>
                  <button type="button" role="option" aria-selected={on} tabIndex={on ? 0 : -1} onClick={() => choose(i.id)} onDoubleClick={() => openInstanceManage(i.id, 'overview')}>
                    <span className="it-im">
                      <InstArt inst={i} fill />
                    </span>
                    <span className="it-name" title={i.name}>
                      {i.name}
                    </span>
                    <small>{i.lastPlayed ? ago(i.lastPlayed) : `${i.mcVersion}${i.loader === 'vanilla' ? '' : ` · ${loaderLabel(i.loader)}`}`}</small>
                  </button>
                  {!on && !view?.busy && (
                    <button type="button" className="it-play" tabIndex={-1} title="바로 플레이" aria-label={`${i.name} 바로 플레이`} onClick={() => playNow(i)}>
                      <Ico g={G.play} />
                    </button>
                  )}
                </div>
              );
            })}
          </div>
          <button type="button" className={`hm-arr r${arrows.r ? '' : ' off'}`} tabIndex={-1} aria-hidden={!arrows.r} aria-label="뒤쪽 인스턴스" onClick={() => page(1)}>
            <Ico g={G.right} />
          </button>
        </div>
        <div className="it">
          <button type="button" onClick={() => showPage('instances')}>
            <span className="it-im it-all">
              <Ico g={G.note} />
              {order.length}개
            </span>
            <span className="it-name">모두 보기</span>
            <small>찾기 · 새로 만들기</small>
          </button>
        </div>
      </div>
      <FeaturedPackCard />
      <NewsBox server={list.some((i) => i.managed)} />
    </section>
  );
}
