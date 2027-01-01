// 인스턴스 설정: 한 장으로 이어서 보인다 (정보 → 서버(RPG만) → 메모리·Java → 게임 창 → 서버 자동 접속 → 관리). 오른쪽 목차로 건너뛴다.
// 저장 버튼이 없다: 바꾸면 바로 저장한다. 값은 처음엔 전체 설정 값이고, 바꾸면 이 인스턴스만의 값이 된다
// (그 줄에 주황 점과 [전체 설정 따르기]가 붙고, 누르면 저장된 값을 지워 다시 전체 설정을 따른다). 검사는 Rust가 전체 설정과 같은 규칙으로 한다.
import { useEffect, useRef, useState, useSyncExternalStore, type KeyboardEvent } from 'react';
import { invoke } from '../../lib/tauri';
import { gbNumber } from '../../lib/format';
import { josa } from '../../lib/josa';
import { reloadInstances, useInstances } from '../../lib/instances/instancesStore';
import { useBackgrounds } from '../../lib/settings/backgroundStore';
import { getPlayActions, getPlayView, subscribePlay } from '../../lib/play/playStore';
import { getSettings, getSettingsData, getSettingsNow, subscribeSettings } from '../../lib/settings/settingsStore';
import { showToast } from '../../lib/toast';
import RamSlider, { ramAdvice } from '../../components/RamSlider';
import { jvmLabel } from '../../lib/settings/jvmLabel';
import { SIZE_LIMITS, hookDropped, jvmDropped, windowSize } from '../../lib/settings/dropped';
import { Dropdown } from '../../components/Dropdown';
import { HOOK_FIELDS, HOOK_WARNING, InstanceHookField, type HookKey } from '../settings/HooksCard';
import { Switch } from '../settings/parts';
import ServerPanel from './ServerPanel';
import InstanceLookRows from './InstanceLook';
import { IconPainterDialog } from './dialogs/IconPainterDialog';
import InstArt from '../../components/InstArt';
import { G, Ico } from '../../components/Ico';
import { recall, remember } from '../../lib/lastSeen';
import { SaveQueue } from '../../lib/saveQueue';
import { reducedMotion } from '../../lib/spring';
import { FollowButton, OwnDot, Row, Sec } from './settingsParts';
import { PROVIDER_LABEL, loaderLabel, type Instance, type ListResult, type LoaderVersion, type UpdateInfo } from './types';
import { VersionTab, fixedVersion, versionLine, type AskUser } from './tabs/InstanceTabs';

// Rust instance.rs의 Overrides와 같은 모양 (적어 둔 항목만 전체 설정을 덮어쓴다)
interface Overrides {
  maxRam?: number;
  minRam?: number;
  width?: number;
  height?: number;
  fullScreen?: boolean;
  javaPath?: string;
  jvmArgs?: string;
  autoConnect?: string;
  autoConnectOnlyOnline?: boolean;
  preLaunchCmd?: string;
  postExitCmd?: string;
  wrapperCmd?: string;
  envVars?: string;
  modCheck?: boolean; // 실행 전 모드 확인 (없으면 전체 설정)
}
interface SettingsInfo {
  ok: boolean;
  error?: string;
  name: string;
  overrides: Overrides;
  global: { maxRam: number; minRam: number; width: number; height: number; fullScreen: boolean; javaPath: string | null; jvmArgs: string; autoConnectOnlyOnline?: boolean; modCheck?: boolean } & Partial<Record<HookKey, string>>;
  ramStep: number;
  ramFloor: number;
  ramCeiling: number;
}

const JAVA_SLOTS = [8, 17, 21, 25]; // Rust game/config/settings.rs의 JAVA_SLOTS·전체 설정(GameSection.tsx)의 Java 칸과 같다
const SIZE_PRESETS = ['854x480', '1280x720', '1600x900', '1920x1080'];
const enterToBlur = (e: KeyboardEvent<HTMLInputElement>) => {
  if (e.key === 'Enter') e.currentTarget.blur();
};

// 이 인스턴스만 바꿀 수 있는 항목 (목차 점이 쓴다)
type OwnKey = 'ram' | 'java' | 'jvm' | 'full' | 'size' | 'hooks';

// 시작 칸 이름(예전 왼쪽 메뉴 이름) → 이제는 그 묶음으로 내려간다
const START_SECTION: Record<string, string> = { general: 'is-info', version: 'is-info', server: 'is-server', memory: 'is-mem', java: 'is-adv', window: 'is-win' };

