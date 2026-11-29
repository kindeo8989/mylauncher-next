import { instanceChanged, playInstance, type NewInstanceKind } from '../lib/playFlow';
// 인스턴스 화면: 인스턴스 목록, 새 인스턴스 만들기(버전·모드 로더 고르기), 모드팩 찾기(Modrinth·CurseForge)·파일 불러오기.
// 이 화면은 처음부터 React로 만들었다 .
import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { PROVIDER_LABEL, loaderLabel, type Instance, type Installing, type ListResult, type Manual, type PackState, type UpdateInfo } from './instances/types';
import { AskDialog, CardMenu, InstIcon, InstallProgress, type Ask } from './instances/parts';
import { CreateDialog } from './instances/CreateDialog';
import { PackDialog } from './instances/PackDialog';
import { ManageView, defaultTab, type ManageTab } from './instances/ManageView';
import { useFileDrop } from './instances/useFileDrop';

// ---- 화면 ----
export default function InstancesPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const [list, setList] = useState<Instance[]>([]);
  const [current, setCurrent] = useState('');
  const [noteState, setNoteState] = useState({ text: '', bad: false }); // bad: 실패 안내면 위험 색으로
  const setNote = useCallback((text: string, bad = false) => setNoteState({ text, bad }), []);
  const note = noteState.text;
  const [creating, setCreating] = useState(false);
  const [finding, setFinding] = useState(false);
  const [manageId, setManageId] = useState<string | null>(null); // 관리 화면을 연 인스턴스 (없으면 목록)
  const [manageTab, setManageTab] = useState<ManageTab>('version');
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
  // 다른 화면이 관리 화면을 열어 달라고 보낸다: 설정 화면의 "인스턴스 설정 열기", 서버 모드 화면의 "모드 관리" 등
  useEffect(() => {
    const openSettings = (e: Event) => {
      setManageTab('settings');
      setManageId((e as CustomEvent<string>).detail);
    };
    const open = (e: Event) => {
      const d = (e as CustomEvent<{ id: string; tab: ManageTab }>).detail;
      setManageTab(d.tab);
      setManageId(d.id);
    };
    // 왼쪽 줄 ＋ 메뉴: 목록으로 돌아가서 고른 창을 띄운다
    const newInstance = (e: Event) => {
      const kind = (e as CustomEvent<NewInstanceKind>).detail;
      setManageId(null);
      if (kind === 'create') setCreating(true);
      else if (kind === 'pack') setFinding(true);
      else if (kind === 'import') importRef.current();
    };
    window.addEventListener('mylauncher:open-instance-settings', openSettings);
    window.addEventListener('mylauncher:open-instance', open);
    window.addEventListener('mylauncher:new-instance', newInstance);
    return () => {
      window.removeEventListener('mylauncher:open-instance-settings', openSettings);
      window.removeEventListener('mylauncher:open-instance', open);
    window.removeEventListener('mylauncher:new-instance', newInstance);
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
  // 다른 화면으로 떠나면 관리 화면은 닫는다 (다시 오면 인스턴스 목록이 보인다). 설정 화면의 "인스턴스 설정 열기"는 떠나 있는 동안 열 곳을 정해 두므로 영향이 없다.
  useEffect(() => {
    if (!active) setManageId(null);
  }, [active]);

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

  const managedInst = manageId ? list.find((i) => i.id === manageId) : undefined; // 지워졌으면 목록으로 돌아간다
  const openManage = (id: string, tab: ManageTab) => {
    setManageTab(tab);
    setManageId(id);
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
  const dragging = useFileDrop(active && !managedInst && !creating && !finding && !ask, onDropPack);

  return (
    <section className={`page inst-page${dragging ? " dragging" : ""}`} data-page="instances" hidden={!active}>
      {!managedInst && (
      <div className="inst-list-view">
      <div className="page-head">
        <div>
          <h1>인스턴스</h1>
          <p className="page-sub">인스턴스는 따로 노는 마인크래프트 한 벌이에요. 버전·모드 로더마다 월드·모드·설정을 따로 둬요.</p>
        </div>
        <div className="page-head-actions">
          <button className="outline-button" type="button" onClick={() => setFinding(true)} disabled={busy}>
            모드팩 찾기
          </button>
          <button className="outline-button" type="button" onClick={importFile} disabled={busy} title="받아 둔 .mrpack·.zip 모드팩 파일로 만들어요. 창 위로 끌어다 놓아도 돼요.">
            파일 불러오기
          </button>
          <button className="outline-button" type="button" onClick={() => setCreating(true)} disabled={busy}>
            + 직접 만들기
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
      <div className="inst-grid">
        {list.map((i) => {
          const up = updates[i.id];
          // 상태는 색 배지 대신 회색 글자 한 줄로 (색은 '모드팩 새 버전' 하나만)
          const meta = [
            i.managed ? '서버 모드 자동 관리' : '',
            i.source && i.source.provider !== 'file' ? `${PROVIDER_LABEL[i.source.provider] ?? i.source.provider} ${i.source.versionName}` : '',
            i.installed || installing?.id === i.id ? '' : '처음 실행 때 설치',
            i.manualCount > 0 ? `직접 받을 파일 ${i.manualCount}개` : '',
          ].filter(Boolean);
          return (
            <article key={i.id} className={`card inst-card${i.managed ? ' inst-card-server' : ''}${i.id === current ? ' selected' : ''}`} aria-current={i.id === current ? 'true' : undefined}>
              <div className="inst-card-head">
                <InstIcon icon={i.icon} server={Boolean(i.managed)} name={i.name} />
                <div className="inst-card-title">
                  <span className="inst-card-name">
                    <strong>{i.name}</strong>
                    {i.id === current && <span className="chip inst-current-chip">선택됨</span>}
                  </span>
                  <span className="versions">
                    마인크래프트 {i.mcVersion} · {i.loader === 'vanilla' ? '바닐라' : `${loaderLabel(i.loader)} ${i.loaderVersion}`}
                  </span>
                </div>
              </div>
              {(meta.length > 0 || up?.hasUpdate) && (
                <div className="inst-meta">
                  {meta.length > 0 && <span className="versions">{meta.join(' · ')}</span>}
                  {up?.hasUpdate && i.managed && (
                    <span className="chip accent">
                      새로 받을 서버 모드 {up.serverCount ?? 0}개{up.serverBytes ? ` · ${(up.serverBytes / 1024 / 1024).toFixed(1)}MB` : ''}
                    </span>
                  )}
                  {up?.hasUpdate && !i.managed && <span className="chip accent">모드팩 새 버전 {up.latest?.number ?? up.latest?.name ?? ''}</span>}
                  {up?.hasUpdate && !i.managed && up.latest && (
                    <button className="link-button" type="button" onClick={() => updatePack(i, up.latest!.id)} disabled={busy}>
                      업데이트
                    </button>
                  )}
                  {i.manualCount > 0 && (
                    <button className="link-button" type="button" onClick={() => openManual(i)}>
                      파일 받기
                    </button>
                  )}
                </div>
              )}
              {installing?.id === i.id && <InstallProgress p={installing} />}
              <div className="inst-actions" hidden={installing?.id === i.id}>
                {/* 플레이: 이 인스턴스로 바꾸고 바로 시작한다. 주황 바탕은 지금 고른 카드에만 (어느 것이 골라졌는지 한눈에) */}
                <button className={i.id === current ? 'outline-button inst-primary' : 'outline-button'} type="button" title="이 인스턴스로 게임을 시작해요" onClick={() => playWith(i.id)} disabled={busy}>
                  플레이
                </button>
                <button className="outline-button" type="button" title="모드·세계·설정 등을 관리해요" onClick={() => openManage(i.id, defaultTab(i))}>
                  관리
                </button>
                <span className="inst-tools">
                  {/* 업데이트 확인: 글자 버튼이면 카드마다 버튼 줄이 두 줄이 되어 들쭉날쭉해서, 다른 도구처럼 아이콘으로 */}
                  {(i.managed || (i.source && i.source.provider !== 'file')) && !up?.hasUpdate && (
                    <button className="icon-button" type="button" title="업데이트 확인" aria-label="업데이트 확인" onClick={() => checkUpdate(i)} disabled={busy}>
                      <span className="icon" aria-hidden="true">
                        {''}
                      </span>
                    </button>
                  )}
                  <CardMenu
                    items={[
                      ...(i.id === current ? [] : [{ label: '이 인스턴스로 바꾸기', disabled: busy, onClick: () => selectOnly(i.id) }]),
                      { label: '폴더 열기', onClick: () => invoke('instance_open_folder', { id: i.id }) },
                      { label: '이름 바꾸기', onClick: () => rename(i) },
                      ...(i.locked ? [] : [{ label: '지우기', danger: true, disabled: busy, onClick: () => remove(i) }]),
                    ]}
                  />
                </span>
              </div>
            </article>
          );
        })}
        {/* 아직 인스턴스가 만들어지기 전(모드팩 정보를 받는 중)에는 임시 카드에 진행 막대를 그린다 */}
        {installing && !list.some((i) => i.id === installing.id) && (
          <article className="card inst-card">
            <div className="inst-card-head">
              <InstIcon icon={null} />
              <div className="inst-card-title">
                <strong>{installing.name}</strong>
                <span className="versions">설치하는 중</span>
              </div>
            </div>
            <InstallProgress p={installing} />
          </article>
        )}
      </div>
      </div>)}
      {managedInst && (
        <ManageView
          inst={managedInst}
          tab={manageTab}
          onTab={setManageTab}
          onBack={() => setManageId(null)}
          onPlay={() => playInstance(managedInst.id)}
          busy={busy}
          askUser={askUser}
          onChanged={(r) => {
            apply(r);
            if (managedInst.id === current) instanceChanged(); // 고른 인스턴스의 버전이 바뀌었으니 홈의 버전 줄도 맞춘다
          }}
        />
      )}
      <CreateDialog open={creating} onClose={() => setCreating(false)} onCreated={apply} />
      <PackDialog open={finding} onClose={() => setFinding(false)} onStarted={(title) => setInstalling({ id: null, name: title, text: '준비하는 중', percent: null, detail: '' })} />

      <AskDialog ask={ask} onDone={() => setAsk(null)} />
      {dragging && <div className="inst-drop-hint" role="status">놓으면 모드팩 인스턴스로 추가돼요 (.mrpack, .zip)</div>}
    </section>
  );
}
