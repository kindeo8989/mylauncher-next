// 인스턴스 화면의 "개요" 칸: 꺼진 친구 서버 켜기 → 할 일 → 두 칸. 왼쪽은 월드 목록(서버는 RPG 소식), 오른쪽은 최근 스크린샷과 "이 인스턴스" 표(로더·모드·팩 수·모드팩·지난번 로딩).
// 주황 단추는 머리의 플레이 하나뿐이라 여기 단추는 모두 테두리 단추다.
// 성능 카드(로딩 시간·메모리·spark)는 로그 칸 › 성능에 있다 (PerfPanel).
import { useEffect, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { G, Ico } from '../../../components/Ico';
import { formatBytes } from '../../../lib/format';
import { inTauri, invoke } from '../../../lib/tauri';
import { getPlayView, subscribePlay } from '../../../lib/play/playStore';
import { getMods, loadModList, subscribeMods } from '../../../lib/mods/modsStore';
import { ago, canEnterWorld } from '../../../lib/instances/instancesStore';
import { kindLabel, newsDate, openNews, useNewsFeed } from '../../../lib/news/newsFeed';
import { enterWorld, useWorldsKeep, worldFolder } from '../../../lib/instances/worlds';
import { josa } from '../../../lib/josa';
import { instanceBusy, useGameRuns } from '../../../lib/play/gameRuns';
import { PerfRows } from '../cards/PerfPanel';
import WakeCard from '../cards/WakeCard';
import { showToast } from '../../../lib/toast';
import { openPackDetail } from '../../../lib/play/playFlow';
import { fetchCheckerFiles } from '../../../lib/mods/checker';
import { loaderLabel, PROVIDER_LABEL, type InstModsResult, type InstPacksResult, type InstShot, type InstShotsResult, type InstWorld, type Instance, type UpdateInfo } from '../types';

interface Counts {
  mods?: number;
  resourcepacks?: number;
  shaderpacks?: number;
}

// busy: 모드팩 설치·업데이트 중. 끝나면 다시 센다
function useCounts(id: string, on: boolean, busy: boolean) {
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
  }, [id, on, busy]);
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

const LIST = 5; // 개요에 보이는 월드 수. 나머지는 [모두 보기]
const worldSub = (w: InstWorld) => [ago(w.playedMs), formatBytes(w.size), worldFolder(w)].filter(Boolean).join(' · ');

