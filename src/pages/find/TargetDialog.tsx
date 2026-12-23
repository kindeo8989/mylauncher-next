// 넣을 곳 고르기 창: 찾기 화면에서 모드·리소스 팩·셰이더 팩의 [받기]를 누르면 뜬다. 넣을 인스턴스를 고르면 그 인스턴스에 받는다.
// 줄마다 넣을 수 있는지 바로 보인다 (서버·바닐라 인스턴스의 모드, 맞는 파일이 없는 인스턴스는 흐리게 + 이유). 맞는 인스턴스가 위에 온다.
// 맞는 파일이 있는지는 창을 열 때 필터 없이 받은 버전 목록 하나로 화면에서 맞춰 본다 (인스턴스마다 물어보지 않는다).
import { useEffect, useMemo, useRef, useState } from 'react';
import { openInstanceManage, openNewInstance } from '../../lib/play/playFlow';
import { useInstances } from '../../lib/instances/instancesStore';
import { openServers } from '../../lib/play/serverFlow';
import { useServers } from '../../lib/play/serverStore';
import { serverAsInstance } from '../servers/asInstance';
import { worldFolder, worldLabel } from '../../lib/instances/worlds';
import { josa } from '../../lib/josa';
import { byRecent } from '../../lib/order';
import { invoke } from '../../lib/tauri';
import { afterFade, closeDialog } from '../../lib/ui';
import { findNoun, marketOk, versionFits, worldFit, worldMcOf, type FindKind } from '../instances/content';
import { startContentTask } from '../../lib/instances/contentTasks';
import { InstIcon } from '../instances/parts';
import { isPluginLoader, loaderLabel, type InstWorld, type InstWorldsResult, type Instance, type ModVersion, type PackVersion } from '../instances/types';
import { keep, saved } from './list';
import type { Found } from './useFindSearch';

const lastKey = 'findTarget';

