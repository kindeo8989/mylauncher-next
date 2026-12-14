// 홈 = 사진 무대: 고른 인스턴스의 사진이 화면을 가득 채우고, 이름·플레이와 아래 선반(인스턴스 카드)만 얹힌다.
// 선반에서 고르면 사진·이름이 바뀐다 (←→). RPG 서버는 늘 맨 앞, 나머지는 최근에 한 순서. 오른쪽 위에는 접을 수 있는 소식 판.
import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { useApp } from '../app/AppContext';
import HeroSlides from '../components/HeroSlides';
import HomeBackdrop from '../components/HomeBackdrop';
import PhotoFade from '../components/PhotoFade';
import { usePresence } from '../lib/usePresence';
import UpdatePill from '../components/UpdatePill';
import PlayButton, { type PlayMenuItem } from '../components/PlayButton';
import { NetPill } from '../components/HomePills';
import { G, Ico } from '../components/Ico';
import { invoke } from '../lib/tauri';
import { getPlayView, subscribePlay } from '../lib/play/playStore';
import { getPackTask, subscribePackTask } from '../lib/instances/packTaskStore';
import { getServer, subscribeServer } from '../lib/statusStores';
import { getSettingsData, getSettingsNow, subscribeSettings } from '../lib/settings/settingsStore';
import { loadModList } from '../lib/mods/modsStore';
import { holdPlay, openInstanceManage, openLogs, playInstance, selectInstance } from '../lib/play/playFlow';
import { ago, playTime, reloadInstances, useInstances } from '../lib/instances/instancesStore';
import { usePhoto } from '../lib/instances/photos';
import { pickBackground } from '../lib/settings/background';
import { useBackgrounds } from '../lib/settings/backgroundStore';
import InstArt from '../components/InstArt';
import EmptyHome from './EmptyHome';
import { kindLabel, openNews, relevant, useNewsFeed, type NewsItem } from '../lib/news/newsFeed';
import { useWorlds, worldMenu } from '../lib/instances/worlds';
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

// ---- 소식 판: 종류마다 가장 새 것 하나씩 (RPG 공지는 크게, 나머지는 한 줄). RPG 소식은 RPG 서버가 있는 사람에게만 ----
const OPEN_KEY = 'homeNewsOpen';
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
        <button type="button" className="np-big" onClick={() => openNews({ id: big.id })}>
          <img src={big.image ?? 'images/home/6.webp'} alt="" draggable={false} />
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
        <button key={i.id} type="button" className="np-row m-stagger" style={{ '--i': n + 1 } as CSSProperties} onClick={() => openNews({ id: i.id })}>
          <small>{kindLabel(i.kind)}</small>
          <span>{i.title}</span>
          {!i.read && <span className="un" role="img" aria-label="안 읽음"></span>}
        </button>
      ))}
    </aside>
  );
}

