import { instanceChanged, openFind, openInstance, openInstanceManage, playInstance, type NewInstanceKind } from '../lib/playFlow';
// 모든 인스턴스 화면: 인스턴스 목록(카드), 새 인스턴스 만들기(버전·모드 로더 고르기), 모드팩 찾기(Modrinth·CurseForge)·파일 불러오기.
// 이 화면은 처음부터 React로 만들었다 .
import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { PROVIDER_LABEL, loaderLabel, type Instance, type Installing, type ListResult, type Manual, type PackState, type UpdateInfo } from './instances/types';
import { AskDialog, CardMenu, InstallProgress, type Ask } from './instances/parts';
import { CreateDialog } from './instances/CreateDialog';
import { defaultTab } from './instances/InstanceTabs';
import { useFileDrop } from './instances/useFileDrop';
import AccountCard from '../components/AccountCard';

// ---- 화면 ----
export default function InstancesPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const [list, setList] = useState<Instance[]>([]);
  const [current, setCurrent] = useState('');
  const [noteState, setNoteState] = useState({ text: '', bad: false }); // bad: 실패 안내면 위험 색으로
  const setNote = useCallback((text: string, bad = false) => setNoteState({ text, bad }), []);
  const note = noteState.text;
  const [creating, setCreating] = useState(false);
  const [installing, setInstalling] = useState<Installing | null>(null); // 지금 설치 중인 모드팩 (카드에 진행 막대를 그린다)
  const installingId = useRef<string | null>(null);
  const [busy, setBusy] = useState(false);
  // 직접 받을 파일 안내 칸: 어느 인스턴스의 것인지와 아직 못 받은 파일들
  const [manual, setManual] = useState<{ id: string; name: string; items: Manual[]; note: string } | null>(null);
  const [updates, setUpdates] = useState<Record<string, UpdateInfo>>({});
  const importRef = useRef<() => void>(() => {}); // ＋ 메뉴의 '파일 불러오기' (아래 importFile을 가리킨다)
  const [ask, setAsk] = useState<Ask | null>(null); // 지금 띄운 확인·이름 묻기 창
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));

  const apply = useCallback((r: ListResult) => {
    if (!r.ok) return setNote(r.error ?? '문제가 생겼어요.', true);
    setList(r.instances ?? []);
    setCurrent(r.active ?? '');
    setNote('');
    window.dispatchEvent(new Event('mylauncher:instances')); // 왼쪽 줄의 인스턴스 아이콘 목록도 다시 읽는다
  }, [setNote]);

  const reload = useCallback(async () => {
    if (!inTauri) return;
    try {
      apply(await invoke<ListResult>('instances_list'));
    } catch (e) {
      setNote(String(e), true);
    }
  }, [apply, setNote]);

  useEffect(() => registerRefresh('instances', reload), [registerRefresh, reload]);
  // 왼쪽 줄 ＋ 메뉴: 고른 창을 띄운다
  useEffect(() => {
    const newInstance = (e: Event) => {
      const kind = (e as CustomEvent<NewInstanceKind>).detail;
      if (kind === 'create') setCreating(true);
      else if (kind === 'import') importRef.current();
    };
    window.addEventListener('mylauncher:new-instance', newInstance);
    // 찾기 화면에서 모드팩 설치를 시작했다: 인스턴스가 만들어지기 전까지 임시 카드에 진행 막대를 그린다
    const packStarted = (e: Event) => setInstalling((cur) => cur ?? { id: null, name: (e as CustomEvent<string>).detail, text: '준비하는 중', percent: null, detail: '' });
    window.addEventListener('mylauncher:pack-started', packStarted);
    return () => {
      window.removeEventListener('mylauncher:new-instance', newInstance);
      window.removeEventListener('mylauncher:pack-started', packStarted);
    };
  }, []);
  // 고른 인스턴스가 바뀌면(선택·지우기 등) 홈 화면도 그 인스턴스로 맞춘다. 처음 읽었을 때는 홈이 이미 알고 있으니 건너뛴다.
  const lastCurrent = useRef('');
  useEffect(() => {
    if (lastCurrent.current && current && lastCurrent.current !== current) instanceChanged();
    if (current) lastCurrent.current = current;
  }, [current]);
  useEffect(() => {
    if (active) reload();
  }, [active, reload]);

  // 모드팩 설치 진행 알림
  useEffect(() => {
    if (!inTauri) return;
    const stop = listen<PackState>('packs:state', (e) => {
      const s = e.payload;
      setBusy(s.state === 'running');
      if (s.state === 'running') {
        const id = s.instanceId ?? null;
        // 인스턴스가 방금 만들어졌으면 목록을 다시 읽어 카드를 띄운다
        if (id && installingId.current !== id) reload();
        installingId.current = id;
        setInstalling({ id, name: s.name ?? '모드팩', text: s.text ?? '받는 중', percent: s.percent ?? null, detail: s.detail ?? '' });
        setNote('');
        return;
      }
      installingId.current = null;
      setInstalling(null);
      if (s.state === 'error') {
        // 만들다 만 인스턴스 카드가 남지 않게 목록을 다시 읽고, 그 뒤에 이유를 보여 준다 (목록을 읽으면 안내 글이 지워져서)
        const why = s.error?.includes('취소') ? '모드팩 설치를 취소했어요.' : `모드팩 설치 실패: ${s.error ?? ''}`;
        reload().then(() => setNote(why, !s.error?.includes('취소')));
      }
      if (s.state === 'done') {
        // 게임까지 받았으면 바로 플레이할 수 있다. 게임을 못 받았으면(취소·오류) 이유를 같이 알린다.
        const doneNote = s.result?.gameNote ? `모드팩 설치 완료: ${s.result.name}. ${s.result.gameNote}` : `모드팩 설치 완료: ${s.result?.name ?? ''}. 게임도 받아서 바로 플레이할 수 있어요.`;
        if (s.result?.manual?.length) setManual({ id: s.result.instanceId, name: s.result.name, items: s.result.manual, note: '' });
        setUpdates({});
        reload().then(() => setNote(doneNote)); // 목록을 다시 읽으면 안내 글이 지워지므로, 읽은 뒤에 보여 준다
        instanceChanged(); // 고른 인스턴스의 모드팩이 바뀌었을 수 있다 (홈의 버전·새 버전 표시)
      }
    });
    return () => {
      stop.then((f) => f());
    };
  }, [reload, setNote]);

  const checked = useRef(new Set<string>());
  useEffect(() => {
    if (!active || busy) return;
    for (const i of list) {
      const key = `${i.id}:${i.managed ? 'server' : (i.source?.versionId ?? '')}`;
      if ((!i.managed && (!i.source || i.source.provider === 'file')) || checked.current.has(key)) continue;
      checked.current.add(key);
      // 서버 인스턴스는 서버 모드 목록과, 모드팩 인스턴스는 모드팩의 새 버전과 비교한다
      invoke<UpdateInfo>(i.managed ? 'server_update_check' : 'packs_check_update', i.managed ? { force: false } : { id: i.id })
        .then((r) => r.ok && r.hasUpdate && setUpdates((u) => ({ ...u, [i.id]: r })))
        .catch(() => {});
    }
  }, [active, busy, list]);

  // 다운로드 폴더에서 찾아 가져온다. 다 가져오면 칸을 닫는다.
  const importManual = useCallback(
    async (id: string) => {
      const r = await invoke<{ ok: boolean; error?: string; imported?: string[]; remaining?: Manual[] }>('packs_manual_import', { id });
      if (!r.ok) return setManual((m) => (m && m.id === id ? { ...m, note: r.error ?? '가져오지 못했어요.' } : m));
      const got = r.imported ?? [];
      const left = r.remaining ?? [];
      if (got.length) reload();
      if (!left.length) {
        setManual((m) => (m && m.id === id ? null : m));
        setNote('직접 받을 파일을 모두 가져왔어요.');
        return;
      }
      setManual((m) => (m && m.id === id ? { ...m, items: left, note: got.length ? `가져옴: ${got.join(', ')}` : m.note } : m));
    },
    [reload, setNote],
  );
  // 안내 칸이 열려 있는 동안 3초마다 다운로드 폴더를 확인한다
  const manualId = manual?.id;
  useEffect(() => {
    if (!active || !manualId) return;
    const t = setInterval(() => importManual(manualId), 3000);
    return () => clearInterval(t);
  }, [active, manualId, importManual]);

  const openManual = async (i: Instance) => {
    const r = await invoke<{ ok: boolean; remaining?: Manual[] }>('packs_manual_list', { id: i.id });
    if (r.ok && r.remaining?.length) setManual({ id: i.id, name: i.name, items: r.remaining, note: '' });
  };

  // 카드·관리 화면의 '플레이': 그 인스턴스로 바꾸고 홈으로 가서 바로 시작한다 (로그인·받기 안내는 홈의 플레이 바가 맡는다)
  const playWith = async (id: string) => {
    const error = await playInstance(id);
    if (error) setNote(error, true);
  };
  // ⋯ 메뉴의 '이 인스턴스로 바꾸기': 게임은 켜지 않고 고르기만 한다 (홈의 버전 줄·서버 모드 화면이 따라간다)
  const selectOnly = async (id: string) => {
    const r = await invoke<ListResult>('instance_select', { id });
    apply(r);
  };

  const remove = async (i: Instance) => {
    const ok = await askUser({ title: `'${i.name}' 인스턴스를 지울까요?`, text: '인스턴스 폴더를 월드·모드·스크린샷과 함께 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.', okLabel: '휴지통으로 보내기', danger: true });
    if (ok === null) return;
    const r = await invoke<ListResult>('instance_delete', { id: i.id });
    apply(r);
    if (r.ok) setNote(`'${i.name}'을(를) 휴지통으로 보냈어요.`);
  };

  const rename = async (i: Instance) => {
    const name = await askUser({ title: '이름 바꾸기', text: '', okLabel: '바꾸기', input: i.name });
    if (name && name.trim()) apply(await invoke<ListResult>('instance_rename', { id: i.id, name }));
  };

  const checkUpdate = async (i: Instance) => {
    setUpdates((u) => ({ ...u, [i.id]: { ok: true } }));
    const r = await (i.managed ? invoke<UpdateInfo>('server_update_check', { force: true }) : invoke<UpdateInfo>('packs_check_update', { id: i.id }));
    setUpdates((u) => ({ ...u, [i.id]: r }));
    if (!r.ok) setNote(r.error ?? '확인하지 못했어요.', true);
    else if (!r.hasUpdate) setNote(i.managed ? `'${i.name}'의 서버 모드는 모두 최신이에요.` : `'${i.name}' 모드팩은 최신이에요.`);
  };

  const updatePack = async (i: Instance, versionId: string) => {
    const ok = await askUser({ title: `'${i.name}' 모드팩을 업데이트할까요?`, text: '모드팩의 모드와 설정 파일이 새 버전으로 바뀌어요. 월드는 그대로 둬요.', okLabel: '업데이트' });
    if (ok === null) return;
    const r = await invoke<{ ok: boolean; error?: string }>('packs_update', { id: i.id, versionId });
    if (!r.ok) setNote(r.error ?? '시작하지 못했어요.', true); // 진행 상황은 이 화면의 카드에 보인다
  };

  const importFile = async () => {
    const r = await invoke<{ ok: boolean; error?: string; canceled?: boolean }>('packs_import_file');
    if (!r.ok && !r.canceled) setNote(r.error ?? '불러오지 못했어요.', true);
  };

  importRef.current = importFile;

  // 타일 그림: 인스턴스 아이콘, 없으면 홈 사진 중 하나 (id로 늘 같은 사진)
  const tileArt = (i: Instance) => i.icon ?? (i.managed ? 'images/home/1.webp' : `images/home/${(Array.from(i.id).reduce((n, c) => n + c.charCodeAt(0), 0) % 6) + 1}.webp`);
  // 타일을 누르면 그 인스턴스를 고르고 홈(첫 화면)을 연다
  const openTile = async (i: Instance) => {
    const err = await openInstance(i.id);
    if (err) setNote(err, true);
  };

  // 카드의 "관리": 그 인스턴스를 고르고 인스턴스 화면(홈)의 탭을 연다
  const openManage = async (i: Instance) => {
    const err = await openInstanceManage(i.id, defaultTab(i));
    if (err) setNote(err, true);
  };

  // 모드팩 파일(.mrpack, .zip)을 화면 위로 끌어다 놓으면 새 모드팩 인스턴스로 설치한다. 관리 화면·창이 열려 있을 때는 그쪽이 받는다.
  const onDropPack = useCallback(
    async (paths: string[]) => {
      const packs = paths.filter((p) => /\.(zip|mrpack)$/i.test(p));
      if (!packs.length) return setNote('모드팩 파일(.mrpack, .zip)만 끌어다 놓을 수 있어요.', true);
      if (busy) return setNote('다른 것을 받는 중이에요. 끝난 뒤 다시 놓아 주세요.', true);
      const r = await invoke<{ ok: boolean; error?: string }>('packs_import_path', { path: packs[0] });
      if (!r.ok) return setNote(r.error ?? '불러오지 못했어요.', true);
      if (packs.length > 1) setNote('모드팩은 한 번에 하나씩 설치해요. 첫 번째 파일만 불러왔어요.');
    },
    [busy, setNote],
  );
  const dragging = useFileDrop(active && !creating && !ask, onDropPack);

  return (
    <section className={`page inst-page${dragging ? " dragging" : ""}`} data-page="instances" hidden={!active}>
      <h1 className="me-title">내 자료</h1>
      <div className="me-layout">
      <AccountCard />
      <div className="inst-list-view">
      <div className="me-head">
        <div>
          <h2>모든 인스턴스 <small>{list.length}개</small></h2>
          <p className="versions">인스턴스는 따로 노는 마인크래프트 한 벌이에요. 버전·모드 로더마다 월드·모드·설정을 따로 둬요.</p>
        </div>
        <div className="page-head-actions">
          <button className="outline-button" type="button" onClick={() => openFind({ kind: 'modpacks' })} disabled={busy}>
            모드팩 마켓
          </button>
          <button className="outline-button" type="button" onClick={importFile} disabled={busy} title="받아 둔 .mrpack·.zip 모드팩 파일로 만들어요. 창 위로 끌어다 놓아도 돼요.">
            파일 불러오기
          </button>
          <button className="outline-button" type="button" onClick={() => setCreating(true)} disabled={busy}>
            + 새 인스턴스
          </button>
        </div>
      </div>
      <p className={`versions inst-page-note${noteState.bad ? ' bad' : ''}`} role="status" hidden={!note}>
        {note}
      </p>
      {manual && (
        <div className="card inst-manual">
          <h2>
            {manual.name}: 직접 받아야 하는 파일 {manual.items.length}개
          </h2>
          <p className="versions">만든 사람이 런처에서 받는 것을 막아 둔 파일이에요. 페이지에서 받기만 하면 다운로드 폴더에서 찾아 자동으로 넣어 드려요. (이 칸이 열려 있는 동안 3초마다 확인해요)</p>
          <ul>
            {manual.items.map((m) => (
              <li key={m.name}>
                <span className="inst-mono">
                  {m.folder}/{m.name}
                </span>
                {m.url && (
                  <button className="link-button" type="button" onClick={() => invoke('packs_open_link', { url: m.url })}>
                    페이지 열기
                  </button>
                )}
                {m.sourceUrl && (
                  <button className="link-button" type="button" onClick={() => invoke('packs_open_link', { url: m.sourceUrl })}>
                    만든 사람 GitHub
                  </button>
                )}
              </li>
            ))}
          </ul>
          <p className="versions" role="status">
            {manual.note}
          </p>
          <div className="inst-actions">
            <button className="outline-button inst-primary" type="button" onClick={() => invoke('packs_manual_open_all', { id: manual.id })}>
              페이지 모두 열기
            </button>
            <button className="outline-button" type="button" onClick={() => importManual(manual.id)}>
              지금 가져오기
            </button>
            <button className="secondary-button" type="button" onClick={() => setManual(null)}>
              닫기
            </button>
          </div>
        </div>
      )}
      {/* 인스턴스 타일 (CurseForge 앱처럼): 큰 그림 + 오른쪽 위 로더·버전 꼬리표, 아래 이름·출처. 누르면 그 인스턴스 화면, 그림 위 ▶는 바로 플레이 */}
      <div className="inst-tiles">
        {list.map((i) => {
          const up = updates[i.id];
          const fromPack = i.source && i.source.provider !== 'file';
          const sub = i.managed ? '서버 모드 자동 관리' : fromPack ? `${PROVIDER_LABEL[i.source!.provider] ?? i.source!.provider} 모드팩 · ${i.source!.versionName}` : '직접 만든 인스턴스';
          const busyHere = installing?.id === i.id;
          return (
            <article key={i.id} className={`inst-tile${i.id === current ? ' selected' : ''}`} aria-current={i.id === current ? 'true' : undefined}>
              <button type="button" className="inst-tile-art" title={`'${i.name}' 열기`} onClick={() => openTile(i)}>
                <img src={tileArt(i)} alt="" loading="lazy" draggable={false} />
                <span className="inst-tile-badges">
                  {i.loader !== 'vanilla' && (
                    <span className="inst-tile-badge" title={`${loaderLabel(i.loader)} ${i.loaderVersion}`}>
                      {loaderLabel(i.loader)}
                    </span>
                  )}
                  <span className="inst-tile-badge">
                    <span className="icon" aria-hidden="true">
                      {'\uE7FC'}
                    </span>
                    {i.mcVersion}
                  </span>
                </span>
                {i.id === current && <span className="inst-tile-current">선택됨</span>}
                {!busyHere && (
                  <span
                    className="inst-tile-play"
                    role="button"
                    tabIndex={-1}
                    title="이 인스턴스로 바로 플레이"
                    onClick={(e) => {
                      e.stopPropagation();
                      if (!busy) playWith(i.id);
                    }}
                  >
                    <span className="icon" aria-hidden="true">
                      {'\uE768'}
                    </span>
                  </span>
                )}
              </button>
              {busyHere && installing && (
                <div className="inst-tile-progress">
                  <InstallProgress p={installing} />
                </div>
              )}
              <div className="inst-tile-info">
                <div className="inst-tile-text">
                  <strong title={i.name}>{i.name}</strong>
                  <span title={sub}>{sub}</span>
                </div>
                <CardMenu
                  items={[
                    { label: '플레이', disabled: busy, onClick: () => playWith(i.id) },
                    { label: '관리', onClick: () => openManage(i) },
                    ...(i.id === current ? [] : [{ label: '이 인스턴스로 바꾸기', disabled: busy, onClick: () => selectOnly(i.id) }]),
                    ...(i.managed || fromPack ? [{ label: '업데이트 확인', disabled: busy, onClick: () => checkUpdate(i) }] : []),
                    { label: '폴더 열기', onClick: () => invoke('instance_open_folder', { id: i.id }) },
                    { label: '이름 바꾸기', onClick: () => rename(i) },
                    ...(i.locked ? [] : [{ label: '지우기', danger: true, disabled: busy, onClick: () => remove(i) }]),
                  ]}
                />
              </div>
              {(up?.hasUpdate || i.manualCount > 0 || (!i.installed && !busyHere)) && (
                <div className="inst-tile-notes">
                  {up?.hasUpdate && i.managed && <span className="ichip accent">새 서버 모드 {up.serverCount ?? 0}개</span>}
                  {up?.hasUpdate && !i.managed && up.latest && (
                    <button type="button" className="ichip accent" disabled={busy} onClick={() => updatePack(i, up.latest!.id)}>
                      모드팩 {up.latest.number ?? up.latest.name ?? '새 버전'} 업데이트
                    </button>
                  )}
                  {i.manualCount > 0 && (
                    <button type="button" className="ichip" onClick={() => openManual(i)}>
                      직접 받을 파일 {i.manualCount}개
                    </button>
                  )}
                  {!i.installed && !busyHere && <span className="ichip">처음 실행 때 받아요</span>}
                </div>
              )}
            </article>
          );
        })}
        {/* 아직 인스턴스가 만들어지기 전(모드팩 정보를 받는 중)에는 임시 타일에 진행 막대를 그린다 */}
        {installing && !list.some((i) => i.id === installing.id) && (
          <article className="inst-tile">
            <div className="inst-tile-art placeholder">
              <img src="images/home/3.webp" alt="" draggable={false} />
            </div>
            <div className="inst-tile-progress">
              <InstallProgress p={installing} />
            </div>
            <div className="inst-tile-info">
              <div className="inst-tile-text">
                <strong>{installing.name}</strong>
                <span>설치하는 중</span>
              </div>
            </div>
          </article>
        )}
      </div>
      </div>
      </div>
      <CreateDialog open={creating} onClose={() => setCreating(false)} onCreated={apply} />

      <AskDialog ask={ask} onDone={() => setAsk(null)} />
      {dragging && <div className="inst-drop-hint" role="status">놓으면 모드팩 인스턴스로 추가돼요 (.mrpack, .zip)</div>}
    </section>
  );
}
