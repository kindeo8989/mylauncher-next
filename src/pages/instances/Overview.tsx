// 인스턴스 화면의 "개요" 칸: 할 일 · RPG 소식(서버) 또는 최근 월드 · 최근 스크린샷 · 들어 있는 것.
import { useEffect, useState, useSyncExternalStore } from 'react';
import { G, Ico } from '../../components/Ico';
import { inTauri, invoke } from '../../lib/tauri';
import { getPlayView, subscribePlay } from '../../lib/playStore';
import { getMods, subscribeMods } from '../../lib/modsStore';
import { ago, canEnterWorld, playTime } from '../../lib/instancesStore';
import { kindLabel, newsDate, openNews, useNewsFeed } from '../../lib/newsFeed';
import { enterWorld, useWorlds } from '../../lib/worlds';
import { loaderLabel, PROVIDER_LABEL, type InstModsResult, type InstPacksResult, type InstShot, type InstShotsResult, type Instance, type UpdateInfo } from './types';

// "6.5.0으로" "8.5.2로": 끝 숫자를 읽는 소리에 맞춘다 (영·삼·육은 '으로')
const withTo = (v: string) => (/[036]$/.test(v) ? `${v}으로` : /\d$/.test(v) ? `${v}로` : `${v}(으)로`);

interface Counts {
  mods?: number;
  resourcepacks?: number;
  shaderpacks?: number;
}