export default function HomePage({ active }: { active: boolean }) {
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

  const order = [...list.filter((i) => i.managed), ...list.filter((i) => !i.managed)];
  const inst = order.find((i) => i.id === (preview ?? activeId)) ?? order.find((i) => i.id === activeId) ?? order[0] ?? null;
  const photo = usePhoto(inst, true);
  // RPG 서버 인스턴스를 고른 동안에는 마지막 일반 사진을 아래에 그대로 둔다 (다시 돌아올 때 교차 흐림이 되도록)
  const lastPhoto = useRef<string | undefined>(undefined);
  if (inst && !inst.managed && photo) lastPhoto.current = photo;
  const shown = inst?.managed ? lastPhoto.current : photo;
  const hasServer = list.some((i) => i.managed);
  // 직접 고른 배경이 있으면 위에 얹는다 (인스턴스 것 > 전체 설정 것 > 지금 방식)
  const backgrounds = useBackgrounds();
  const settings = useSyncExternalStore(subscribeSettings, getSettingsNow);
  const custom = pickBackground(backgrounds, inst?.background, settings?.homeBg);
  const worlds = useWorlds(inst && !preview ? inst : null, active);

  const choose = useCallback(
    (id: string, delay = 0) => {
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
  }, [inst?.id, active, measure]);

  // 홈에서 ←→: 선반 고르기 (글자 칸·메뉴·창이 열려 있을 때는 빼고)
  const keyRef = useRef<(e: KeyboardEvent) => void>(() => {});
  keyRef.current = (e) => {
    if (!active || e.altKey || e.ctrlKey || e.shiftKey || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
    if (topDialog() || document.querySelector('[aria-haspopup][aria-expanded="true"]') || (e.target as HTMLElement).closest('input, textarea, select, [role="menu"]')) return;
    const at = order.findIndex((i) => i.id === inst?.id);
    const next = order[at + (e.key === 'ArrowRight' ? 1 : -1)];
    if (!next) return;
    e.preventDefault();
    const onShelf = (document.activeElement as HTMLElement | null)?.closest('.it');
    choose(next.id, 180);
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

  if (!inst && loaded) return <EmptyHome active={active} />;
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
  const line = !view || preview ? '' : view.busy ? (pack ? `${pack.name} · ${pack.text}` : view.sub) : view.mark === 'error' || view.update === 'failed' ? view.title : '';

  return (
    <section className="page hm" data-page="home" hidden={!active}>
      <div className="hm-bg" aria-hidden="true">
        {/* 두 겹을 계속 켜 두고 서로 흐려지게 바꾼다 (통째로 갈아 끼우면 어두운 바탕이 번쩍인다) */}
        {hasServer && (
          <div className={`hm-layer${!custom && inst.managed ? ' on' : ''}`}>
            <HeroSlides />
          </div>
        )}
        <div className={`hm-layer${custom || inst.managed ? '' : ' on'}`}>
          <PhotoFade src={shown} />
        </div>
        <HomeBackdrop item={custom} active={active} />
      </div>
      <div className="hm-shade" aria-hidden="true"></div>

      <div className="hm-who">
        <div className="hm-text">
          <div className="hm-pills">
            <NetPill />
            <UpdatePill />
          </div>
          <h1 key={`h:${inst.id}`} className="m-swap" title={inst.name}>{inst.name}</h1>
          <p key={`s:${inst.id}`} className="hm-status m-swap">
            <StatusLine inst={inst} />
          </p>
          {!preview && inst.managed && view?.update === 'new' && !view.fresh && !view.busy && (
            <button type="button" className="hm-new" onClick={() => go('mods')}>
              <Ico g={G.down} />
              새 서버 모드가 있어요
            </button>
          )}
          {!preview && !inst.managed && view?.packUpdate && (
            <button type="button" className="hm-new" onClick={() => go('version')}>
              <Ico g={G.down} />
              모드팩 {view.packUpdate} 버전이 나왔어요
            </button>
          )}
        </div>
        <div className="hm-acts">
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
        </div>
      </div>

      <div className="hm-shelf">
        <div className="hm-rail">
          {arrows.l && (
            <button type="button" className="hm-arr l" tabIndex={-1} aria-label="앞쪽 인스턴스" onClick={() => shelf.current?.scrollBy({ left: -shelf.current.clientWidth * 0.8, behavior: 'smooth' })}>
              <Ico g={G.left} />
            </button>
          )}
          <div
            className="hm-scr"
            ref={shelf}
            role="listbox"
            aria-label="인스턴스 (화살표 ←→로 고르기)"
            onScroll={measure}
            onWheel={(e) => {
              if (shelf.current && !e.shiftKey) shelf.current.scrollLeft += e.deltaY;
            }}
          >
            {order.map((i) => {
              const on = i.id === inst.id;
              return (
                <div key={i.id} className={`it${on ? ' on' : ''}${i.managed ? ' rpg' : ''}`}>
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
          {arrows.r && (
            <button type="button" className="hm-arr r" tabIndex={-1} aria-label="뒤쪽 인스턴스" onClick={() => shelf.current?.scrollBy({ left: shelf.current.clientWidth * 0.8, behavior: 'smooth' })}>
              <Ico g={G.right} />
            </button>
          )}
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
      <NewsBox server={list.some((i) => i.managed)} />
    </section>
  );
}