interface Props {
  inst: Instance;
  start?: string; // 처음 볼 묶음 ('memory' …)
  busy: boolean;
  update?: UpdateInfo;
  askUser: AskUser;
  onChanged: (r: ListResult) => void;
  onRename: () => void;
  onRemove: () => void;
  onServerMods: () => void;
}

export default function InstanceSettings({ inst, start, busy, update, askUser, onChanged, onRename, onRemove, onServerMods }: Props) {
  const fixed = fixedVersion(inst);
  const canChangeVersion = !fixed; // 바닐라도 모드 로더를 고를 수 있다 (모드 칸의 안내 버튼이 여기로 온다)

  const view = useSyncExternalStore(subscribePlay, getPlayView);
  // 이 인스턴스만의 홈 배경 (게임 설정이 아니라 인스턴스 정보에 저장한다)
  const backgrounds = useBackgrounds();
  const saved = useInstances().list.find((i) => i.id === inst.id)?.background;
  const ownBg = backgrounds.some((b) => b.id === saved) ? saved! : '';
  const saveBg = async (id: string) => {
    const r = await invoke<{ ok: boolean; error?: string }>('instance_set_background', { id: inst.id, background: id || null }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) return showToast(r.error ?? '저장하지 못했어요.', true);
    await reloadInstances();
    showToast(id ? '이 인스턴스의 홈 배경을 바꿨어요.' : '전체 설정의 홈 배경을 따라요.');
  };
  // 아이콘 그리기 (16x16 그림판 → instance_set_icon)
  const [painting, setPainting] = useState(false);
  const setIcon = async (icon: string | null, fail: string) => {
    const r = await invoke<{ ok: boolean; error?: string }>('instance_set_icon', { id: inst.id, icon }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) showToast(r.error ?? fail, true);
    else await reloadInstances();
    return r.ok;
  };
  const clearIcon = async () => {
    const old = inst.icon!;
    const drawn = old.startsWith('data:image/png;base64,'); // 그린 그림만 다시 넣을 수 있다 (Rust drawn_icon_ok). 나머지는 먼저 묻는다
    if (!drawn && (await askUser({ title: '아이콘을 지울까요?', text: '이 그림은 지우면 런처에서 다시 넣을 수 없어요.', okLabel: '지우기', danger: true })) === null) return;
    if (!(await setIcon(null, '지우지 못했어요.'))) return;
    showToast('아이콘을 지웠어요', false, drawn ? { label: '되돌리기', run: () => void setIcon(old, '되돌리지 못했어요.').then((ok) => ok && showToast('되돌렸어요')) } : undefined);
  };
  const selected = useInstances().active === inst.id;
  const wrap = useRef<HTMLDivElement>(null);

  // ---- 저장된 값 ----
  // 다시 열 때는 마지막으로 읽은 것을 먼저 그린다(높이가 튀지 않게)
  const [info, setInfo] = useState<SettingsInfo | null>(() => recall<SettingsInfo>(`isettings:${inst.id}`) ?? null);
  const [ov, setOv] = useState<Overrides>(() => recall<SettingsInfo>(`isettings:${inst.id}`)?.overrides ?? {});
  const saves = useRef(new SaveQueue<Overrides>(ov)); // 저장은 차례대로, 실패하면 마지막으로 저장된 값으로 되돌린다

  useEffect(() => {
    invoke<SettingsInfo>('instance_settings_get', { id: inst.id })
      .then((r) => {
        if (!r.ok) return showToast(r.error ?? '설정을 읽지 못했어요.', true);
        remember(`isettings:${inst.id}`, r);
        setInfo(r);
        saves.current.loaded(r.overrides ?? {});
        setOv(r.overrides ?? {});
      })
      .catch((e) => showToast(String(e), true));
  }, [inst.id]);

  // 전체 설정이 바뀌면 따르는 값도 새로 읽는다 (이 화면은 숨겨져도 남아 있어서)
  const globalNow = useSyncExternalStore(subscribeSettings, getSettingsNow);
  const seenGlobal = useRef(globalNow);
  useEffect(() => {
    if (seenGlobal.current === globalNow) return;
    seenGlobal.current = globalNow;
    invoke<SettingsInfo>('instance_settings_get', { id: inst.id })
      .then((r) => r.ok && setInfo(r))
      .catch(() => {});
  }, [globalNow, inst.id]);

  const [hookSeq, setHookSeq] = useState<Record<string, number>>({}); // 직접 적는 네 칸마다: 오르면 그 칸을 저장된 글로 맞춘다
  // 바꾸면 바로 저장한다 (Rust가 이상한 값은 고치거나 버린다)
  const save = async (next: Overrides, done = '저장했어요. 다음에 게임을 켤 때부터 적용돼요.') => {
    const before = ov;
    setOv(next);
    const res = await saves.current.run(next, async (v) => {
      const r = await invoke<{ ok: boolean; error?: string; overrides?: Overrides }>('instance_settings_set', { id: inst.id, overrides: v });
      return { ok: r.ok, value: r.overrides ?? v, error: r.error };
    });
    if (!res.ok) {
      if (res.latest) setOv(res.saved); // 저장하지 못했다: 화면도 마지막으로 저장된 값으로 되돌린다
      return showToast(res.error ?? '저장하지 못했어요.', true);
    }
    if (!res.latest) return; // 더 새로 바꾼 값이 뒤따라 저장되는 중이라 그쪽이 화면과 안내를 맡는다
    const saved = res.saved;
    setOv(saved);
    if (next.autoConnect && !saved.autoConnect) return showToast('서버 주소 모양이 올바르지 않아요. 예: play.example.com 또는 play.example.com:25565', true);
    // Rust가 쓸 수 없는 것을 빼고 저장했다: 칸도 저장된 글로 맞추고 무엇이 빠졌는지 알린다 (이번에 바꾼 칸만 본다)
    if (next.jvmArgs !== undefined && next.jvmArgs !== before.jvmArgs) {
      setJvm(saved.jvmArgs ?? g?.jvmArgs ?? '');
      const dropped = jvmDropped(next.jvmArgs, saved.jvmArgs ?? '');
      if (dropped) return showToast(dropped, true);
    }
    for (const f of HOOK_FIELDS) {
      const typed = next[f.key];
      if (typed === undefined || typed === before[f.key]) continue;
      const dropped = hookDropped(f.key, f.title, typed, saved[f.key] ?? '');
      if (!dropped) continue;
      setHookSeq((n) => ({ ...n, [f.key]: (n[f.key] ?? 0) + 1 }));
      return showToast(dropped, true);
    }
    showToast(done);
  };
  const without = (...keys: (keyof Overrides)[]) => {
    const next = { ...ov };
    for (const k of keys) delete next[k];
    return next;
  };
  const follow = (...keys: (keyof Overrides)[]) => save(without(...keys), '전체 설정을 따라요. 다음에 게임을 켤 때부터 적용돼요.');

  // 처음 열 때 가려던 묶음으로 내려간다. 값을 읽어 칸들이 다 그려지고 화면이 보인 뒤에 한 번만 (먼저 내려가면 맨 위에 머문다)
  const loaded = info !== null;
  const gone = useRef(''); // 이미 내려간 묶음
  useEffect(() => {
    const id = START_SECTION[start ?? ''];
    if (!loaded || !id || id === 'is-info' || gone.current === id) return;
    let frame = 0;
    let tries = 0;
    const down = () => {
      const el = wrap.current?.querySelector(`#${id}`);
      if (!el) return;
      if (!el.getClientRects().length && (tries += 1) < 120) return void (frame = requestAnimationFrame(down)); // 아직 숨은 화면
      gone.current = id;
      el.scrollIntoView({ block: 'start' });
    };
    frame = requestAnimationFrame(down);
    return () => cancelAnimationFrame(frame);
  }, [start, loaded]);

  // 모드 수로 어림한 권장 메모리 (서버 인스턴스는 서버가 정한 값을 쓴다)
  const [modCount, setModCount] = useState(0);
  const [modsRam, setModsRam] = useState(4096); // 모드 수로 어림한 권장 메모리 (기준은 Rust settings.rs 한 곳)
  useEffect(() => {
    invoke<number>('settings_ram_for_mods', { count: modCount }).then(setModsRam, () => {});
  }, [modCount]);
  useEffect(() => {
    if (inst.managed || inst.loader === 'vanilla') return;
    let stale = false;
    invoke<{ mods?: unknown[] }>('inst_mods_list', { id: inst.id, quick: true })
      .then((r) => !stale && setModCount(r.mods?.length ?? 0))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [inst.id, inst.managed, inst.loader]);

  const g = info?.global;
  const all = getSettingsData();
  const ram = info ? { totalRam: all?.totalRam ?? info.ramCeiling * 2, ramStep: info.ramStep, floor: info.ramFloor, ceiling: info.ramCeiling, recommendedRam: Math.max(all?.recommendedRam ?? 4096, modsRam) } : null;

  // ---- 메모리 ----
  const ramValue = ov.maxRam ?? g?.maxRam ?? 4096;
  const [ramLive, setRamLive] = useState<number | null>(null); // 움직이는 동안 숫자만
  useEffect(() => setRamLive(null), [ramValue]);

  // ---- JVM 인자·서버 주소: 칸을 벗어날 때 저장 ----
  const [jvm, setJvm] = useState('');
  const [addr, setAddr] = useState('');
  useEffect(() => {
    setJvm(ov.jvmArgs ?? g?.jvmArgs ?? '');
    setAddr(ov.autoConnect ?? '');
  }, [ov.jvmArgs, ov.autoConnect, g?.jvmArgs]);

  // ---- 게임 창 ----
  const w = ov.width ?? g?.width ?? 854;
  const h = ov.height ?? g?.height ?? 480;
  const full = ov.fullScreen ?? g?.fullScreen ?? false;
  const [customOpen, setCustomOpen] = useState(false);
  const [wText, setWText] = useState('');
  const [hText, setHText] = useState('');
  useEffect(() => {
    setWText(String(w));
    setHText(String(h));
  }, [w, h]);
  const sizeKey = `${w}x${h}`;
  const custom = customOpen || !SIZE_PRESETS.includes(sizeKey);
  const saveSize = (nw: number, nh: number) => save({ ...ov, width: nw, height: nh });
  // 직접 적은 크기: 쓸 수 없는 값이면 저장하지 않고 원래 값으로 돌린다
  const commitSize = (key: 'width' | 'height') => {
    const [text, now, setText] = key === 'width' ? ([wText, w, setWText] as const) : ([hText, h, setHText] as const);
    const n = windowSize(key, text);
    if (n === null) {
      setText(String(now));
      const { name, min, max } = SIZE_LIMITS[key];
      return showToast(`${name}는 ${min}~${max} 사이의 숫자만 돼요. 원래 값(${now})으로 돌려놨어요.`, true);
    }
    setText(String(n));
    if (n !== now) void saveSize(key === 'width' ? n : w, key === 'height' ? n : h);
  };

  const pickJava = async () => {
    const r = await invoke<{ ok: boolean; error?: string; canceled?: boolean; path?: string; major?: number }>('instance_pick_java');
    if (r.ok && r.path) save({ ...ov, javaPath: r.path }, `${josa(`Java ${r.major}`, '을/를')} 골랐어요. 이 버전에 맞지 않으면 실행할 때 런처 전용 Java를 대신 써요.`);
    else if (!r.canceled) showToast(r.error ?? 'Java를 고르지 못했어요.', true);
  };

  // 모드 로더 버전 (고급 설정): 모드 로더가 있고 서버가 정하지 않는 인스턴스만. 고르면 확인을 받고 바로 바꾼다
  const [lvList, setLvList] = useState<LoaderVersion[]>([]);
  const [lvBusy, setLvBusy] = useState(false);
  useEffect(() => {
    setLvList([]);
    if (!canChangeVersion || inst.loader === 'vanilla') return;
    let stale = false;
    invoke<{ ok: boolean; versions?: LoaderVersion[] }>('versions_loader', { loader: inst.loader, mcVersion: inst.mcVersion })
      .then((r) => !stale && r.ok && setLvList(r.versions ?? []))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [canChangeVersion, inst.loader, inst.mcVersion]);
  const fromPack = Boolean(inst.source && inst.source.provider !== 'file');
  const onLoaderVersion = async (v: string) => {
    const ok = await askUser({
      title: `'${inst.name}'의 ${loaderLabel(inst.loader)} 버전을 바꿀까요?`,
      text: `${loaderLabel(inst.loader)} ${inst.loaderVersion} → ${v}\n모드·월드 파일은 그대로 둬요. 새 버전과 맞지 않는 모드가 있으면 게임이 켜지지 않을 수 있어요. 다음에 플레이할 때 새 버전을 받아요.${fromPack ? '\n모드팩으로 만든 인스턴스예요. 모드팩이 정한 버전과 달라져서 모드팩 업데이트가 어긋날 수 있어요.' : ''}`,
      okLabel: '버전 바꾸기',
    });
    if (ok === null) return;
    setLvBusy(true);
    try {
      const r = await invoke<ListResult>('instance_change_version', { id: inst.id, mcVersion: inst.mcVersion, loader: inst.loader, loaderVersion: v });
      if (!r.ok) return showToast(r.error ?? '버전을 바꾸지 못했어요.', true);
      onChanged(r);
      showToast('버전을 바꿨어요. 다음에 플레이할 때 새 버전을 받아요.');
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setLvBusy(false);
    }
  };

  // Java 목록: 기본(전체 설정을 따름) · 버전별(전체 설정의 칸 경로) · 직접 고르기
  const slotPaths = (getSettings() ?? all?.settings)?.javaPaths ?? {};
  const javaValue = ov.javaPath === undefined ? 'default' : (JAVA_SLOTS.find((s) => slotPaths[String(s)] === ov.javaPath)?.toString() ?? 'custom');
  const javaOptions = [
    { value: 'default', label: '기본 (전체 설정을 따라요)' },
    ...JAVA_SLOTS.map((s) => ({ value: String(s), label: `Java ${s}` })),
    { value: 'custom', label: javaValue === 'custom' ? '직접 고른 Java' : '직접 고르기' },
  ];
  const onJavaChange = (v: string) => {
    if (v === 'default') return save(without('javaPath'), '전체 설정의 Java를 따라요.');
    if (v === 'custom') return pickJava();
    const path = slotPaths[v];
    if (path) return save({ ...ov, javaPath: path }, `Java ${v} 경로로 바꿨어요. 다음에 게임을 켤 때부터 적용돼요.`);
    showToast(`전체 설정에 Java ${v} 경로가 없어서 파일을 직접 골라요.`);
    return pickJava();
  };

  // ---- 이 인스턴스만 다르게 ----
  const own: Record<OwnKey, boolean> = {
    ram: ov.maxRam !== undefined || ov.minRam !== undefined,
    java: ov.javaPath !== undefined,
    jvm: ov.jvmArgs !== undefined,
    full: ov.fullScreen !== undefined,
    size: ov.width !== undefined || ov.height !== undefined,
    hooks: HOOK_FIELDS.some((f) => ov[f.key] !== undefined),
  };

  const source = inst.source && inst.source.provider !== 'file' ? `${PROVIDER_LABEL[inst.source.provider] ?? inst.source.provider} · ${inst.source.title || ''} ${inst.source.versionName}`.trim() : '';

  // ---- 오른쪽 목차 ----
  const sections: { id: string; label: string; dot: boolean }[] = [
    { id: 'is-info', label: '정보', dot: false },
    ...(inst.managed ? [{ id: 'is-server', label: '서버', dot: false }] : []),
    { id: 'is-mem', label: '메모리', dot: own.ram },
    { id: 'is-adv', label: '고급 설정', dot: own.java || own.jvm || own.hooks },
    { id: 'is-win', label: '게임 창', dot: own.full || own.size },
    ...(!inst.managed ? [{ id: 'is-join', label: '서버 자동 접속', dot: false }] : []),
    { id: 'is-manage', label: '관리', dot: false },
  ];
  const [current, setCurrent] = useState('is-info');
  const held = useRef(false); // 목차를 눌러 스크롤이 가는 동안은 누른 것을 켜 둔다
  useEffect(() => {
    const scroller = wrap.current?.closest('.ip-body');
    if (!scroller) return;
    const onScroll = () => {
      if (held.current) return;
      const top = scroller.getBoundingClientRect().top;
      let cur = sections[0].id;
      for (const s of sections) {
        const el = wrap.current?.querySelector(`#${s.id}`);
        if (el && el.getBoundingClientRect().top - top < 120) cur = s.id;
      }
      // 맨 아래까지 내렸으면 마지막 것 (짧은 끝 칸은 위까지 못 올라온다)
      if (scroller.scrollTop > 0 && scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 4) cur = sections[sections.length - 1].id;
      setCurrent(cur);
    };
    // 다 갔거나 직접 굴리면 다시 스크롤 자리를 따른다
    const release = () => {
      held.current = false;
    };
    const frees = ['scrollend', 'wheel', 'pointerdown', 'keydown'];
    scroller.addEventListener('scroll', onScroll, { passive: true });
    frees.forEach((n) => scroller.addEventListener(n, release, { passive: true }));
    return () => {
      scroller.removeEventListener('scroll', onScroll);
      frees.forEach((n) => scroller.removeEventListener(n, release));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [inst.managed]);
  const jump = (id: string) => {
    held.current = true;
    wrap.current?.querySelector(`#${id}`)?.scrollIntoView({ behavior: reducedMotion() ? 'auto' : 'smooth', block: 'start' });
    setCurrent(id);
  };

  return (
    <div className="is-wrap" ref={wrap}>
      <div className="is-sheet">
        <Sec id="is-info" icon={''} title="정보">
          <div className="is-facts">
            <span className="is-k">이름</span>
            <span className="is-v is-v-name">{inst.name}</span>
            <span className="is-a">
              <button type="button" className="outline-button" onClick={onRename}>
                바꾸기
              </button>
            </span>

            <span className="is-k">버전</span>
            <span className="is-v">
              {versionLine(inst)}
              {fixed && <span className="versions"> · 서버가 정해요</span>}
            </span>
            <span className="is-a">
</span>

            {source && (
              <>
                <span className="is-k">모드팩</span>
                <span className="is-v">{source}</span>
                <span className="is-a"></span>
              </>
            )}

            <span className="is-k">홈 배경{ownBg && <OwnDot />}</span>
            <span className="is-v">
              {backgrounds.length ? (
                <Dropdown value={ownBg} ariaLabel="홈 배경" className="is-pick" field={false} fit options={[{ value: '', label: '전체 설정 따르기' }, ...backgrounds.map((b) => ({ value: b.id, label: b.name }))]} onChange={saveBg} />
              ) : (
                <span className="versions">전체 설정 › 꾸미기에서 배경을 더하면 고를 수 있어요</span>
              )}
            </span>
            <span className="is-a">
              {ownBg && (
                <button type="button" className="outline-button" onClick={() => saveBg('')}>
                  되돌리기
                </button>
              )}
            </span>

            <span className="is-k">아이콘</span>
            <span className="is-v">
              <span className="is-art">
                <InstArt inst={inst} />
              </span>
              <span className="versions">{inst.icon ? '' : '16×16 그림판으로 직접 그려요'}</span>
            </span>
            <span className="is-a">
              <button type="button" className="outline-button" disabled={busy} onClick={() => setPainting(true)}>
                그리기
              </button>
              {inst.icon && (
                <button type="button" className="outline-button" disabled={busy} onClick={() => void clearIcon()}>
                  지우기
                </button>
              )}
              <IconPainterDialog open={painting} inst={inst} onClose={() => setPainting(false)} />
            </span>

            <InstanceLookRows inst={inst} />

            <span className="is-k">폴더</span>
            <span className="is-v versions">모드·월드·설정 파일이 들어 있는 곳</span>
            <span className="is-a">
              <button type="button" className="outline-button" onClick={() => invoke('instance_open_folder', { id: inst.id })}>
                열기
              </button>
            </span>
          </div>
              {canChangeVersion && !fromPack && (
                <details className="is-more is-ver" open={start === 'version' || undefined}>
                  <summary>
                    마인크래프트 버전 · 모드 로더 바꾸기
                    <Ico g={G.chevDown} />
                  </summary>
                  <div className="is-more-body">
                    <p className="versions">버전을 바꿔도 모드·월드 파일은 그대로 두고, 다음에 플레이할 때 새 버전을 받아요.</p>
                    <VersionTab key={inst.id} inst={inst} busy={busy} askUser={askUser} onChanged={onChanged} hideNow />
                  </div>
                </details>
              )}
        </Sec>

        {inst.managed && <ServerPanel update={update} onServerMods={onServerMods} />}

        <Sec id="is-mem" icon={''} title="메모리" global="memory">
          {!info || !g ? (
            <p className="versions">불러오는 중…</p>
          ) : (
            <>
              <Row
                title="메모리 설정"
                desc={all && ram ? ramAdvice(ram) : undefined}
                own={own.ram}
                onFollow={() => follow('maxRam', 'minRam')}
                below={<RamSlider label="이 인스턴스에 줄 메모리" range={ram} value={ramLive ?? ramValue} onInput={setRamLive} onCommit={(mb) => save({ ...ov, maxRam: mb })} />}
              >
                <span className="is-value">{gbNumber(ramLive ?? ramValue)}GB</span>
              </Row>
            </>
          )}
        </Sec>

        <Sec id="is-adv" icon={'\uE713'} title="고급 설정" global="java">
          {!info || !g ? (
            <p className="versions">불러오는 중…</p>
          ) : (
            <div className="is-adv">
              {canChangeVersion && inst.loader !== 'vanilla' && (
                <div className="is-field">
                  <span id="is-lv-label">현재 모드 로더 버전</span>
                  <Dropdown
                    value={inst.loaderVersion}
                    labelledBy="is-lv-label"
                    disabled={busy || lvBusy || !lvList.length}
                    onChange={onLoaderVersion}
                    options={(lvList.some((v) => v.version === inst.loaderVersion) ? lvList : [{ version: inst.loaderVersion, recommended: false }, ...lvList]).map((v) => ({
                      value: v.version,
                      label: `${loaderLabel(inst.loader)} - ${v.version}${v.recommended ? ' (추천)' : ''}`,
                    }))}
                  />
                </div>
              )}
              <div className="is-field">
                <span id="is-java-label">Java 버전{own.java && <OwnDot />}</span>
                <Dropdown value={javaValue} options={javaOptions} onChange={onJavaChange} labelledBy="is-java-label" />
                {ov.javaPath && <span className="versions is-wrap-any">{ov.javaPath}</span>}
              </div>
              <div className="is-field">
                <div className="is-field-top">
                  <span id="is-jvm-label">JVM 옵션{own.jvm && <OwnDot />}</span>
                  <FollowButton own={own.jvm} what="JVM 옵션" onClick={() => follow('jvmArgs')} />
                </div>
                <textarea
                  className="text-input mono is-jvm"
                  rows={3}
                  value={jvm}
                  aria-labelledby="is-jvm-label"
                  placeholder="잘 모르면 그대로 두세요"
                  onChange={(e) => setJvm(e.target.value)}
                  onBlur={() => {
                    if (jvm !== (ov.jvmArgs ?? g.jvmArgs)) save({ ...ov, jvmArgs: jvm });
                  }}
                />
                <span className="versions">
                  {all && `${own.jvm ? '이 인스턴스만의 값' : '전체 설정의 값'}: ${jvmLabel(ov.jvmArgs ?? g.jvmArgs, all.defaultJvmArgs)} · `}칸을 벗어나면 저장돼요.
                </span>
              </div>
              <p className="versions">{HOOK_WARNING} 이 인스턴스만 다르게 적을 수 있고, 비워 두면 이 인스턴스는 쓰지 않아요.</p>
              {HOOK_FIELDS.map((f) => (
                <InstanceHookField
                  key={f.key}
                  field={f}
                  seq={hookSeq[f.key]}
                  value={ov[f.key] ?? g[f.key] ?? ''}
                  own={ov[f.key] !== undefined}
                  ownDot={<OwnDot />}
                  onCommit={(text) => save({ ...ov, [f.key]: text })}
                  onReset={() => save(without(f.key), '전체 설정을 따라요.')}
                />
              ))}
            </div>
          )}
        </Sec>

        <Sec id="is-win" icon={''} title="게임 창" global="window">
          {!info || !g ? (
            <p className="versions">불러오는 중…</p>
          ) : (
            <>
              <Row title="전체 화면으로 실행" own={own.full} onFollow={() => follow('fullScreen')}>
                <Switch id={`iset-full-${inst.id}`} label="전체 화면으로 실행" checked={full} onChange={(v) => save({ ...ov, fullScreen: v })} />
              </Row>
              <Row
                title="창 크기"
                desc={full ? '전체 화면이라 쓰지 않아요' : '전체 화면이 꺼져 있을 때 써요'}
                own={own.size}
                onFollow={() => {
                  setCustomOpen(false);
                  void follow('width', 'height');
                }}
                below={
                  <div className={`is-size${full ? ' off' : ''}`}>
                    <div className="is-seg" role="group" aria-label="게임 창 크기">
                      {SIZE_PRESETS.map((size) => {
                        const active = !custom && size === sizeKey;
                        return (
                          <button
                            key={size}
                            type="button"
                            aria-pressed={active}
                            onClick={() => {
                              setCustomOpen(false);
                              const [nw, nh] = size.split('x').map(Number);
                              saveSize(nw, nh);
                            }}
                          >
                            {size.replace('x', ' × ')}
                          </button>
                        );
                      })}
                      <button type="button" aria-pressed={custom} onClick={() => setCustomOpen(true)}>
                        직접 입력
                      </button>
                    </div>
                    {custom && (
                      <div className="is-custom">
                        <label>
                          <span className="versions">가로</span>
                          <input
                            className="text-input narrow"
                            type="number"
                            min="320"
                            max="7680"
                            value={wText}
                            onChange={(e) => setWText(e.target.value)}
                            onBlur={() => commitSize('width')}
                            onKeyDown={enterToBlur}
                          />
                        </label>
                        <span aria-hidden="true">×</span>
                        <label>
                          <span className="versions">세로</span>
                          <input
                            className="text-input narrow"
                            type="number"
                            min="240"
                            max="4320"
                            value={hText}
                            onChange={(e) => setHText(e.target.value)}
                            onBlur={() => commitSize('height')}
                            onKeyDown={enterToBlur}
                          />
                        </label>
                      </div>
                    )}
                  </div>
                }
              />
            </>
          )}
        </Sec>

        {/* 서버 인스턴스는 "서버" 묶음의 "켜면 바로 서버에 접속"이 맡는다 */}
        {!inst.managed && (
          <Sec id="is-join" icon={''} title="서버 자동 접속" desc="게임을 켜면 이 서버로 바로 들어가요. 마인크래프트 1.20 이상에서 동작해요. 비워 두면 꺼져요.">
            {!info ? (
              <p className="versions">불러오는 중…</p>
            ) : (
              <>
                <div className="is-row">
                  <input
                    className="text-input mono"
                    value={addr}
                    placeholder="예: play.example.com:25565"
                    aria-label="자동으로 들어갈 서버 주소"
                    onChange={(e) => setAddr(e.target.value)}
                    onBlur={() => {
                      const v = addr.trim();
                      if (v === (ov.autoConnect ?? '')) return;
                      save(v ? { ...ov, autoConnect: v } : without('autoConnect'), v ? '저장했어요. 다음에 게임을 켤 때 이 서버로 들어가요.' : '자동 접속을 껐어요.');
                    }}
                    onKeyDown={enterToBlur}
                  />
                </div>
                <Row title="서버가 켜져 있을 때만 접속" desc="서버가 꺼져 있으면 접속하지 않고 메인 화면으로 시작해요">
                  <Switch
                    id={`iset-online-${inst.id}`}
                    label="서버가 켜져 있을 때만 접속"
                    checked={ov.autoConnectOnlyOnline ?? g?.autoConnectOnlyOnline ?? true}
                    disabled={!addr.trim()}
                    onChange={(v) => save(v === (g?.autoConnectOnlyOnline ?? true) ? without('autoConnectOnlyOnline') : { ...ov, autoConnectOnlyOnline: v }, '저장했어요.')}
                  />
                </Row>
              </>
            )}
          </Sec>
        )}

        <Sec id="is-manage" icon={''} title="관리">
          {inst.loader !== 'vanilla' && (
            <Row title="실행 전 모드 확인" desc="켜기 전에 같은 모드 두 개·빠진 필수 모드·안 맞는 모드를 찾아 알려 줘요">
              <Switch
                id={`iset-modcheck-${inst.id}`}
                label="실행 전 모드 확인"
                checked={ov.modCheck ?? g?.modCheck ?? true}
                onChange={(v) => save(v === (g?.modCheck ?? true) ? without('modCheck') : { ...ov, modCheck: v }, '저장했어요.')}
              />
            </Row>
          )}
          <Row title="게임 파일 고치기" desc="게임이 안 켜질 때 써요. 깨진 파일만 다시 받고 모드·월드는 건드리지 않아요.">
            <button type="button" className="outline-button" disabled={busy || !selected || Boolean(view?.busy)} onClick={() => getPlayActions().startGame('verify')}>
              고치기
            </button>
          </Row>
          {!inst.locked && (
            <Row title="인스턴스 지우기" desc="폴더 전체를 휴지통으로 보내요. 월드·스크린샷도 같이 가요.">
              <button type="button" className="outline-button danger" disabled={busy} onClick={onRemove}>
                지우기
              </button>
            </Row>
          )}
        </Sec>
      </div>

      <nav className="is-toc" aria-label="설정 목차">
        <span className="versions">이 인스턴스</span>
        {sections.map((s) => (
          <button key={s.id} type="button" className={current === s.id ? 'on' : ''} aria-current={current === s.id ? 'true' : undefined} onClick={() => jump(s.id)}>
            {s.label}
            {s.dot && <OwnDot />}
          </button>
        ))}
      </nav>
    </div>
  );
}