function useCounts(id: string, on: boolean) {
  const [counts, setCounts] = useState<Counts>({});
  const [shots, setShots] = useState<InstShot[] | null>(null);
  useEffect(() => {
    setCounts({});
    setShots(null);
  }, [id]);
  useEffect(() => {
    if (!on || !inTauri) return;
    let stale = false;
    const put = (k: keyof Counts, list: unknown[] | undefined) => !stale && setCounts((c) => ({ ...c, [k]: list?.length ?? 0 }));
    invoke<InstModsResult>('inst_mods_list', { id }).then((r) => put('mods', r.mods), () => {});
    invoke<InstPacksResult>('inst_packs_list', { id, kind: 'resourcepacks' }).then((r) => put('resourcepacks', r.packs), () => {});
    invoke<InstPacksResult>('inst_packs_list', { id, kind: 'shaderpacks' }).then((r) => put('shaderpacks', r.packs), () => {});
    invoke<InstShotsResult>('inst_shots_list', { id }).then((r) => !stale && setShots(r.shots ?? []), () => {});
    return () => {
      stale = true;
    };
  }, [id, on]);
  return { counts, shots };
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
  const modResult = useSyncExternalStore(subscribeMods, getMods).result;
  const { items } = useNewsFeed();
  const { counts, shots } = useCounts(inst.id, active);
  const worlds = useWorlds(inst, active);
  const vanilla = inst.loader === 'vanilla';
  const server = Boolean(inst.managed);

  // RPG 서버에서 받아야 할 서버 모드 수
  const pending = server && modResult && modResult.ok && !modResult.unmanaged ? modResult.required.filter((m) => m.status !== 'installed').length + modResult.optional.filter((m) => m.pending === 'download').length : 0;
  const pack = !server && update?.hasUpdate ? (update.latest?.number ?? update.latest?.name ?? '새 버전') : null;
  const fresh = !inst.installed;
  const canEnter = canEnterWorld(inst.mcVersion) && !view?.busy;

  const todo: { icon: string; title: string; sub: string; label: string; run: () => void; more?: { label: string; run: () => void }; off?: boolean }[] = [];
  if (pending) todo.push({ icon: G.down, title: `${fresh ? '받을' : '새'} 서버 모드 ${pending}개`, sub: '플레이하면 알아서 받아요', label: '보기', run: () => onTab('mods') });
  if (pack) todo.push({ icon: G.down, title: `모드팩 ${pack} 버전이 나왔어요`, sub: `지금 ${inst.source?.versionName ?? ''}`, label: `${withTo(pack)} 업데이트`, run: () => onUpdatePack(update!.latest!.id), more: { label: '바뀐 점', run: () => onTab('settings:pack') }, off: busy || Boolean(view?.busy) });
  if (inst.manualCount > 0) todo.push({ icon: G.file, title: `직접 받을 파일 ${inst.manualCount}개`, sub: '만든 사람이 런처에서 받는 것을 막아 둔 파일이에요', label: '받으러 가기', run: onManual });
  if (fresh && !pending) todo.push({ icon: G.down, title: '아직 게임 파일을 받지 않았어요', sub: '처음 플레이할 때 받아요', label: '', run: () => {} });

  const rpg = server ? items.filter((i) => i.kind === 'notice' || i.kind === 'server').slice(0, 3) : [];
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
      <div className="ov-main">
        {todo.length > 0 && (
          <section>
            <h2>할 일</h2>
            {todo.map((t) => (
              <div key={t.title} className="ov-line">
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
        {server && (
          <section>
            <div className="ov-head">
              <h2>RPG 소식</h2>
              <button type="button" className="link-button" onClick={() => openNews()}>
                모두 보기
              </button>
            </div>
            {rpg.map((n) => (
              <button key={n.id} type="button" className="ov-line" onClick={() => openNews({ id: n.id })}>
                {line(n.kind === 'notice' ? G.bell : G.note, n.title, `${kindLabel(n.kind)} · ${n.label} · ${newsDate(n.date)}`)}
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
            {worlds.slice(0, 3).map((w) => (
              <div key={w.name} className="ov-line">
                {w.icon ? <img src={w.icon} alt="" /> : <Ico g={G.world} />}
                <span className="ov-text">
                  <strong>{w.name}</strong>
                  <small>{ago(w.playedMs)}</small>
                </span>
                {canEnterWorld(inst.mcVersion) && (
                  <button type="button" className="outline-button" disabled={!canEnter} onClick={() => enterWorld(inst, w.name)}>
                    <Ico g={G.play} />
                    들어가기
                  </button>
                )}
              </div>
            ))}
            {!worlds.length && <p className="versions">아직 월드가 없어요. 플레이해서 새 세계를 만들면 여기에 나와요.</p>}
          </section>
        )}
        <section>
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
                <ShotThumb key={s.name} id={inst.id} shot={s} />
              ))}
            </div>
          ) : (
            <p className="versions">{shots === null ? '불러오는 중…' : '게임에서 F2를 누르면 스크린샷이 여기에 모여요.'}</p>
          )}
        </section>
      </div>
      <aside className="ov-side">
        <h2>들어 있는 것</h2>
        <dl>
          <dt>버전</dt>
          <dd>{inst.mcVersion}</dd>
          <dt>모드 로더</dt>
          <dd>{vanilla ? '없음' : `${loaderLabel(inst.loader)} ${inst.loaderVersion}`}</dd>
          {inst.source && inst.source.provider !== 'file' && (
            <>
              <dt>모드팩</dt>
              <dd>
                {PROVIDER_LABEL[inst.source.provider] ?? inst.source.provider} {inst.source.versionName}
              </dd>
            </>
          )}
          {!vanilla && (
            <>
              <dt>모드</dt>
              <dd>{counts.mods === undefined ? '…' : `${counts.mods}개${pending ? ` (받을 것 ${pending}개)` : ''}`}</dd>
            </>
          )}
          <dt>리소스 팩</dt>
          <dd>{counts.resourcepacks === undefined ? '…' : `${counts.resourcepacks}개`}</dd>
          <dt>셰이더 팩</dt>
          <dd>{counts.shaderpacks === undefined ? '…' : `${counts.shaderpacks}개`}</dd>
          <dt>월드</dt>
          <dd>{worlds.length}개</dd>
          {inst.playSeconds >= 60 && (
            <>
              <dt>플레이</dt>
              <dd>{playTime(inst.playSeconds)}</dd>
            </>
          )}
        </dl>
        {server && !selected && <p className="versions">다른 인스턴스로 게임을 하는 중이라 서버 모드 정보는 게임이 끝난 뒤 새로 확인해요.</p>}
      </aside>
    </div>
  );
}
