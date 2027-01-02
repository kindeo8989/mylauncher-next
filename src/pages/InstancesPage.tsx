// 인스턴스 화면: 왼쪽 이름 목록(찾기·정렬·묶음·바로 플레이), 오른쪽은 고른 인스턴스의 칸들(InstancePane).
// 새 인스턴스 만들기, 모드팩 파일 불러오기(끌어다 놓기 포함), 설치 진행, 직접 받을 파일, 모드팩 업데이트도 여기서 한다.
import { useCallback, useDeferredValue, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useApp } from '../app/AppContext';
import { G, Ico } from '../components/Ico';
import { inTauri, invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import NetImg from '../components/NetImg';
import { holdPlay, openFind, openShareInstall, instanceChanged, playInstance, selectInstance, type NewInstanceKind, type PackStarted } from '../lib/play/playFlow';
import { loadModList } from '../lib/mods/modsStore';
import { gameOn, getGameRuns, instanceBusy, useGameRuns } from '../lib/play/gameRuns';
import InstArt from '../components/InstArt';
import { checkUpdates, useUpdates } from '../lib/updateStore';
import { ago, reloadInstances, useInstances } from '../lib/instances/instancesStore';
import { loaderLabel, type InstModsResult, type Instance, type Installing, type ListResult, type Manual, type ManualAccept, type ManualBlocked, type ManualCandidate, type ManualResult, type PackState, type PackVersion } from './instances/types';
import { formatSize } from '../lib/format';
import { AskDialog, InstallProgress, type Ask } from './instances/parts';
import { CreateDialog } from './instances/dialogs/CreateDialog';
import InstallPane from './instances/InstallPane';
import InstancePane from './instances/InstancePane';
import SortButtons, { type Sort } from './instances/SortButtons';
import ContentMarket from './instances/tabs/ContentMarket';
import { marketKind, marketOk } from './instances/content';
import { packChangeText, pinnedNote } from './instances/packButton';
import { josa } from '../lib/josa';
import { useFileDrop } from './instances/useFileDrop';
import { clearPackFailed, getPackFailed, getPackTask, getPackTrack, markPackUpdate, packJustEnded, preparePackRetry, subscribePackTask } from '../lib/instances/packTaskStore';
import { instanceGroups, PIN_LABEL } from '../lib/news/featuredPack';
import { useFeaturedPack } from '../lib/news/featuredPackStore';
import { onlyGameFailed, packResultLine, resumeLabel } from '../lib/instances/packResult';
import { shortError } from '../lib/instances/installTrack';
import { nameLines, useMultiPick } from '../lib/useMultiPick';
import { byName, byRecent } from '../lib/order';
import { usePageBack } from './find/list';

const SORT_KEY = 'instSort'; // 고른 정렬 (이 PC에만)
const savedSort = (): Sort => {
  const v = localStorage.getItem(SORT_KEY);
  return v === 'time' || v === 'name' ? v : 'recent';
};
// 목록 줄과 지우기 확인 창의 작은 글: 이름이 같은 인스턴스를 구별할 수 있게
const about = (i: Instance) => [i.mcVersion, i.loader === 'vanilla' ? '' : loaderLabel(i.loader), i.lastPlayed ? ago(i.lastPlayed) : ''].filter(Boolean).join(' · ');

export default function InstancesPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const { list, active: current, loaded } = useInstances();
  const runs = useGameRuns(); // 켜진 게임 (인스턴스마다 하나씩 여러 개)
  const [viewId, setViewId] = useState(''); // 보고 있는 인스턴스 (게임 중이라 고르지 못해도 볼 수는 있다). 비면 고른 것
  const [tab, setTab] = useState('overview'); // 'mods', 'mods:market', 'settings:memory' …
  const [marketQuery, setMarketQuery] = useState(''); // 설치된 목록에서 찾던 말로 받기를 열 때
  const [tabSeq, setTabSeq] = useState(0); // 밖에서 다시 열 때마다 칸을 새로 시작한다
  const [sort, setSort] = useState<Sort>(savedSort);
  const [noteState, setNoteState] = useState<{ text: string; bad: boolean; until?: string; again?: 'pack' | 'game' }>({ text: '', bad: false }); // bad: 실패 안내면 위험 색으로. until: 이 인스턴스의 게임 파일을 다 받으면 지울 안내. again: [다시 시도]가 할 일 (멈춘 설치 전체 / until 인스턴스의 게임 파일만)
  const setNote = useCallback((text: string, bad = false, until?: string, again?: 'pack' | 'game') => setNoteState({ text, bad, until, again }), []);
  const note = noteState.until && (runs.prep || list.some((i) => i.id === noteState.until && i.installed)) ? '' : noteState.text;
  const [creating, setCreating] = useState(false);
  const [installing, setInstalling] = useState<Installing | null>(null); // 지금 설치 중인 모드팩 (목록 줄에 진행 막대를 그린다)
  const installingId = useRef<string | null>(null);
  const [packId, setPackId] = useState<string | null>(null); // 마지막으로 설치한 모드팩: 목록의 '모드팩' 묶음에 둔다 (끝나도 지우지 않는다. 목록을 다시 읽기 전에 다른 묶음으로 튀지 않게)
  const installingWhat = useRef({ name: '모드팩', update: false }); // 끝났을 때의 글에 쓴다 (↓ 창과 같은 글)
  const knownIds = useRef<Set<string>>(new Set()); // 목록에 이미 있던 인스턴스 (새로 생긴 줄만 떠오르게)
  const [follow, setFollow] = useState(false); // 오른쪽에 설치하는 모습을 보이는 중
  const followRef = useRef(follow);
  followRef.current = follow;
  const [packIcon, setPackIcon] = useState<string | null>(null);
  const failed = useSyncExternalStore(subscribePackTask, getPackFailed); // 다시 시도할 수 있게 멈춘 설치·업데이트
  const track = useSyncExternalStore(subscribePackTask, getPackTrack);
  const [retrying, setRetrying] = useState(false);
  const [busy, setBusy] = useState(false);
  // 직접 받을 파일 안내 칸: 어느 인스턴스의 것인지와 아직 못 받은 파일들
  const [manual, setManual] = useState<{ id: string; name: string; items: Manual[]; candidates: ManualCandidate[]; blocked: ManualBlocked[]; busy: boolean; note: string } | null>(null);
  const { updates } = useUpdates();
  const [ask, setAsk] = useState<Ask | null>(null);
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));
  const openTab = useCallback((t: string) => {
    setMarketQuery('');
    setTab(t);
    setTabSeq((n) => n + 1);
  }, []);

  const reload = useCallback(async () => {
    await reloadInstances();
  }, []);
  useEffect(() => registerRefresh('instances', () => Promise.all([reload(), loadModList(true)])), [registerRefresh, reload]); // F5: 목록과 서버 모드를 다시 확인
  useEffect(() => {
    if (active) reload();
  }, [active, reload]);

  // 목록을 바꾸는 명령의 결과: 실패면 이유를, 성공이면 모두가 같이 쓰는 목록과 홈의 플레이를 맞춘다
  const changed = (r: ListResult) => {
    if (!r.ok) return setNote(r.error ?? '문제가 생겼어요.', true);
    setNote('');
    instanceChanged();
  };

  // 다른 화면이 칸을 열어 달라고 보낸다 (홈의 모드·월드·설정, 설정 화면의 "인스턴스 설정 열기" 등)
  useEffect(() => {
    const onTab = (e: Event) => {
      setFollow(false);
      const d = (e as CustomEvent<{ id: string; tab: string }>).detail;
      setViewId(d.id);
      openTab(d.tab);
    };
    window.addEventListener('mylauncher:inst-tab', onTab);
    return () => window.removeEventListener('mylauncher:inst-tab', onTab);
  }, [openTab]);

  // 고른 인스턴스가 바뀌면 보던 것도 따라간다
  useEffect(() => {
    if (current) setViewId(current);
  }, [current]);

  // 파일로 설치를 시작했다: 찾기에서 설치한 것처럼 설치하는 모습을 보인다 (이름은 Rust가 알려 주면 바뀐다)
  const showImport = useCallback(() => {
    if (!packJustEnded()) setInstalling((cur) => cur ?? { id: null, name: '모드팩', text: '준비하는 중', percent: null, detail: '' });
    setPackIcon(null);
    setFollow(true);
    setTab('overview');
  }, []);
  const importFile = async () => {
    const r = await invoke<{ ok: boolean; error?: string; canceled?: boolean }>('packs_import_file');
    if (r.ok) showImport();
    else if (!r.canceled) setNote(r.error ?? '불러오지 못했어요.', true);
  };
  const importRef = useRef(importFile);
  importRef.current = importFile;

  // 새 인스턴스 창·파일 불러오기 (playFlow.openNewInstance)
  useEffect(() => {
    const newInstance = (e: Event) => {
      const kind = (e as CustomEvent<NewInstanceKind>).detail;
      setTab((t) => t.replace(':market', '')); // 받기 화면이 떠 있었으면 인스턴스 화면으로
      if (kind === 'create') setCreating(true);
      else if (kind === 'import') importRef.current();
    };
    window.addEventListener('mylauncher:new-instance', newInstance);
    // 찾기 화면에서 모드팩 설치를 시작했다: 인스턴스가 만들어지기 전까지 임시 줄에 진행 막대를 그린다
    const packStarted = (e: Event) => {
      const d = (e as CustomEvent<PackStarted>).detail;
      // 시작하자마자 실패했으면(인터넷 끊김) 새 줄을 만들지 않고 멈춘 모습을 보인다
      if (packJustEnded()) {
        if (!getPackFailed()) return;
        setNoteState({ text: '', bad: false });
      } else setInstalling((cur) => cur ?? { id: null, name: d.title, text: '준비하는 중', percent: null, detail: '' });
      setPackIcon(d.icon);
      setFollow(true);
      setTab('overview');
    };
    window.addEventListener('mylauncher:pack-started', packStarted);
    return () => {
      window.removeEventListener('mylauncher:new-instance', newInstance);
      window.removeEventListener('mylauncher:pack-started', packStarted);
    };
  }, []);

  // 모드팩 설치 진행 알림
  useEffect(() => {
    if (!inTauri) return;
    const stop = listen<PackState>('packs:state', (e) => {
      const s = e.payload;
      setBusy(s.state === 'running');
      if (s.state === 'running') {
        const id = s.instanceId ?? null;
        // 인스턴스가 방금 만들어졌으면 목록을 다시 읽는다
        if (id && installingId.current !== id) reload();
        installingId.current = id;
        if (id && s.update !== undefined) setPackId(id); // 다른 런처에서 가져오기는 update를 보내지 않는다
        installingWhat.current = { name: s.name ?? '모드팩', update: installingWhat.current.update || Boolean(getPackTask()?.update) };
        setInstalling({ id, name: s.name ?? '모드팩', text: s.text ?? '받는 중', percent: s.percent ?? null, detail: s.detail ?? '' });
        setNote('');
        return;
      }
      installingId.current = null;
      setInstalling(null);
      const line = packResultLine(s, installingWhat.current.name, installingWhat.current.update);
      installingWhat.current = { name: '모드팩', update: false };
      const following = followRef.current;
      if (s.state === 'error') {
        instanceChanged(); // 만들다 만 인스턴스가 목록에 남지 않게
        // 보고 있었으면 그 자리에 이유와 [다시 시도]가 나온다 (InstallPane). 다른 것을 보고 있었으면 위에 한 줄로 알린다
        if (s.retry && following) return setPackIcon(null);
        setNote(shortError(line.text), line.bad, undefined, s.retry ? 'pack' : undefined);
      }
      setFollow(false);
      setPackIcon(null);
      if (s.state === 'done') {
        // 게임까지 받았으면 바로 플레이할 수 있다. 게임을 못 받았으면(취소·오류) 이유를 같이 알린다.
        if (s.result?.manual?.length) setManual({ id: s.result.instanceId, name: s.result.name, items: s.result.manual, candidates: [], blocked: [], busy: false, note: '' });
        checkUpdates();
        // 다 됐으면 알리지 않는다 (↓ 창에 남고, 보고 있었으면 그 인스턴스가 열린다). 게임을 못 받았거나 옛 파일을 못 치웠을 때만 알린다
        setNote(s.result?.gameNote || s.result?.note ? shortError(line.text) : '', line.bad, s.result?.instanceId, onlyGameFailed(s.result?.gameNote) ? 'game' : undefined);
        instanceChanged(); // 고른 인스턴스의 모드팩이 바뀌었을 수 있다 (홈의 버전·새 버전 표시)
        // 설치하는 모습을 보고 있었으면 다 된 인스턴스를 이어서 보여 준다
        if (following && s.result) {
          openTab('overview');
          const done = s.result.instanceId;
          setViewId(done);
          selectInstance(done);
        }
      }
    });
    return () => {
      stop.then((f) => f());
    };
  }, [reload, setNote, openTab]);

  // 다운로드 폴더에서 찾아 가져온다. 다 가져오면 칸을 닫는다.
  const importing = useRef(false); // 3초 조회가 겹치지 않게 (앞 조회가 끝나기 전에는 다음을 건너뛴다)
  const importManual = useCallback(
    async (id: string) => {
      if (importing.current) return;
      importing.current = true;
      let r: ManualResult;
      try {
        r = await invoke<ManualResult>('packs_manual_import', { id });
      } catch (e) {
        return setManual((m) => (m && m.id === id ? { ...m, note: String(e) } : m));
      } finally {
        importing.current = false;
      }
      if (!r.ok) return setManual((m) => (m && m.id === id ? { ...m, note: r.error ?? '가져오지 못했어요.' } : m));
      const got = r.imported ?? [];
      const left = r.remaining ?? [];
      const skip = r.skipped?.length ? ` 이미 더 새 버전이 있어서 넣지 않은 것: ${r.skipped.join(', ')}` : '';
      if (got.length || skip) reload();
      if (!left.length) {
        setManual((m) => (m && m.id === id ? null : m));
        setNote(`직접 받을 파일을 모두 가져왔어요.${skip}`);
        return;
      }
      setManual((m) => (m && m.id === id ? { ...m, items: left, candidates: r.candidates ?? [], blocked: r.blocked ?? [], busy: !!r.busy, note: got.length || skip ? `${got.length ? `가져옴: ${got.join(', ')}` : ''}${skip}`.trim() : m.note } : m));
    },
    [reload, setNote],
  );
  // 지문을 모르는 파일은 사용자가 [넣기]를 눌렀을 때만 넣는다 (Rust가 그 파일이 그대로인지 다시 확인하고, .jar는 악성코드 검사를 한다)
  const acceptManual = async (id: string, c: ManualCandidate) => {
    // 3초 조회가 도는 중이면 끝날 때까지 기다린다 (그냥 돌아가면 누른 것이 사라진다)
    while (importing.current) await new Promise((done) => setTimeout(done, 50));
    importing.current = true;
    let r: ManualAccept;
    try {
      r = await invoke<ManualAccept>('packs_manual_accept', { id, name: c.name, folder: c.folder, sha1: c.sha1 });
    } catch (e) {
      importing.current = false;
      return setManual((m) => (m && m.id === id ? { ...m, note: String(e) } : m));
    }
    importing.current = false;
    const note = !r.ok ? (r.error ?? '넣지 못했어요.') : r.accepted ? `넣었어요: ${c.name}` : '악성코드 흔적이 있어서 넣지 않았어요.';
    setManual((m) => (m && m.id === id ? { ...m, note } : m));
    if (r.ok && r.accepted) reload();
    void importManual(id); // 남은 것·후보를 다시 불러온다
  };
  // 안내 칸이 열려 있는 동안 3초마다 다운로드 폴더를 확인한다
  const manualId = manual?.id;
  useEffect(() => {
    if (!active || !manualId) return;
    const t = setInterval(() => importManual(manualId), 3000);
    return () => clearInterval(t);
  }, [active, manualId, importManual]);

  const openManual = async (i: Instance) => {
    const r = await invoke<ManualResult>('packs_manual_list', { id: i.id });
    if (r.ok && r.remaining?.length) setManual({ id: i.id, name: i.name, items: r.remaining, candidates: [], blocked: [], busy: false, note: '' });
  };

  // 목록의 바로 플레이: 그 인스턴스로 바꾸고 바로 시작한다 (로그인·받기 안내는 플레이 버튼이 맡는다)
  const playWith = async (id: string) => {
    const error = await playInstance(id);
    if (error) setNote(error, true);
  };
  const updatePack = async (i: Instance, versionId: string, picked?: PackVersion) => {
    // 물음 창은 바로 띄우고, 버전을 고정한 모드(U)가 있으면 읽히는 대로 같은 창의 글에 덧붙인다. 새 버전을 미리 받아 보지는 않는다.
    // picked는 버전 표에서 온다. 개요의 [업데이트]는 새 버전 알림의 이름을 쓴다 (알림은 게임 버전·로더가 같은 것만 권한다)
    const latest = updates[i.id]?.latest;
    const to = picked ?? (latest?.id === versionId ? latest : undefined);
    const base = packChangeText({ from: i.source?.versionName, to: to?.number || to?.name, mcNow: i.mcVersion, mc: picked?.mc, loaderNow: i.loader, loaders: picked?.loaders }, josa);
    let mine: (v: string | null) => void = () => {};
    const answer = new Promise<string | null>((resolve) => {
      mine = resolve;
      setAsk({ title: `'${i.name}' 모드팩을 바꿀까요?`, text: base, okLabel: '바꾸기', resolve });
    });
    invoke<InstModsResult>('inst_mods_list', { id: i.id })
      .then((r) => {
        const note = pinnedNote((r.mods ?? []).filter((m) => m.pinned).map((m) => m.name || m.file));
        // 아직 이 창이 열려 있을 때만 (닫혔거나 다른 창이 떴으면 건드리지 않는다)
        if (note) setAsk((cur) => (cur && cur.resolve === mine ? { ...cur, text: `${base}\n${note}` } : cur));
      })
      .catch(() => {});
    if ((await answer) === null) return;
    markPackUpdate(i.id);
    const r = await invoke<{ ok: boolean; error?: string }>('packs_update', { id: i.id, versionId });
    if (!r.ok) {
      markPackUpdate(null);
      setNote(r.error ?? '시작하지 못했어요.', true); // 진행 상황은 왼쪽 목록에 보인다
    }
  };
  // 멈춘 설치·업데이트를 같은 것으로 다시 한다 (Rust가 요청을 기억한다. packs/retry.rs)
  const retryPack = async () => {
    if (!failed || retrying) return;
    const update = Boolean(failed.task.update);
    setRetrying(true);
    setNote('');
    setPackIcon(failed.icon);
    // 새로 설치하는 것은 그 모습을 보인다. 업데이트는 보던 화면 그대로 둔다
    if (!update) {
      setFollow(true);
      setTab('overview');
    }
    const undo = preparePackRetry();
    const r = await invoke<{ ok: boolean; error?: string }>('packs_retry').catch((e) => ({ ok: false, error: String(e) }));
    setRetrying(false);
    if (r.ok) return;
    undo();
    setPackIcon(null);
    setNote(r.error ?? '시작하지 못했어요.', true, undefined, 'pack');
  };
  // 모드팩은 들어갔고 게임 파일만 못 받았다: 그 인스턴스를 고르고 게임 파일만 이어서 받는다 (게임은 켜지 않는다)
  const retryGame = async (id: string) => {
    const err = await selectInstance(id);
    if (err) return setNote(err, true, id, 'game');
    setNote('');
    window.dispatchEvent(new Event('mylauncher:start-update'));
  };
  const closeFailed = () => {
    clearPackFailed();
    setFollow(false);
    setPackIcon(null);
  };
  const pickTimer = useRef<number | undefined>(undefined);
  const pick = async (id: string) => {
    // 새로 설치하는 중인 것을 누르면 설치하는 모습을 보인다
    const fresh = installing?.id === id && !list.find((i) => i.id === id)?.installed;
    setFollow(fresh);
    if (fresh) return;
    setViewId(id);
    // 화면은 바로 바꾸고, 실제 고르기는 멈춘 뒤 한 번만 한다 (빠르게 넘길 때 랙 방지)
    if (!pickTimer.current) holdPlay(true);
    window.clearTimeout(pickTimer.current);
    pickTimer.current = window.setTimeout(async () => {
      pickTimer.current = undefined;
      const err = await selectInstance(id);
      holdPlay(false);
      if (err && !getGameRuns().prep) setNote(err, true);
    }, 150);
  };
  const askRename = async (i: Instance) => {
    const name = await askUser({ title: '이름 바꾸기', text: '', okLabel: '바꾸기', input: i.name });
    if (name && name.trim()) changed(await invoke<ListResult>('instance_rename', { id: i.id, name }));
  };
  const askRemove = async (i: Instance) => {
    const ok = await askUser({ title: `'${i.name}' 인스턴스를 지울까요?`, text: `${about(i)}\n\n` + '인스턴스 폴더를 월드·모드·스크린샷과 함께 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.' + (i.managed ? '\n서버는 나중에 새 인스턴스 창에서 다시 추가할 수 있어요.' : ''), okLabel: '휴지통으로 보내기', danger: true });
    if (ok === null) return;
    const r = await invoke<ListResult>('instance_delete', { id: i.id }).catch((e): ListResult => ({ ok: false, error: String(e) }));
    if (!r.ok) return showToast(`'${i.name}' 인스턴스를 지우지 못했어요. ${(r.error ?? '').replace(/^지우지 못했어요\.\s*/, '')}`.trim(), true);
    changed(r);
    setViewId('');
    openTab('overview');
    showToast(`'${i.name}' 인스턴스를 휴지통으로 보냈어요.`);
  };

  // 여러 개 골라 지우기: 게임이 켜져 있거나 받는 중인 인스턴스는 고를 수 없다 (Rust instance_delete도 거부한다)
  const canPick = (i: Instance) => installing?.id !== i.id && !instanceBusy(i.id, runs);
  const askRemoveMany = async () => {
    const targets = shown.filter((i) => multi.ids.includes(i.id));
    if (!targets.length) return;
    const ok = await askUser({
      title: `인스턴스 ${targets.length}개를 지울까요?`,
      text: `${nameLines(targets.map((i) => `${i.name} (${about(i)})`))}\n\n인스턴스 폴더를 월드·모드·스크린샷과 함께 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.` + (targets.some((i) => i.managed) ? '\n서버는 나중에 새 인스턴스 창에서 다시 추가할 수 있어요.' : ''),
      okLabel: '휴지통으로 보내기',
      danger: true,
    });
    if (ok === null) return;
    // 하나씩 차례로 지운다(검사는 instance_delete 한 곳에서). 목록은 끝나고 한 번만 새로 불러온다
    const failed: string[] = [];
    let firstError = '';
    for (const i of targets) {
      try {
        const r = await invoke<ListResult>('instance_delete', { id: i.id });
        if (!r.ok) {
          failed.push(i.name);
          firstError ||= r.error ?? '';
        }
      } catch {
        failed.push(i.name);
      }
    }
    instanceChanged();
    multi.stop();
    if (targets.some((i) => i.id === inst?.id)) {
      setViewId('');
      openTab('overview');
    }
    // 위쪽 안내 띠(setNote)가 아니라 아래쪽에 잠깐 뜨는 팝업으로 알린다
    showToast(failed.length ? `${targets.length}개 중 ${failed.length}개는 지우지 못했어요: ${failed.join(', ')}${firstError ? ` (${firstError})` : ''}` : `인스턴스 ${targets.length}개를 휴지통으로 보냈어요.`, failed.length > 0);
  };

  // 모드팩 파일(.mrpack, .zip)을 화면 위로 끌어다 놓으면 새 모드팩 인스턴스로 설치한다.
  // 콘텐츠 칸(모드·팩)이 열려 있을 때는 그쪽이 받는다.
  const onDropPack = useCallback(
    async (paths: string[]) => {
      const packs = paths.filter((p) => /\.(zip|mrpack)$/i.test(p));
      if (!packs.length) return setNote('모드팩 파일(.mrpack, .zip)만 끌어다 놓을 수 있어요.', true);
      if (busy) return setNote('다른 것을 받는 중이에요. 끝난 뒤 다시 놓아 주세요.', true);
      const r = await invoke<{ ok: boolean; error?: string }>('packs_import_path', { path: packs[0] });
      if (!r.ok) return setNote(r.error ?? '불러오지 못했어요.', true);
      showImport();
      if (packs.length > 1) setNote('모드팩은 한 번에 하나씩 설치해요. 첫 번째 파일만 불러왔어요.');
    },
    [busy, setNote, showImport],
  );
  const contentTab = /^(mods|resourcepacks|shaderpacks|worlds)/.test(tab);
  const dragging = useFileDrop(active && !creating && !ask && !contentTab, onDropPack);

  // ---- 왼쪽 목록 ----
  const shown = [...list]
    .sort((a, b) => (sort === 'name' ? byName(a.name, b.name) : sort === 'time' ? b.playSeconds - a.playSeconds || byName(a.name, b.name) : byRecent(a, b)));
  // 주인이 공지에 올린 모드팩: 있으면 그 인스턴스를 맨 위에 고정하고, 없으면 맨 위에 [받기] 줄을 보인다 (홈 카드를 닫아도 그대로)
  const featured = useFeaturedPack(active);
  const packTask = useSyncExternalStore(subscribePackTask, getPackTask);
  const groups = instanceGroups(shown, featured && featured.state.kind !== 'get' ? featured.state.id : null, packId);
  const toGet = loaded && featured?.state.kind === 'get' ? featured : null;
  const inst = list.find((i) => i.id === (viewId || current)) ?? list.find((i) => i.id === current) ?? null;
  const multi = useMultiPick(shown.filter(canPick).map((i) => i.id)); // 선택 모드 (askRemoveMany가 쓴다)
  const paneInst = useDeferredValue(inst); // 목록의 선택 표시는 바로, 오른쪽 화면은 한 박자 늦게 (빠르게 넘길 때 목록이 버벅이지 않게)

  // 받기 화면(모드·리소스 팩·셰이더 팩): 인스턴스 화면 자리를 통째로 쓴다.
  const wanted = marketKind(tab);
  const market = inst && wanted && marketOk(inst, wanted) ? wanted : null;
  const inMarket = market !== null;
  usePageBack(multi.picking && !inMarket, 'instances', () => multi.stop()); // 여러 개 고르는 중의 Esc·뒤로는 고르기만 끝낸다
  const showInstall = follow && (installing !== null || failed !== null);
  const paneTask = installing ? { ...installing, update: packTask?.update } : failed?.task;
  const failedRow = !installing && failed && !failed.task.update ? failed : null; // 새로 설치하다 멈춘 것: 인스턴스가 없으니 목록에 임시 줄로 남긴다
  // 받기 화면을 닫으면 그 칸의 이름으로 초점을 돌린다
  useEffect(() => {
    knownIds.current = new Set(list.map((i) => i.id));
  }, [list]);
  const wasMarket = useRef(inMarket);
  const root = useRef<HTMLElement>(null);
  useEffect(() => {
    if (wasMarket.current && !inMarket && active && document.activeElement === document.body) root.current?.querySelector<HTMLElement>('.ip-tabs .on')?.focus({ preventScroll: true });
    wasMarket.current = inMarket;
  }, [inMarket, active]);

  return (
    <>
    {inst && market && <ContentMarket key={`${inst.id}:${market}`} inst={inst} kind={market} active={active} startQuery={marketQuery} onKind={(k) => openTab(`${k}:market`)} onClose={() => openTab(market)} />}
    <section className={`page ip${dragging ? ' dragging' : ''}`} data-page="instances" hidden={!active || inMarket} ref={root}>
      <aside className="ip-list" aria-label="인스턴스 목록">
        <div className="ip-tools sv-tools-head">
          {multi.picking ? (
            <>
              <h2 className="sv-list-title">{multi.ids.length}개 선택</h2>
              <div className="mp-tools">
                <button type="button" className="mp-btn" onClick={multi.toggleAll}>
                  {multi.all ? '선택 해제' : '전체 선택'}
                </button>
                <button type="button" className="mp-btn" onClick={multi.stop}>
                  취소
                </button>
              </div>
            </>
          ) : (
            <>
              <h2 className="sv-list-title">내 인스턴스</h2>
              <div className="mp-tools">
                {list.length > 0 && (
                  <button type="button" className="mp-btn" onClick={multi.start}>
                    선택
                  </button>
                )}
                <button type="button" className="ip-add" title="새 인스턴스" aria-label="새 인스턴스" disabled={busy} onClick={() => setCreating(true)}>
                  <Ico g={G.plus} />
                </button>
              </div>
            </>
          )}
        </div>
        {!multi.picking && (
          <SortButtons sort={sort} onSort={(s) => (setSort(s), localStorage.setItem(SORT_KEY, s))} />
        )}
        <div className="ip-scroll">
          {toGet && !multi.picking && (
            <div>
              <h3>{PIN_LABEL}</h3>
              <div className="ip-get">
                <span>
                  <strong title={toGet.data.title}>{toGet.data.title}</strong>
                  <small>{toGet.data.versionName || '버전 확인됨'}</small>
                </span>
                <button type="button" className="outline-button" disabled={busy || Boolean(packTask)} aria-label={`${toGet.data.title} 받기`} onClick={() => openShareInstall(toGet.featured.code)}>
                  <Ico g={G.down} />
                  받기
                </button>
              </div>
            </div>
          )}
          {/* 아직 인스턴스가 만들어지기 전(모드팩 정보를 받는 중)에는 임시 줄에 진행 막대를 그린다 */}
          {installing && !list.some((i) => i.id === installing.id) && (
            <div className={`ip-row${follow ? ' on' : ''}`}>
              <button type="button" className="ip-name" onClick={() => setFollow(true)}>
                <NetImg src={packIcon ?? 'images/home/3.webp'} fallback={<img src="images/home/3.webp" alt="" draggable={false} />} alt="" draggable={false} />
                <span>
                  <strong title={installing.name}>{installing.name}</strong>
                  <small>설치하는 중{installing.percent !== null ? ` · ${installing.percent}%` : ''}</small>
                </span>
              </button>
              {!showInstall && <InstallProgress p={installing} />}
            </div>
          )}
          {failedRow && !multi.picking && (
            <div className={`ip-row${follow ? ' on' : ''}`}>
              <button
                type="button"
                className="ip-name"
                onClick={() => {
                  setNote('');
                  setFollow(true);
                }}
              >
                <NetImg src={failedRow.icon ?? 'images/home/3.webp'} fallback={<img src="images/home/3.webp" alt="" draggable={false} />} alt="" draggable={false} />
                <span>
                  <strong title={failedRow.task.name}>{failedRow.task.name}</strong>
                  <small className="bad">설치하지 못했어요</small>
                </span>
              </button>
            </div>
          )}
          {groups.map((g) => (
            <div key={g.label}>
              <h3>{g.label}</h3>
              {g.list.map((i) => {
                const busyHere = installing?.id === i.id;
                const can = canPick(i);
                const checked = multi.has(i.id) && can;
                const on = !multi.picking && (showInstall ? busyHere || (!installing && failed?.id === i.id) : inst?.id === i.id);
                return (
                  <div key={i.id} className={`ip-row${on ? ' on' : ''}${checked ? ' picked' : ''}${knownIds.current.size > 0 && !knownIds.current.has(i.id) ? ' m-rise' : ''}`}>
                    <button
                      type="button"
                      className="ip-name"
                      aria-current={on ? 'true' : undefined}
                      role={multi.picking ? 'checkbox' : undefined}
                      aria-checked={multi.picking ? checked : undefined}
                      disabled={multi.picking && !can}
                      title={multi.picking && !can ? '게임이 켜져 있거나 받는 중인 인스턴스는 고를 수 없어요' : undefined}
                      onClick={() => (multi.picking ? multi.toggle(i.id) : pick(i.id))}
                    >
                      {multi.picking && (
                        <span className={`mp-box${checked ? ' on' : ''}`} aria-hidden="true">
                          {checked && <Ico g={G.check} />}
                        </span>
                      )}
                      <InstArt inst={i} />
                      <span>
                        <strong title={i.name}>{i.name}</strong>
                        <small>
                          {gameOn(i.id, runs) && <em>실행 중</em>}
                          {updates[i.id]?.hasUpdate && i.installed && <em>새 버전</em>}
                          {busyHere && showInstall ? `${packTask?.update ? '업데이트' : '설치'}하는 중${installing?.percent != null ? ` · ${installing.percent}%` : ''}` : about(i)}
                        </small>
                      </span>
                    </button>
                    {!multi.picking && !busyHere && !busy && !instanceBusy(i.id, runs) && !runs.prep && (runs.games.length === 0 || runs.allowMulti) && (
                      <button type="button" className="ip-play" title="바로 플레이" aria-label={`${i.name} 바로 플레이`} onClick={() => playWith(i.id)}>
                        <Ico g={G.play} />
                      </button>
                    )}
                    {busyHere && installing && !showInstall && <InstallProgress p={installing} />}
                  </div>
                );
              })}
            </div>
          ))}
        </div>
        {multi.picking && (
          <button type="button" className="sv-add mp-del" disabled={!multi.ids.length} onClick={askRemoveMany}>
            {multi.ids.length ? `${multi.ids.length}개 지우기` : '지울 인스턴스를 골라 주세요'}
          </button>
        )}
      </aside>
      <div className="ip-pane">
        {(note || manual) && (
          <div className="ip-notes">
            {note && (
              <p className={`versions ip-note m-rise${noteState.bad ? ' bad' : ''}`} role="status">
                <span>{note}</span>
                {(noteState.again === 'pack' ? failed : noteState.again === 'game' && noteState.until) && (
                  <button type="button" className="link-button" disabled={retrying || busy || Boolean(runs.prep)} onClick={() => (noteState.again === 'pack' ? retryPack() : retryGame(noteState.until!))}>
                    {noteState.again === 'game' ? resumeLabel(noteState.bad) : '다시 시도'}
                  </button>
                )}
                <button
                  type="button"
                  className="link-button"
                  onClick={() => {
                    setNote('');
                    if (noteState.again === 'pack' && !follow) closeFailed();
                  }}
                >
                  닫기
                </button>
              </p>
            )}
            {manual && (
              <div className="card inst-manual m-rise">
                <h2>
                  {manual.name}: 직접 받아야 하는 파일 {manual.items.length}개
                </h2>
                <p className="versions">만든 사람이 런처에서 받는 것을 막아 둔 파일이에요. 페이지에서 받으면 다운로드 폴더에서 찾아 자동으로 넣어 드려요. (이 칸이 열려 있는 동안 3초마다 확인해요) 올바른 파일인지 알 수 없는 것은 확인한 뒤 [넣기]를 눌러 주세요.</p>
                {manual.busy && <p className="versions">게임이 켜져 있거나 받는 중이라 지금은 넣지 않아요. 끝나면 다시 확인해요.</p>}
                <ul>
                  {manual.items.map((m) => {
                    const cand = manual.candidates.find((c) => c.name === m.name && c.folder === m.folder);
                    const blocked = manual.blocked.find((b) => b.name === m.name);
                    return (
                      <li key={`${m.folder}/${m.name}`}>
                        <span className="inst-mono">
                          {m.folder}/{m.name}
                        </span>
                        {cand && (
                          <>
                            <span className="versions">
                              다운로드 폴더에 같은 이름의 파일이 있어요 · {formatSize(cand.size)} · {ago(cand.modified) || '날짜 모름'}
                            </span>
                            <button className="outline-button" type="button" disabled={manual.busy} onClick={() => acceptManual(manual.id, cand)}>
                              넣기
                            </button>
                          </>
                        )}
                        {blocked && <span className="versions bad">악성코드 흔적이 있어서 넣지 않았어요 ({blocked.reason})</span>}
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
                    );
                  })}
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
          </div>
        )}
        {showInstall && paneTask ? (
          <InstallPane p={paneTask} track={failed && !installing ? failed.track : track} failed={installing ? null : failed} icon={(installing ? packIcon : failed?.icon) ?? list.find((i) => i.id === (paneTask.id ?? failed?.id))?.icon ?? null} retrying={retrying} onRetry={retryPack} onClose={closeFailed} />
        ) : inst && inMarket ? null : paneInst ? (
          <InstancePane
            inst={paneInst}
            selected={paneInst.id === current}
            active={active}
            busy={busy}
            update={updates[paneInst.id]}
            tab={tab}
            tabSeq={tabSeq}
            onTab={openTab}
            onMarket={(kind, q) => {
              openTab(`${kind}:market`);
              setMarketQuery(q);
            }}
            askUser={askUser}
            onChanged={changed}
            onRename={() => askRename(paneInst)}
            onRemove={() => askRemove(paneInst)}
            onManual={() => openManual(paneInst)}
            onUpdatePack={(v: string, picked?: PackVersion) => updatePack(paneInst, v, picked)}
          />
        ) : (
          <div className="ip-empty">
            {loaded ? (
              <>
                <span className="icon" aria-hidden="true">
                  {G.mods}
                </span>
                <h1>아직 인스턴스가 없어요</h1>
                <p className="versions">인스턴스는 버전과 모드를 따로 담아 두는 게임 하나예요. 추가하면 왼쪽 목록에 나와요.</p>
                <div className="inst-actions">
                  <button type="button" className="outline-button inst-primary" onClick={() => openFind({ kind: 'modpacks' })}>
                    모드팩 찾기
                  </button>
                  <button type="button" className="outline-button" onClick={() => setCreating(true)}>
                    직접 만들기
                  </button>
                </div>
              </>
            ) : (
              <p className="versions">인스턴스를 불러오는 중…</p>
            )}
          </div>
        )}
      </div>
      <CreateDialog
        open={creating}
        onClose={() => setCreating(false)}
        onCreated={(r) => {
          changed(r);
          if (!r.created) return;
          openTab('overview');
          pick(r.created);
        }}
      />
      <AskDialog ask={ask} onDone={() => setAsk(null)} />
      {dragging && (
        <div className="inst-drop-hint m-swap" role="status">
          놓으면 모드팩 인스턴스로 추가돼요 (.mrpack, .zip)
        </div>
      )}
    </section>
    </>
  );
}