export default function Overview({ inst, active, selected, update, busy, onTab, onManual, onUpdatePack }: { inst: Instance; busy: boolean; onUpdatePack: (versionId: string) => void; active: boolean; selected: boolean; update?: UpdateInfo; onTab: (tab: string) => void; onManual: () => void }) {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const runs = useGameRuns(); // 이 인스턴스의 게임이 켜져 있는지 (다른 인스턴스와 같이 켤 수 있다)
  const modResult = useSyncExternalStore(subscribeMods, getMods).result;
  const { items } = useNewsFeed();
  const { counts, shots, shotsOwner } = useCounts(inst.id, active, busy);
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
  const freshNote = fresh && !pending;

  const modCount = server ? (selected && modResult && modResult.ok && !modResult.unmanaged ? modResult.required.length + modResult.optional.length : undefined) : counts.mods;
  const n = (v: number | undefined) => (v === undefined ? '…' : `${v.toLocaleString('ko-KR')}개`);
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
  const running = instanceBusy(inst.id, runs);
  const playName = selected && (view?.label === '받고 플레이' || view?.label === '플레이') ? `위의 [${view.label}]를 누르고` : '플레이하고';

  return (
    <div className="ov">
      <WakeCard id={inst.id} running={running} />
      {server && !selected && <p className="versions ov-say m-rise">다른 인스턴스로 게임을 하는 중이라 서버 모드 정보는 게임이 끝난 뒤 새로 확인해요.</p>}
      {(todo.length > 0 || freshNote) && (
        <section className="ov-todos" aria-label="할 일">
          {todo.map((t, k) => (
            <div key={t.title} className="ov-todo m-stagger" style={{ '--i': 1 + k } as CSSProperties}>
              <Ico g={t.icon} />
              <span className="ov-text">
                <strong>{t.title}</strong>
                <small>{t.sub}</small>
              </span>
              {t.more && (
                <button type="button" className="link-button ov-more" onClick={t.more.run}>
                  {t.more.label}
                </button>
              )}
              <button type="button" className="outline-button" disabled={t.off} onClick={t.run}>
                {t.label}
              </button>
            </div>
          ))}
          {freshNote && (
            <div className="ov-todo m-stagger" style={{ '--i': 1 + todo.length } as CSSProperties}>
              <Ico g={G.down} />
              <span className="ov-text">
                <strong>아직 게임 파일을 받지 않았어요</strong>
                <small>처음 플레이할 때 받아요</small>
              </span>
            </div>
          )}
        </section>
      )}
      <div className="ov-cols">
        {server && (
          <section>
            <div className="ov-head">
              <h2>RPG 소식</h2>
              <button type="button" className="link-button" onClick={() => openNews({ kind: 'server' })}>
                모두 보기
              </button>
            </div>
            {rpg.map((r, i) => (
              <button key={r.id} type="button" className="ov-line m-stagger" style={{ '--i': 2 + i } as CSSProperties} onClick={() => openNews({ id: r.id })}>
                <Ico g={G.note} />
                <span className="ov-text">
                  <strong>{r.title}</strong>
                  <small>{`${kindLabel(r.kind)} · ${r.label} · ${newsDate(r.date)}`}</small>
                </span>
                {!r.read && <span className="un" role="img" aria-label="안 읽음"></span>}
                <span className="icon ov-go" aria-hidden="true">
                  {G.right}
                </span>
              </button>
            ))}
            {!rpg.length && <p className="versions">지금은 소식이 없어요.</p>}
          </section>
        )}
        {!server && (
          <section className="ov-worlds">
            <div className="ov-head">
              <h2>월드</h2>
              {worlds.length > 0 && (
                <button type="button" className="link-button" onClick={() => onTab('worlds')}>
                  모두 보기 ({worlds.length}개)
                </button>
              )}
            </div>
            {worlds.slice(0, LIST).map((w, k) => (
              <div key={w.name} className="ov-line m-stagger" style={{ '--i': 2 + k } as CSSProperties}>
                {w.icon ? <img src={w.icon} alt="" draggable={false} /> : <Ico g={G.world} />}
                <span className="ov-text">
                  <strong title={w.title}>{w.title}</strong>
                  <small title={worldSub(w)}>{worldSub(w)}</small>
                </span>
                {/* 월드로 바로 들어가기는 마인크래프트 1.20부터. 그보다 옛 버전은 단추가 없다 */}
                {canEnterWorld(inst.mcVersion) && (
                  <button type="button" className="outline-button" disabled={!canEnter} aria-label={`${w.title} 들어가기`} onClick={() => enterWorld(inst, w.name)}>
                    <Ico g={G.play} />
                    들어가기
                  </button>
                )}
              </div>
            ))}
            {!worlds.length && (
              <div className="ov-none m-rise">
                <Ico g={G.world} />
                <strong>{worldsReady ? '아직 월드가 없어요' : '월드를 불러오는 중…'}</strong>
                {worldsReady && (
                  <p>
                    {playName} 게임 안에서 새 월드를 만들면 여기에 나와요.{canEnterWorld(inst.mcVersion) && ' 다음부터 여기서 바로 들어갈 수 있어요.'}
                  </p>
                )}
              </div>
            )}
          </section>
        )}
        <div className="ov-side">
          <section className="m-stagger" style={{ '--i': 3 } as CSSProperties}>
            <div className="ov-head">
              <h2>스크린샷</h2>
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
              <p className="versions">{shots === null ? '불러오는 중…' : '게임에서 F2를 누르면 여기에 모여요.'}</p>
            )}
          </section>
          <section className="m-stagger" style={{ '--i': 4 } as CSSProperties}>
            <div className="ov-head">
              <h2>이 인스턴스</h2>
            </div>
            <dl className="ov-dl">
              {vanilla ? (
                <>
                  <dt>마인크래프트</dt>
                  <dd>{inst.mcVersion}</dd>
                </>
              ) : (
                <>
                  <dt>모드 로더</dt>
                  <dd title={`마인크래프트 ${inst.mcVersion}`}>
                    {loaderLabel(inst.loader)} {inst.loaderVersion}
                  </dd>
                  <dt>모드</dt>
                  <dd>
                    {n(modCount)}
                    {pending > 0 && ` (받을 것 ${pending}개)`}
                  </dd>
                </>
              )}
              <dt>리소스 팩</dt>
              <dd>{n(counts.resourcepacks)}</dd>
              <dt>셰이더 팩</dt>
              <dd>{n(counts.shaderpacks)}</dd>
              {src && (
                <>
                  <dt>모드팩</dt>
                  <dd>
                    {packTitle !== inst.name && <span title={packTitle}>{packTitle}</span>}
                    <span title={src.versionName}>{[src.versionName, PROVIDER_LABEL[src.provider] ?? src.provider].filter(Boolean).join(' · ')}</span>
                    <span className="ov-links">
                      <button type="button" className="link-button" title="모드팩 설명과 사진 보기" onClick={() => openPackDetail({ id: src.projectId, title: packTitle, description: '', icon: inst.icon, downloads: 0, author: null, provider: src.provider as 'modrinth' | 'curseforge' | 'ftb' })}>
                        보기
                      </button>
                      <button type="button" className="link-button" title="모드팩 홈페이지를 브라우저로 열어요" onClick={openSite}>
                        홈페이지 ↗
                      </button>
                    </span>
                  </dd>
                </>
              )}
              <PerfRows inst={inst} running={running} onMore={() => onTab('logs:perf')} />
            </dl>
          </section>
        </div>
      </div>
    </div>
  );
}
