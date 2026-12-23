// 인스턴스 화면의 "개요" 칸: 위에 버전·모드 로더·모드 수 카드와 모드팩 카드(+ 꺼진 친구 서버 켜기), 아래에 할 일 · 성능 한 줄 · RPG 소식(서버) 또는 최근 월드 · 최근 스크린샷.
// 성능 카드(로딩 시간·메모리·spark)는 로그 칸 › 성능에 있다 (PerfPanel).
import { useEffect, useState, useSyncExternalStore, type CSSProperties } from 'react';
import NetImg from '../../../components/NetImg';
import { G, Ico } from '../../../components/Ico';
import { inTauri, invoke } from '../../../lib/tauri';
import { getPlayView, subscribePlay } from '../../../lib/play/playStore';
import { getMods, loadModList, subscribeMods } from '../../../lib/mods/modsStore';
import { ago, canEnterWorld } from '../../../lib/instances/instancesStore';
import { kindLabel, newsDate, openNews, useNewsFeed } from '../../../lib/news/newsFeed';
import { enterWorld, useWorldsKeep, worldFolder } from '../../../lib/instances/worlds';
import { josa } from '../../../lib/josa';
import { InstIcon } from '../parts';
import { instanceBusy, useGameRuns } from '../../../lib/play/gameRuns';
import { PerfSummary } from '../cards/PerfPanel';
import WakeCard from '../cards/WakeCard';
import { showToast } from '../../../lib/toast';
import { openPackDetail } from '../../../lib/play/playFlow';
import { fetchCheckerFiles } from '../../../lib/mods/checker';
import { loaderLabel, PROVIDER_LABEL, type InstModsResult, type InstPacksResult, type InstShot, type InstShotsResult, type Instance, type UpdateInfo } from '../types';

interface Counts {
  mods?: number;
  resourcepacks?: number;
  shaderpacks?: number;
}

function useCounts(id: string, on: boolean) {
  const [counts, setCounts] = useState<Counts>({});
  // 스크린샷은 바꾸는 동안 이전 것을 둔다(높이가 튀지 않게). owner = 누구의 목록인지
  const [shotState, setShots] = useState<{ owner: string; list: InstShot[] } | null>(null);
  useEffect(() => {
    setCounts({});
  }, [id]);
  useEffect(() => {
    if (!on || !inTauri) return;
    let stale = false;
    const put = (k: keyof Counts, list: unknown[] | undefined) => !stale && setCounts((c) => ({ ...c, [k]: list?.length ?? 0 }));
    invoke<InstModsResult>('inst_mods_list', { id }).then((r) => put('mods', r.mods), () => {});
    invoke<InstPacksResult>('inst_packs_list', { id, kind: 'resourcepacks' }).then((r) => put('resourcepacks', r.packs), () => {});
    invoke<InstPacksResult>('inst_packs_list', { id, kind: 'shaderpacks' }).then((r) => put('shaderpacks', r.packs), () => {});
    invoke<InstShotsResult>('inst_shots_list', { id }).then((r) => !stale && setShots({ owner: id, list: r.shots ?? [] }), () => {});
    return () => {
      stale = true;
    };
  }, [id, on]);
  return { counts, shots: shotState?.list ?? null, shotsOwner: shotState?.owner ?? id };
}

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
    <button type="button" className="ov-shot" title="눌러서 사진 앱으로 크게 보기" aria-label={`스크린샷 ${shot.name}`} onClick={() => invoke('inst_shots_open', { id, name: shot.name })}>
      {url && <img src={url} alt="" />}
    </button>
  );
}