// plugin: 플러그인 서버(Paper 등)에 넣을 플러그인을 받는 중이다 → 넣을 곳은 플러그인 서버만. 모드(mods)는 인스턴스에 더해 모드 서버(Forge·Fabric 등)도 고를 수 있다.
export default function TargetDialog({ hit, kind, version, plugin, onClose }: { hit: Found; kind: FindKind; version?: PackVersion; plugin?: boolean; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const { list: instances } = useInstances();
  const { list: serverList } = useServers();
  // 서버는 "srv.<id>"라는 인스턴스처럼 보여 같은 규칙으로 맞춰 본다. 서버가 켜져 있거나 받는 중이면 Rust가 거부하므로 미리 이유를 보인다.
  const servers = useMemo(() => (kind === 'mods' ? serverList.filter((s) => (plugin ? isPluginLoader(s.loader) : !isPluginLoader(s.loader))) : []), [kind, plugin, serverList]);
  const busyServer = (i: Instance) => {
    const s = servers.find((x) => `srv.${x.id}` === i.id);
    return s && (s.state !== 'stopped' || s.installing) ? '서버를 끈 뒤에 받을 수 있어요' : '';
  };
  const list = useMemo(() => [...(plugin ? [] : instances), ...servers.map(serverAsInstance)], [plugin, instances, servers]);
  const [versions, setVersions] = useState<ModVersion[] | null>(version ? [version] : null); // 맞춰 볼 버전들 (특정 버전을 골랐으면 그것 하나)
  const [loadError, setLoadError] = useState('');
  const noun = findNoun(kind);
  const data = kind === 'datapacks'; // 데이터 팩은 인스턴스 안의 월드까지 고른다
  const world = kind === 'worlds'; // 월드는 saves에 풀어 넣는다 (CurseForge만)
  const [open, setOpen] = useState(''); // 월드를 펼친 인스턴스
  const [worlds, setWorlds] = useState<Record<string, InstWorld[] | 'error'>>({});

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  // 월드: 필터 없이 최근 버전 목록 하나 (받을 파일의 마인크래프트 버전만 보면 된다)
  useEffect(() => {
    if (version || !world) return;
    let stale = false;
    invoke<{ ok: boolean; error?: string; versions?: ModVersion[] }>('find_versions', { provider: hit.provider, kind, projectId: hit.id, mc: '', loader: '' })
      .catch((e) => ({ ok: false, error: String(e), versions: undefined }))
      .then((r) => {
        if (stale) return;
        if (r.ok) setVersions(r.versions ?? []);
        else setLoadError(r.error ?? '버전 목록을 받지 못했어요.');
      });
    return () => {
      stale = true;
    };
  }, [hit.provider, hit.id, kind, version, world]);

  // 모드·팩·데이터 팩: 필터 없는 목록은 최근 50개뿐이라 옛 버전 인스턴스의 파일이 빠진다. 인스턴스의 (마인크래프트 버전, 로더)마다 그 조건으로 따로 묻는다 (같은 조건은 한 번만).
  const keyOf = (i: Instance) => `${i.mcVersion}|${kind === 'mods' ? i.loader : ''}`;
  const [byKey, setByKey] = useState<Record<string, ModVersion[] | 'error'>>({});
  useEffect(() => {
    if (version || world) return;
    let stale = false;
    const keys = [...new Set(list.filter((i) => data || marketOk(i, kind)).map(keyOf))];
    keys.forEach((k) => {
      const [mc, loader] = k.split('|');
      invoke<{ ok: boolean; error?: string; versions?: ModVersion[] }>('find_versions', { provider: hit.provider, kind, projectId: hit.id, mc, loader: loader === 'vanilla' ? '' : loader })
        .catch((e) => ({ ok: false, error: String(e), versions: undefined }))
        .then((r) => {
          if (stale) return;
          setByKey((m) => ({ ...m, [k]: r.ok ? (r.versions ?? []) : 'error' }));
          if (!r.ok) setLoadError(r.error ?? '버전 목록을 받지 못했어요.');
        });
    });
    return () => {
      stale = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hit.provider, hit.id, kind, version, world, list]);
  // 이 인스턴스에 맞는 파일이 있는지: true / false / 아직 모름(undefined)
  const fitsOf = (i: Instance): boolean | undefined => {
    const v = byKey[keyOf(i)];
    if (!v) return undefined;
    if (v === 'error') return undefined;
    return v.some((x) => versionFits(x, i, kind));
  };

  // 월드: 받을 파일 하나(고른 버전, 없으면 가장 새 정식 버전)의 마인크래프트 버전과 인스턴스를 견줘 본다 (Rust도 같은 규칙으로 더 옛 버전은 거부한다)
  const cand = useMemo(() => version ?? versions?.find((v) => v.type === 'release') ?? versions?.[0] ?? null, [version, versions]);
  const wmc = useMemo(() => (cand ? worldMcOf(cand.mc) : null), [cand]);
  const modded = world && Boolean(cand?.loaders?.some((l) => ['forge', 'neoforge', 'fabric', 'quilt'].includes(l)));
  const [confirm, setConfirm] = useState<Instance | null>(null); // 월드의 버전이 달라서 한 번 더 묻는 인스턴스

  // 줄마다: 넣을 수 없는 이유 (넣을 수 있으면 '')
  const reasonOf = (i: Instance): string => {
    if (world) {
      if (versions && !cand) return '받을 수 있는 파일이 없어요';
      return cand && worldFit(wmc, i.mcVersion) === 'older' ? '이 월드보다 옛 버전이에요' : '';
    }
    const busy = busyServer(i);
    if (busy) return busy;
    if (!data && !marketOk(i, kind)) return i.managed ? '서버가 모드를 정해요' : '모드 로더가 없어요';
    const fits = version ? (data ? version.mc.includes(i.mcVersion) : versionFits(version, i, kind)) : fitsOf(i);
    if (fits === false) return version ? '이 버전은 이 인스턴스에 맞지 않아요' : '이 버전에 맞는 파일이 없어요';
    return '';
  };
  // 월드 줄 아래 글자: 같은 버전인지
  const worldNote = (i: Instance) => {
    const fit = worldFit(wmc, i.mcVersion);
    return fit === 'same' ? '월드와 같은 버전' : fit === 'newer' ? '월드보다 새 버전 · 넣기 전에 한 번 더 물어요' : fit === 'unknown' ? '월드 버전을 알 수 없어요' : '';
  };

  const rows = useMemo(() => {
    const last = saved(lastKey, '');
    const order = { same: 0, newer: 1, unknown: 2, older: 3 };
    const rank = (i: Instance) => (reasonOf(i) ? 4 : world ? order[worldFit(wmc, i.mcVersion)] : 0);
    return [...list]
      .map((i) => ({ i, reason: reasonOf(i) }))
      .sort((a, b) => rank(a.i) - rank(b.i) || Number(b.i.id === last) - Number(a.i.id === last) || byRecent(a.i, b.i));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [list, versions, byKey, kind, version, wmc]);

  // 고르면 받기를 시작하고, 그 인스턴스의 해당 칸(모드·셰이더 팩·리소스 팩, 데이터 팩·월드는 월드 칸)으로 가서 "받는 중" 줄로 보여 준다 (lib/instances/contentTasks)
  const put = async (i: Instance, into?: InstWorld) => {
    keep(lastKey, i.id);
    startContentTask({ provider: hit.provider, instId: i.id, kind, projectId: hit.id, title: hit.title, icon: hit.icon, versionId: world ? cand?.id : version?.id, world: into?.name, worldTitle: into?.title });
    await closeDialog(dialog.current!);
    if (i.id.startsWith('srv.')) openServers(i.id.slice(4), 'mods');
    else openInstanceManage(i.id, data || world ? 'worlds' : kind);
  };

  // 데이터 팩: 인스턴스를 누르면 그 아래에 월드 목록을 펼친다 (월드를 고르면 받기 시작). 월드: 버전이 같지 않으면 먼저 확인을 받는다.
  const pick = (i: Instance) => {
    if (world) return worldFit(wmc, i.mcVersion) === 'same' ? void put(i) : setConfirm(i);
    if (!data) return void put(i);
    setOpen(open === i.id ? '' : i.id);
    if (worlds[i.id]) return;
    invoke<InstWorldsResult>('inst_worlds_list', { id: i.id })
      .then((r) => setWorlds((w) => ({ ...w, [i.id]: r.ok ? (r.worlds ?? []) : 'error' })))
      .catch(() => setWorlds((w) => ({ ...w, [i.id]: 'error' })));
  };

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog" aria-labelledby="target-title" onClose={() => afterFade(dialog.current, onClose)}>
      <div className="notice-dialog-body">
        <h2 id="target-title">{josa(`'${hit.title}'`, '을/를')} 어느 {plugin ? '서버' : '인스턴스'}에 넣을까요?</h2>
        {version && <p className="versions">{version.number || version.name} 버전을 받아요.</p>}
        {data && <p className="versions">인스턴스를 누르면 월드를 고를 수 있어요. 데이터 팩은 월드마다 넣어요.</p>}
        {world && wmc && <p className="versions">이 월드는 마인크래프트 {wmc}용이에요.</p>}
        {modded && <p className="versions td-warn">모드로 만든 월드예요. 같은 모드가 없으면 모드 블록이 사라져요.</p>}
        {confirm && (
          <div className="td-confirm" role="alertdialog" aria-label="월드를 넣기 전에 확인">
            <p>
              {wmc
                ? `이 월드는 ${wmc}용이에요. 열면 ${confirm.mcVersion}(으)로 바뀌고, 그 뒤에는 옛 버전에서 열 수 없어요. 맵의 장치가 다르게 움직일 수 있어요.`
                : '월드의 마인크래프트 버전을 알 수 없어요. 열어 보고 이상하면 백업에서 되돌리세요.'}
            </p>
            <div>
              <button type="button" className="secondary-button" onClick={() => setConfirm(null)}>
                취소
              </button>
              <button type="button" className="outline-button inst-primary" onClick={() => put(confirm)}>
                그래도 '{confirm.name}'에 넣기
              </button>
            </div>
          </div>
        )}
        {(world ? versions === null : !version && list.some((i) => (data || marketOk(i, kind)) && !byKey[keyOf(i)])) && !loadError && <p className="versions">맞는 인스턴스를 확인하는 중…</p>}
        {loadError && <p className="versions bad" role="alert">{loadError}</p>}
        {!list.length ? (
          <div className="td-empty">
            <p className="versions">{plugin ? '플러그인 서버가 없어요. 내 서버에서 Paper 같은 플러그인 서버를 먼저 만들어야 플러그인을 넣을 수 있어요.' : `인스턴스가 없어요. 먼저 만들어야 ${josa(noun, '을/를')} 넣을 수 있어요.`}</p>
            <button
              type="button"
              className="outline-button"
              onClick={async () => {
                await closeDialog(dialog.current!);
                if (plugin) openServers();
                else openNewInstance('create');
              }}
            >
              {plugin ? '내 서버로 가기' : '새 인스턴스 만들기'}
            </button>
          </div>
        ) : (
          <ul className="td-list">
            {rows.map(({ i, reason }) => (
              <li key={i.id}>
                <button type="button" className="td-row" disabled={Boolean(reason)} title={reason || `${plugin ? '이 서버' : '이 인스턴스'}에 ${josa(plugin ? '플러그인' : noun, '을/를')} 받아요`} aria-expanded={data ? open === i.id : undefined} onClick={() => pick(i)}>
                  <InstIcon icon={i.icon} server={Boolean(i.managed) || i.id.startsWith('srv.')} name={i.name} />
                  <span>
                    <strong title={i.name}>{i.name}</strong>
                    <small>{reason || [i.mcVersion, i.loader === 'vanilla' ? '' : loaderLabel(i.loader), world ? worldNote(i) : ''].filter(Boolean).join(' · ')}</small>
                  </span>
                </button>
                {data && open === i.id && (
                  <ul className="td-worlds" aria-label={`${i.name}의 월드`}>
                    {!worlds[i.id] && <li className="versions">월드를 읽는 중…</li>}
                    {worlds[i.id] === 'error' && <li className="versions bad">월드 목록을 읽지 못했어요.</li>}
                    {Array.isArray(worlds[i.id]) && !(worlds[i.id] as InstWorld[]).length && <li className="versions">월드가 없어요. 게임에서 월드를 한 번 만들고 오세요.</li>}
                    {Array.isArray(worlds[i.id]) &&
                      (worlds[i.id] as InstWorld[]).map((w) => (
                        <li key={w.name}>
                          <button type="button" className="td-world" title={`'${worldLabel(w.title, w.name)}' 월드에 넣어요`} onClick={() => put(i, w)}>
                            {w.title}
                            {w.title !== w.name && <small>{worldFolder(w)}</small>}
                          </button>
                        </li>
                      ))}
                  </ul>
                )}
              </li>
            ))}
          </ul>
        )}
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => closeDialog(dialog.current!)}>
            닫기
          </button>
        </div>
      </div>
    </dialog>
  );
}