export default function Overview({ inst, active, selected, update, busy, onTab, onManual, onUpdatePack }: { inst: Instance; busy: boolean; onUpdatePack: (versionId: string) => void; active: boolean; selected: boolean; update?: UpdateInfo; onTab: (tab: string) => void; onManual: () => void }) {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const runs = useGameRuns(); // 이 인스턴스의 게임이 켜져 있는지 (다른 인스턴스와 같이 켤 수 있다)
  const modResult = useSyncExternalStore(subscribeMods, getMods).result;
  const { items } = useNewsFeed();
  const { counts, shots, shotsOwner } = useCounts(inst.id, active);
  const { owner: worldsOwner, worlds } = useWorldsKeep(inst, active);
  const worldsReady = worldsOwner === inst.id;
  const vanilla = inst.loader === 'vanilla';
  const server = Boolean(inst.managed);
  // 서버 인스턴스의 모드는 서버 목록이 정한다(폴더를 훑어서는 0개로 나온다). 고른 인스턴스일 때만 목록이 있다
  const needList = server && active && selected && !modResult;
  useEffect(() => {
    if (needList) loadModList(false);
  }, [needList]);

  // RPG 서버에서 받아야 할 서버 모드 수
  const pending = server && modResult && modResult.ok && !modResult.unmanaged ? modResult.required.filter((m) => m.status !== 'installed').length + modResult.optional.filter((m) => m.pending === 'download').length : 0;
  const pack = !server && update?.hasUpdate ? (update.latest?.number ?? update.latest?.name ?? '새 버전') : null;
  const fresh = !inst.installed;
  const canEnter = canEnterWorld(inst.mcVersion) && !view?.busy && worldsReady;

  const [fetching, setFetching] = useState(false);
  const fetchFiles = async () => {
    setFetching(true);
    await fetchCheckerFiles(inst.id);
    setFetching(false);
  };

  const todo: { icon: string; title: string; sub: string; label: string; run: () => void; more?: { label: string; run: () => void }; off?: boolean }[] = [];
  if (pending) todo.push({ icon: G.down, title: `${fresh ? '받을' : '새'} 서버 모드 ${pending}개`, sub: '플레이하면 알아서 받아요', label: '보기', run: () => onTab('mods') });
  if (pack) todo.push({ icon: G.down, title: `모드팩 ${pack} 버전이 나왔어요`, sub: `지금 ${inst.source?.versionName ?? ''}`, label: `${josa(pack, '으로/로')} 업데이트`, run: () => onUpdatePack(update!.latest!.id), more: { label: '바뀐 점', run: () => onTab('changes') }, off: busy || Boolean(view?.busy) });
  if (inst.checkerCount > 0) todo.push({ icon: G.down, title: `따로 받아야 하는 파일 ${inst.checkerCount}개`, sub: '모드팩이 CurseForge에서 받으라고 적어 둔 파일이에요', label: fetching ? '받는 중…' : '자동으로 받기', run: fetchFiles, off: fetching || busy || Boolean(view?.busy) });
  if (inst.manualCount > 0) todo.push({ icon: G.file, title: `직접 받을 파일 ${inst.manualCount}개`, sub: '만든 사람이 런처에서 받는 것을 막아 둔 파일이에요', label: '받으러 가기', run: onManual });
  if (fresh && !pending) todo.push({ icon: G.down, title: '아직 게임 파일을 받지 않았어요', sub: '처음 플레이할 때 받아요', label: '', run: () => {} });

  const modCount = server ? (selected && modResult && modResult.ok && !modResult.unmanaged ? modResult.required.length + modResult.optional.length : undefined) : counts.mods;
  // 위쪽 카드: 모드 로더가 있으면 버전·로더·로더 버전·모드, 없으면(바닐라) 버전·리소스 팩·셰이더 팩·월드
  const cards: { icon: string; value: string; label: string }[] = vanilla
    ? [
        { icon: G.world, value: inst.mcVersion, label: '마인크래프트 버전' },
        { icon: G.photo, value: counts.resourcepacks === undefined ? '…' : `${counts.resourcepacks}개`, label: '리소스 팩' },
        { icon: G.file, value: counts.shaderpacks === undefined ? '…' : `${counts.shaderpacks}개`, label: '셰이더 팩' },
        { icon: G.world, value: worldsReady ? `${worlds.length}개` : '…', label: '월드' },
      ]
    : [
        { icon: G.world, value: inst.mcVersion, label: '마인크래프트 버전' },
        { icon: G.tune, value: loaderLabel(inst.loader), label: '모드 로더' },
        { icon: G.gear, value: inst.loaderVersion || '-', label: '모드 로더 버전' },
        { icon: G.mods, value: modCount === undefined ? '…' : `${modCount}개`, label: pending ? `모드 (받을 것 ${pending}개)` : '모드' },
      ];
  // 모드팩으로 만든 인스턴스: 어디서 온 모드팩인지
  const src = inst.source && inst.source.provider !== 'file' ? inst.source : null;
  // 예전에 설치한 Modrinth 모드팩은 이름 자리에 버전 이름이 적혀 있다: 그때는 인스턴스 이름을 쓴다
  const packTitle = src && src.title && src.title !== src.versionName ? src.title : inst.name;
  const openSite = async () => {
    if (!src) return;
    const d = await invoke<{ ok: boolean; page?: string | null }>('packs_detail', { provider: src.provider, projectId: src.projectId }).catch(() => null);
    if (!d?.ok || !d.page) return showToast('이 모드팩은 홈페이지 주소가 없어요.', true);
    invoke('packs_open_link', { url: d.page });
  };

  const rpg = server ? items.filter((i) => i.kind === 'server').slice(0, 3) : [];
  const line = (icon: string, title: string, sub: string) => (
    <>
      <Ico g={icon} />
      <span className="ov-text">
        <strong>{title}</strong>
        <small>{sub}</small>
      </span>
    </>
  );

  return (
    <div className="ov">
      <div className="ov-top">
        <div className="ov-cards">
          {cards.map((c, n) => (
            <div key={c.label} className="ov-card m-stagger" style={{ '--i': n } as CSSProperties}>
              <Ico g={c.icon} />
              <span>
                <strong title={c.value}>{c.value}</strong>
                <small>{c.label}</small>
              </span>
            </div>
          ))}
        </div>
        {src && (
          <div className="ov-pack m-stagger" style={{ '--i': 4 } as CSSProperties}>
            {inst.icon && <NetImg className="ov-pack-blur" src={inst.icon} alt="" aria-hidden="true" draggable={false} />}
            <InstIcon icon={inst.icon} name={packTitle} />
            <span className="ov-text">
              <strong title={packTitle}>{packTitle}</strong>
              <small>{[PROVIDER_LABEL[src.provider] ?? src.provider, src.versionName].filter(Boolean).join(' · ')}</small>
            </span>
            <button type="button" className="outline-button" onClick={openSite}>
              홈페이지 열기
              <Ico g={'\uE8A7'} />
            </button>
            <button type="button" className="outline-button" onClick={() => openPackDetail({ id: src.projectId, title: packTitle, description: '', icon: inst.icon, downloads: 0, author: null, provider: src.provider as 'modrinth' | 'curseforge' | 'ftb' })}>
              보기
              <Ico g={G.right} />
            </button>
          </div>
        )}
        <WakeCard id={inst.id} running={instanceBusy(inst.id, runs)} />
        {server && !selected && <p className="versions m-rise">다른 인스턴스로 게임을 하는 중이라 서버 모드 정보는 게임이 끝난 뒤 새로 확인해요.</p>}
      </div>
      <div className="ov-main">
        {todo.length > 0 && (
          <section>
            <h2>할 일</h2>
            {todo.map((t, n) => (
              <div key={t.title} className="ov-line m-stagger" style={{ '--i': 5 + n } as CSSProperties}>
                {line(t.icon, t.title, t.sub)}
                {t.more && (
                  <button type="button" className="link-button ov-more" onClick={t.more.run}>
                    {t.more.label}
                  </button>
                )}
                {t.label && (
                  <button type="button" className={`outline-button${t.more ? ' inst-primary' : ''}`} disabled={t.off} onClick={t.run}>
                    {t.label}
                  </button>
                )}
              </div>
            ))}
          </section>
        )}
        <PerfSummary inst={inst} running={instanceBusy(inst.id, runs)} onMore={() => onTab('logs:perf')} />
        {server && (
          <section>
            <div className="ov-head">
              <h2>RPG 소식</h2>
              <button type="button" className="link-button" onClick={() => openNews({ kind: 'server' })}>
                모두 보기
              </button>
            </div>
            {rpg.map((n, i) => (
              <button key={n.id} type="button" className="ov-line m-stagger" style={{ '--i': 5 + i } as CSSProperties} onClick={() => openNews({ id: n.id })}>
                {line(G.note, n.title, `${kindLabel(n.kind)} · ${n.label} · ${newsDate(n.date)}`)}
                {!n.read && <span className="un" role="img" aria-label="안 읽음"></span>}
                <span className="icon ov-go" aria-hidden="true">
                  {G.right}
                </span>
              </button>
            ))}
            {!rpg.length && <p className="versions">지금은 소식이 없어요.</p>}
          </section>
        )}
        {!server && (
          <section>
            <div className="ov-head">
              <h2>최근 월드</h2>
              {worlds.length > 3 && (
                <button type="button" className="link-button" onClick={() => onTab('worlds')}>
                  모두 보기 ({worlds.length}개)
                </button>
              )}
            </div>
            {worlds.slice(0, 3).map((w, n) => (
              <div key={w.name} className="ov-line m-stagger" style={{ '--i': 5 + n } as CSSProperties}>
                {w.icon ? <img src={w.icon} alt="" /> : <Ico g={G.world} />}
                <span className="ov-text">
                  <strong>{w.title}</strong>
                  <small>{[ago(w.playedMs), worldFolder(w)].filter(Boolean).join(' · ')}</small>
                </span>
                {canEnterWorld(inst.mcVersion) && (
                  <button type="button" className="outline-button" disabled={!canEnter} onClick={() => enterWorld(inst, w.name)}>
                    <Ico g={G.play} />
                    들어가기
                  </button>
                )}
              </div>
            ))}
            {!worlds.length && <p className="versions m-rise">아직 월드가 없어요. 플레이해서 새 월드를 만들면 여기에 나와요.</p>}
          </section>
        )}
        <section className="m-stagger" style={{ '--i': 6 } as CSSProperties}>
          <div className="ov-head">
            <h2>최근 스크린샷</h2>
            {shots && shots.length > 0 && (
              <button type="button" className="link-button" onClick={() => onTab('shots')}>
                모두 보기 ({shots.length}장)
              </button>
            )}
          </div>
          {shots && shots.length > 0 ? (
            <div className="ov-shots">
              {shots.slice(0, 4).map((s) => (
                <ShotThumb key={`${shotsOwner}/${s.name}`} id={shotsOwner} shot={s} />
              ))}
            </div>
          ) : (
            <p className="versions">{shots === null ? '불러오는 중…' : '게임에서 F2를 누르면 스크린샷이 여기에 모여요.'}</p>
          )}
        </section>
      </div>
    </div>
  );
}
