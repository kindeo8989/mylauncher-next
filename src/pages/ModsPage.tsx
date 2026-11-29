// 모드 화면: 서버 모드 목록과 내 mods 폴더를 비교한 결과를 필수·자작·선택 모드로 나눠 보여 준다.
// 목록 정보는 lib/modsStore.ts에 있고, 줄은 pages/mods/rows.tsx, 셰이더 탭은 pages/mods/shaders.tsx가 그린다.
import { useCallback, useDeferredValue, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useApp } from '../app/AppContext';
import InstanceTag from '../layout/InstanceTag';
import { formatSize } from '../lib/format';
import { inTauri, invoke } from '../lib/tauri';
import { instanceChanged, openInstanceManage } from '../lib/playFlow';
import { commitModResult, getMods, loadModList, subscribeMods } from '../lib/modsStore';
import { getSettingsData } from '../lib/settingsStore';
import { startSpin, stopSpin } from '../lib/ui';
import type { DuplicateRow, LocalModRow, ModActionResult, ModRow } from '../lib/modTypes';
import { GLYPH, Icon, isLocalList, localMod, MOD_PENDING, modMatches, relativeTime, StatusEl } from './mods/helpers';
import { applyLocalMeta, ConfigRow, LocalRow, OptionalRow, OtherRow, OwnRow, PackRow, RequiredRow } from './mods/rows';
import { ShaderDetail, ShaderSection, useShaders } from './mods/shaders';
import { ServerModList } from './mods/ServerModList';

// 필수 모드 묶음을 펼쳐 두었는지 기억한다 (처음에는 접힌 상태. 필수 모드는 끌 수 없고 개수가 많아서)
const REQUIRED_OPEN_KEY = 'modsRequiredExpanded';
const readRequiredOpen = () => {
  try {
    return localStorage.getItem(REQUIRED_OPEN_KEY) === 'open';
  } catch {
    return false; // 못 읽으면 접힌 상태로 시작한다
  }
};
const reducedMotion = () => document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

// 섹션 하나: 제목과 "N개"가 붙은 목록 상자. 보일 줄이 하나도 없으면 섹션 전체를 숨긴다.
function Section({ id, listId, title, note, count, shown, children }: { id: string; listId: string; title: string; note?: string; count: number; shown: boolean; children: React.ReactNode }) {
  return (
    <section className="mods-section" id={id} hidden={!shown || count === 0}>
      <div className="section-head">
        <h2>{title}</h2>
        <span className="section-note">{note}</span>
        <span className="section-count" id={`${id}-count`}>{`${count}개`}</span>
      </div>
      <div className="mod-card">
        <ul className="mod-list stagger" id={listId}>{children}</ul>
      </div>
    </section>
  );
}

// 서버 모드 화면인데 다른 인스턴스를 골라 둔 경우: RPG 서버 인스턴스의 모드를 읽기 전용으로 보여 준다.
// 켜기·끄기·받기는 게임 시작 흐름이 고른 인스턴스를 쓰므로, 위쪽 안내에서 서버로 바꾼 뒤에 한다.
interface NoticeInstance {
  id: string;
  name: string;
  managed: string | null;
}
function ServerReadOnly({ active }: { active: boolean }) {
  const [state, setState] = useState<{ current?: NoticeInstance; server?: NoticeInstance }>({});
  const [error, setError] = useState('');
  const load = useCallback(() => {
    if (!inTauri) return;
    invoke<{ ok: boolean; active?: string; instances?: NoticeInstance[] }>('instances_list')
      .then((r) => r.ok && setState({ current: r.instances?.find((i) => i.id === r.active), server: r.instances?.find((i) => i.managed) }))
      .catch(() => {});
  }, []);
  useEffect(() => {
    if (active) load();
  }, [active, load]);
  const { current, server } = state;
  const serverName = server?.name ?? 'RPG 서버';
  const backToServer = async () => {
    if (!server) return;
    const r = await invoke<{ ok: boolean; error?: string }>('instance_select', { id: server.id }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) return setError(r.error ?? '바꾸지 못했어요.');
    setError('');
    instanceChanged();
  };
  return (
    <>
      <div className="mods-readonly-banner" role="note">
        <div className="mods-readonly-text">
          <strong>{current ? `지금은 '${current.name}' 인스턴스를 골라 두었어요` : '지금은 다른 인스턴스를 골라 두었어요'}</strong>
          <span className="versions">{serverName}의 모드를 보기만 할 수 있어요. 켜고 끄거나 받으려면 {serverName}로 바꿔요.</span>
        </div>
        <div className="inst-actions">
          <button className="outline-button inst-primary" type="button" disabled={!server} onClick={backToServer}>
            {serverName}로 바꾸기
          </button>
          {current && (
            <button className="outline-button" type="button" onClick={() => openInstanceManage(current.id, 'mods')}>
              {`'${current.name}' 모드 관리`}
            </button>
          )}
        </div>
      </div>
      {error && <p className="versions bad" role="status">{error}</p>}
      <ServerModList active={active} getHint={`${serverName}로 바꾸고 플레이하면 자동으로 받아요`} />
    </>
  );
}

export default function ModsPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const mods = useSyncExternalStore(subscribeMods, getMods);
  const { result, meta, checkedAt, spinning, download } = mods;

  const [filter, setFilter] = useState('all');
  const [query, setQuery] = useState('');
  const q = useDeferredValue(query); // 글자마다 수백 줄을 다시 그리면 타자가 밀려서, 입력이 잠깐 멈췄을 때 그린다
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [requiredOpen, setRequiredOpen] = useState(readRequiredOpen);
  const [requiredNoStagger, setRequiredNoStagger] = useState(false); // 필수 칸을 펼칠 때 줄들이 하나씩 다시 나타나지 않게
  const [note, setNote] = useState(''); // 직접 넣은 모드 칸의 안내 글 자리에 결과를 잠깐 보여 준다
  const [linkError, setLinkError] = useState('');
  const [folderLabel, setFolderLabel] = useState('모드 폴더 열기');
  const [, setTick] = useState(0);
  const noteTimer = useRef<number | undefined>(undefined);
  const folderTimer = useRef<number | undefined>(undefined);
  const refreshButton = useRef<HTMLButtonElement>(null);
  const requiredCard = useRef<HTMLDivElement>(null);
  const requiredAnimation = useRef<Animation | null>(null);
  const animateNext = useRef(false);
  const shaders = useShaders(result);

  // ---- 불러오기 ----
  // 모드 화면을 열 때마다 최신 상태로 다시 불러온다. 제목 줄 새로고침·F5는 서버에 다시 묻는다.
  useEffect(() => {
    if (active) loadModList(false);
  }, [active]);
  useEffect(() => registerRefresh('mods', () => loadModList(true)), [registerRefresh]);
  // 인스턴스를 바꾸면 셰이더 정보는 옛 것을 버리고, 셰이더 탭이 열려 있으면 바로 다시 읽는다
  useEffect(() => {
    const reset = () => {
      shaders.reset();
      if (filter === 'shader') shaders.load();
    };
    window.addEventListener('mylauncher:instance-changed', reset);
    return () => window.removeEventListener('mylauncher:instance-changed', reset);
  }, [shaders, filter]);
  // 직접 "확인"을 눌렀을 때만 새로고침 아이콘을 돌린다
  useEffect(() => {
    const button = refreshButton.current;
    if (!button) return;
    if (spinning) startSpin(button);
    else stopSpin(button);
  }, [spinning]);
  // "마지막 확인 N분 전" 글자가 오래되지 않게 30초마다 다시 쓴다 (모드 화면이 열려 있을 때만)
  useEffect(() => {
    if (!active) return;
    const t = window.setInterval(() => setTick((n) => n + 1), 30_000);
    return () => window.clearInterval(t);
  }, [active]);
  useEffect(
    () => () => {
      window.clearTimeout(noteTimer.current);
      window.clearTimeout(folderTimer.current);
    },
    [],
  );

  const showNote = (text: string) => {
    setNote(text);
    window.clearTimeout(noteTimer.current);
    noteTimer.current = window.setTimeout(() => setNote(''), 4000);
  };
  // 켜기/끄기·지우기 결과를 화면에 반영한다. 파일 이름이 바뀌므로 아이콘·이름 정보도 새 이름 쪽으로 옮겨 둔다.
  const applyLocal = (res: ModActionResult | null, oldFile: string, message: string) => {
    if (!res || !res.ok) return showNote((res && res.error) || '바꾸지 못했어요.');
    applyLocalMeta(res, oldFile);
    if (res.changed) setSelectedId(`file:${res.changed}`);
    commitModResult(res);
    showNote(res.localError || message);
  };

  // ---- 보이는 것 정하기 ----
  const list = result && result.ok ? result : null; // 목록을 가져왔을 때만
  const listOk = list !== null;
  const localOnly = isLocalList(result);
  // 선택·자작·필수 탭은 서버 모드 목록이 있는 인스턴스에서만 쓴다
  const shownFilter = localOnly && ['optional', 'own', 'required'].includes(filter) ? 'all' : filter;
  const searching = q.trim() !== '';
  const own = list ? list.required.filter((m) => m.own && modMatches(m, q)) : [];
  const required = list ? list.required.filter((m) => !m.own && modMatches(m, q)) : [];
  const optional = list ? list.optional.filter((m) => modMatches(m, q)) : [];
  const packs = list ? (list.optionalPacks || []).filter((p) => modMatches(p, q)) : [];
  const configs = list ? (list.configs || []).filter((c) => !searching || c.name.toLowerCase().includes(q.trim().toLowerCase())) : [];
  const localList = localOnly && list ? (list.localMods || []).map((item) => localMod(item, meta)).filter((m) => modMatches(m, q)) : [];
  const dupByFile = new Map<string, DuplicateRow>(((list && list.duplicates) || []).map((d) => [d.file, d]));
  // 직접 넣은 모드(서버 목록에 없는 파일): 검색은 파일 이름과 jar 안의 모드 이름 둘 다 본다. 같은 모드가 두 개인 파일을 맨 위로
  const others: string[] = ((result && result.others) || [])
    .filter((name: string) => {
      const m = meta[name];
      const ql = q.trim().toLowerCase();
      return !ql || name.toLowerCase().includes(ql) || Boolean(m && m.name && m.name.toLowerCase().includes(ql));
    })
    .sort((x: string, y: string) => Number(dupByFile.has(y)) - Number(dupByFile.has(x)));

  // 오른쪽 상세 칸은 지금 고른 탭에 보이는 서버 모드만 (전체 탭이면 모두) 안에서 고른다.
  const kinds: Record<string, ModRow[]> = {
    optional: list ? list.optional : [],
    own: list ? list.required.filter((m) => m.own) : [],
    required: list ? list.required.filter((m) => !m.own) : [],
  };
  let selectable: (ModRow | LocalModRow)[] = [];
  if (listOk) {
    if (localOnly) selectable = localList;
    else if (kinds[shownFilter]) selectable = kinds[shownFilter];
    else {
      // 전체 탭에서 필수 모드 칸이 접혀 있으면 필수 모드는 안 보이므로 고르지 않는다 (검색 중에는 펼쳐져 있다)
      const requiredShown = requiredOpen || query.trim() !== '';
      selectable = [...kinds.optional, ...kinds.own, ...(requiredShown ? kinds.required : [])];
    }
  }
  // 아직 아무것도 안 골랐으면(또는 고른 모드가 지금 탭에 없으면) 받을 모드 → 자작 모드 → 첫 모드 순서로 하나를 고른다.
  const pickDefault = () => {
    const m = selectable.find((x) => (x.optional ? x.pending === 'download' : x.status !== 'installed')) || selectable.find((x) => x.own) || selectable[0];
    return m ? m.id : null;
  };
  const effectiveId = selectable.some((m) => m.id === selectedId) ? selectedId : pickDefault();
  const mod = selectable.find((m) => m.id === effectiveId);
  // 다른 모드를 고르면 원본 링크 오류 글은 지운다
  useEffect(() => setLinkError(''), [effectiveId]);
  const onSelect = (id: string) => setSelectedId(id);

  const sectionShown = (n: number, allowed: boolean) => allowed && n > 0;
  const showRequired = shownFilter === 'all' || shownFilter === 'required';
  const showOwn = shownFilter === 'all' || shownFilter === 'own';
  const showOptional = shownFilter === 'all' || shownFilter === 'optional';
  const othersCount = localOnly ? localList.length : others.length;
  const anyShown =
    listOk &&
    (sectionShown(required.length, showRequired) || sectionShown(own.length, showOwn) || sectionShown(optional.length, showOptional) || sectionShown(packs.length, showOptional) || sectionShown(configs.length, shownFilter === 'all')) ||
    sectionShown(othersCount, shownFilter === 'all');

  // ---- 필수 모드 칸 접기·펼치기 ----
  // "필수" 탭이거나 검색 중이면 늘 펼친다 (접기 화살표도 숨김). 그 밖(전체 탭)에서는 사용자가 마지막으로 고른 상태를 쓴다.
  const forcedOpen = searching || shownFilter === 'required';
  const open = requiredOpen || forcedOpen;
  // 필수 모드 칸이 펼쳐지고 접힐 때 높이와 투명도를 부드럽게 바꾼다. "움직임 줄이기"나 윈도우의 동작 줄이기를 켠 사람에게는 바로 바꾼다.
  useLayoutEffect(() => {
    const card = requiredCard.current;
    if (!card) return;
    const animate = animateNext.current;
    animateNext.current = false;
    const current = requiredAnimation.current ? undefined : !card.hidden;
    if (animate && !reducedMotion() && open !== (requiredAnimation.current ? (card.dataset.target === 'open') : current)) {
      requiredAnimation.current?.cancel(); // 접히는 중에 다시 누르면 그 자리에서 이어서 반대로 간다
      const from = card.hidden ? 0 : card.offsetHeight;
      card.hidden = false;
      const to = open ? card.scrollHeight : 0;
      const anim = card.animate(
        [
          { height: `${from}px`, opacity: open ? 0 : 1 },
          { height: `${to}px`, opacity: open ? 1 : 0 },
        ],
        { duration: 850, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', fill: 'forwards' },
      );
      requiredAnimation.current = anim;
      card.dataset.target = open ? 'open' : 'closed';
      anim.finished.then(
        () => {
          requiredAnimation.current = null;
          card.hidden = !open;
          anim.cancel();
        },
        () => {
          // 다른 동작이 이 애니메이션을 끊었다
        },
      );
    } else {
      requiredAnimation.current?.cancel();
      requiredAnimation.current = null;
      card.hidden = !open;
    }
  }, [open]);

  const toggleRequired = () => {
    if (forcedOpen) return; // 필수 탭·검색 중에는 늘 펼쳐 둔다
    const next = !requiredOpen;
    try {
      localStorage.setItem(REQUIRED_OPEN_KEY, next ? 'open' : 'closed');
    } catch {
      // 기억하지 못해도 지금 화면에는 적용한다
    }
    setRequiredNoStagger(true);
    animateNext.current = true;
    setRequiredOpen(next);
  };

  // ---- 위쪽 상태 알약 ----
  // 서버와 같으면 청록 점, 받을 게 있으면 금색과 [모두 받기], 받는 중이면 진행 막대, 목록을 못 받았으면 빨간 점과 [다시 시도].
  const downloading = download.running && download.phase === 'prep';
  let kind = 'loading';
  let pillText = '모드 목록을 불러오는 중…';
  let pillButton = '';
  let sub = '서버에 맞춰 자동으로 받아요';
  if (downloading) {
    kind = 'busy';
    pillText = download.stage || '받는 중…';
    sub = '다 받으면 목록이 새로 바뀌어요';
  } else if (result && !result.ok) {
    kind = 'error';
    pillText = '모드 목록을 못 받았어요';
    pillButton = '다시 시도';
    sub = result.error;
  } else if (result) {
    const checked = `마지막 확인 ${relativeTime(checkedAt)}`;
    const toGet: { size?: number }[] = [
      ...result.required.filter((m) => m.status !== 'installed'),
      ...result.optional.filter((m) => m.pending === 'download'),
      ...(result.optionalPacks || []).filter((p) => p.pending === 'download'),
    ];
    if (toGet.length === 0) {
      kind = 'ok';
      // 직접 관리하는 인스턴스: 개수는 아래 목록 제목("설치된 모드 N개")에 있으니 여기서는 관리 방식만
      pillText = result.unmanaged ? '직접 관리' : `서버와 같아요 · ${result.required.length + result.optional.length}개`;
      sub = `Minecraft ${result.minecraft} · ${getSettingsData()?.info.forge ?? 'Forge 47.4.26'} · ${checked}`;
    } else {
      kind = 'new';
      const bytes = toGet.reduce((sum, m) => sum + (m.size || 0), 0);
      pillText = `받을 모드 ${toGet.length}개 · ${formatSize(bytes)}`;
      pillButton = '모드 받기'; // 홈·인스턴스 카드와 같은 이름
      sub = `게임을 시작할 때도 자동으로 받아요 · ${checked}`;
    }
  }
  // 먼저 받아 보기를 켠 경우, 어떤 목록을 쓰는지 한 줄 덧붙인다 (시험판은 문제가 있을 수 있어서)
  if (result && result.ok && result.channel === 'preview') sub += ' · 먼저 받아 보기(시험판 목록)';
  else if (result && result.ok && result.previewMissing) sub += ' · 시험판 목록이 없어 정식 목록';
  // 직접 관리하는 인스턴스: 이름·버전·모드 로더는 바로 위 인스턴스 줄에 이미 있으니 설명 줄을 비운다 (같은 말이 두 줄 겹치지 않게)
  if (localOnly) sub = '';

  // ---- 직접 넣은 모드 칸의 제목·안내 ----
  const othersTitle = list?.unmanaged ? '설치된 모드' : listOk ? '직접 넣은 모드' : '내 PC에 있는 모드 파일';
  const othersNote = note || (list?.unmanaged ? '이 인스턴스의 mods 폴더에 있는 모드예요.' : listOk ? '런처가 관리하지 않아요. 지우거나 바꾸지 않고 그대로 둬요.' : '서버 목록과 비교하지 못해서 파일 이름만 보여 줘요.');

  const searchLabel = filter === 'shader' ? '셰이더팩 이름으로 찾기' : '모드 이름으로 찾기';
  const isShader = shownFilter === 'shader';

  // 탭을 바꾸면 그 탭에 맞게 다시 그린다 (셰이더 탭은 열 때마다 폴더를 새로 읽는다)
  const pickFilter = (f: string) => {
    setFilter(f);
    if (f === 'shader') shaders.load();
  };

  const openLink = async () => {
    let message = '';
    try {
      message = await window.launcher.openModLink(mod?.fileName ?? '');
    } catch {
      message = '링크를 열지 못했어요.';
    }
    setLinkError(message);
  };

  const openFolder = async () => {
    let failed = false;
    try {
      failed = Boolean(await window.launcher.openModsFolder());
    } catch {
      failed = true;
    }
    if (!failed) return;
    setFolderLabel('폴더를 열지 못했어요');
    window.clearTimeout(folderTimer.current);
    folderTimer.current = window.setTimeout(() => setFolderLabel('모드 폴더 열기'), 2000);
  };

  const detailKind = mod
    ? mod.local
      ? `직접 관리하는 모드${mod.version ? ` · ${mod.version}` : ''}`
      : mod.own
        ? `자작${mod.author ? ` · ${mod.author} 제작` : ''}`
        : mod.optional
          ? '선택 · 내 PC에만 적용돼요'
          : '필수 · 서버와 같아야 해요'
    : '';
  const detailAuthor = mod && !mod.own && mod.author ? `제작: ${mod.author}` : '';
  // 상태 줄: 파일 상태 + 다음 게임 시작 때 일어날 일. 꺼 둔 선택 모드는 받지 않으므로 "받아야 함" 같은 파일 상태를 보여 주지 않는다.
  const showStatus = mod && !mod.local && (!mod.optional || mod.enabled);
  const showPending = mod && mod.pending;

  // 서버 인스턴스가 아닌 인스턴스를 골라 두었으면 목록 대신 갈 길을 안내한다 (그 인스턴스의 모드는 관리 화면 › 모드 탭)
  if (localOnly) {
    return (
      <section className="page mods-page" data-page="mods" hidden={!active}>
        <div className="page-head">
          <div>
            <h1>서버 모드</h1>
          </div>
        </div>
        <ServerReadOnly active={active} />
      </section>
    );
  }

  return (
    <section className={`page mods-page${searching ? ' no-stagger' : ''}`} data-page="mods" hidden={!active}>
      <div className="page-head">
        <div>
          <div className="mods-title">
            <h1>서버 모드</h1>
            {/* 상태 알약 (홈의 런처 업데이트 알약과 같은 모양) */}
            <div className="mods-pill" id="mods-pill" data-kind={kind} role="status">
              <span className="mods-pill-dot" aria-hidden="true"></span>
              <span className="icon mods-pill-icon" aria-hidden="true">{""}</span>
              <span id="mods-pill-text">{pillText}</span>
              <span className="mods-pill-bar" aria-hidden="true">
                <span id="mods-pill-fill" style={{ transform: `scaleX(${downloading && download.progress != null ? download.progress / 100 : 0})` }}></span>
              </span>
              <button
                className="mods-pill-button"
                id="mods-pill-button"
                type="button"
                hidden={!pillButton}
                // 게임이 켜져 있는 동안에는 받을 수 없다 (게임이 모드 파일을 쓰고 있다)
                disabled={kind === 'new' && download.running}
                // [모두 받기]는 홈의 [업데이트]처럼 받기만 하고 게임은 켜지 않는다 (로그인 없이도 된다). [다시 시도]는 목록을 새로 받는다.
                onClick={() => (kind === 'new' ? window.dispatchEvent(new Event('mylauncher:start-update')) : loadModList(true))}
              >
                {pillButton}
              </button>
            </div>
          </div>
          {/* 인스턴스 이름 줄과 상태 설명을 한 줄에 둔다 (좁으면 아래로 넘어간다) */}
          <div className="mods-meta">
            <InstanceTag />
            <p className="page-sub" id="mods-sub" hidden={!sub}>{sub}</p>
          </div>
          {/* 종류 탭: 제목 줄이 붐비지 않게 제목·설명 아래 줄에 따로 둔다 (서버 목록이 없으면 쓸 곳이 없다) */}
          <div className="filter-chips mods-tabs" role="group" aria-label="모드 종류" hidden={!listOk}>
            {[
              ['all', '전체'],
              ['optional', '골라 쓰기'],
              ['own', '자작'],
              ['required', '필수'],
              ['shader', '셰이더'],
            ].map(([f, label]) => (
              <button
                className={`filter-chip${shownFilter === f ? ' active' : ''}`}
                type="button"
                key={f}
                data-filter={f}
                aria-pressed={shownFilter === f}
                hidden={localOnly && ['optional', 'own', 'required'].includes(f)}
                onClick={() => pickFilter(f)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
        <div className="page-head-actions">
          <button className="outline-button" id="mods-refresh" type="button" ref={refreshButton} disabled={mods.loading} onClick={() => loadModList(true)}>
            <span className="icon" aria-hidden="true">{""}</span>
            {/* 버튼 이름에 무엇을 확인하는지 쓴다: 서버 인스턴스는 서버 모드 목록, 그 밖은 mods 폴더를 다시 읽는다 */}
            {localOnly ? '다시 읽기' : '서버 모드 확인'}
          </button>
          <button className="outline-button" id="mods-open-folder" type="button" onClick={openFolder}>
            <span className="icon" aria-hidden="true">{""}</span>
            {folderLabel}
          </button>
        </div>
      </div>
      {/* 왼쪽은 검색칸 + 모드 목록이 든 패널(패치노트 목록처럼 패널 안에서만 스크롤), 오른쪽은 고른 모드의 작은 상세 칸 */}
      <div className="mods-body">
        <div className="mods-side">
          <div className="mods-lists">
            {/* 검색칸은 목록과 같은 칸 안에 두고 맨 위에 붙여 둔다. 그래야 스크롤바 자리가 있어도 검색칸과 줄들의 양쪽 끝이 맞는다 */}
            <div className="mods-tools" hidden={!listOk}>
              <label className="search-box">
                <span className="icon" aria-hidden="true">{""}</span>
                <input type="search" id="mods-search" placeholder={searchLabel} aria-label={searchLabel} autoComplete="off" value={query} onChange={(e) => setQuery(e.target.value)} />
              </label>
            </div>
            {/* 모드 목록을 처음 받는 동안 보이는 빈 뼈대 줄 */}
            <div className="skeleton mods-skeleton" id="mods-skeleton" aria-hidden="true" hidden={result !== null}>
              {[70, 55, 80, 45, 65, 50, 75, 60].map((w, i) => (
                <div className="skeleton-row" key={i}>
                  <span className="skeleton-dot"></span>
                  <span className={`skeleton-line w-${w}`}></span>
                </div>
              ))}
            </div>
            <Section id="mods-sec-optional" listId="mods-optional" title="골라 쓰는 모드" note="내 PC에만 적용돼요" count={optional.length} shown={showOptional}>
              {optional.map((m) => (
                <OptionalRow key={m.id} mod={m} selected={m.id === effectiveId} onSelect={onSelect} />
              ))}
            </Section>
            {/* 선택 리소스팩·셰이더팩: 서버 목록에서 선택(optional)으로 표시된 팩. 켠 팩만 다음 게임 시작 때 받는다 */}
            <Section id="mods-sec-packs" listId="mods-packs" title="선택 팩" note="리소스팩·셰이더팩 · 켠 것만 받아요" count={packs.length} shown={showOptional}>
              {packs.map((p) => (
                <PackRow key={p.path} pack={p} />
              ))}
            </Section>
            {/* 설정 파일: 서버 내용과 달라서 다음 게임 시작 때 덮어쓸 설정 파일. "내 설정 유지"를 켠 파일은 덮어쓰지 않는다 */}
            <Section id="mods-sec-configs" listId="mods-configs" title="설정 파일" note="내용이 달라서 서버 것으로 덮어쓸 파일이에요 · 지키고 싶으면 켜 두세요" count={configs.length} shown={shownFilter === 'all'}>
              {configs.map((c) => (
                <ConfigRow key={c.path} config={c} />
              ))}
            </Section>
            <Section id="mods-sec-own" listId="mods-own" title="자작 모드" note="서버가 친구들에게 자동으로 나눠 줘요" count={own.length} shown={showOwn}>
              {own.map((m) => (
                <OwnRow key={m.id} mod={m} selected={m.id === effectiveId} onSelect={onSelect} />
              ))}
            </Section>
            <section className={`mods-section${requiredNoStagger ? ' no-stagger' : ''}`} id="mods-sec-required" hidden={!showRequired || required.length === 0}>
              {/* 필수 모드는 개수가 많아서 제목 줄을 눌러 통째로 접었다 펼 수 있다 (제목 줄 어디를 눌러도 된다. 고른 상태는 다음에 켤 때도 기억한다) */}
              <div className={`section-head section-head-toggle${forcedOpen ? ' forced-open' : ''}`} id="mods-required-head" onClick={toggleRequired}>
                <h2>
                  <button className="section-toggle" id="mods-required-toggle" type="button" aria-expanded={open} aria-controls="mods-required-card">
                    <span className="icon section-chev" aria-hidden="true">{""}</span>
                    필수 모드
                  </button>
                </h2>
                <span className="section-note">서버와 같아야 해서 끌 수 없어요</span>
                <span className="section-count" id="mods-sec-required-count">{`${required.length}개`}</span>
              </div>
              <div className="mod-card" id="mods-required-card" ref={requiredCard}>
                <ul className="mod-list stagger" id="mods-required">
                  {required.map((m, i) => (
                    <RequiredRow key={m.id} mod={m} index={i + 1} selected={m.id === effectiveId} onSelect={onSelect} />
                  ))}
                </ul>
              </div>
            </section>
            <section className="mods-section" id="mods-sec-others" hidden={!sectionShown(othersCount, shownFilter === 'all')}>
              <div className="section-head">
                <h2 id="mods-sec-others-title">{othersTitle}</h2>
                <span className={`section-note${note ? ' flash' : ''}`} id="mods-sec-others-note">{othersNote}</span>
                <span className="section-count" id="mods-sec-others-count">{`${othersCount}개`}</span>
              </div>
              <div className="mod-card">
                <ul className="mod-list stagger" id="mods-others">
                  {localOnly
                    ? localList.map((m) => <LocalRow key={m.id} mod={m} selected={m.id === effectiveId} onSelect={onSelect} onApplied={applyLocal} />)
                    : others.map((name) => <OtherRow key={name} name={name} dup={dupByFile.get(name)} meta={meta[name]} onNote={showNote} />)}
                </ul>
              </div>
            </section>
            {/* 셰이더 탭: 셰이더 사용 스위치(Oculus·Embeddium 선택 모드를 함께 켬) + 셰이더팩 하나 고르기 */}
            <ShaderSection shaders={shaders} result={result} query={q} hidden={!isShader} />
            {/* 아무것도 안 보이면 안내를 띄운다. (목록을 못 받았을 때는 알약이 이유를 알려 주므로 따로 띄우지 않는다.) */}
            <p className="mods-empty" id="mods-empty" hidden={anyShown || !result || !listOk || isShader}>
              {localOnly && !query.trim() ? '설치된 모드가 없어요. 모드 폴더 열기로 모드를 넣거나, 모드팩을 설치해 보세요.' : '찾는 모드가 없어요.'}
            </p>
          </div>
        </div>
        {/* 고른 모드가 없을 때(찾는 모드가 없을 때 등) 오른쪽 칸이 통째로 사라지지 않게 빈 안내를 둔다 */}
        <aside className="mod-detail mod-detail-empty" id="mod-detail-empty" aria-hidden="true" hidden={Boolean(mod) || isShader}>
          <p className="versions">왼쪽 목록에서 모드를 고르면 여기에 자세히 나와요.</p>
        </aside>
        <aside className="mod-detail" id="mod-detail" aria-label="고른 모드 자세히" hidden={!mod || isShader}>
          <div className="mod-detail-head">
            <div id="mod-detail-icon" className={`mod-icon ${mod?.own ? 'own' : mod?.optional ? 'opt' : ''}${mod?.icon ? ' has-img' : ''}`}>
              {mod?.icon ? <img src={mod.icon} alt="" /> : <Icon glyph={mod?.own ? GLYPH.star : GLYPH.box} />}
            </div>
            <div className="mod-main">
              <div className="mod-detail-name" id="mod-detail-name">{mod?.name}</div>
              <div className="mod-desc" id="mod-detail-kind">{detailKind}</div>
            </div>
          </div>
          <p className="mod-detail-desc" id="mod-detail-desc">{mod ? mod.description || '설명이 아직 없어요.' : ''}</p>
          <p className="versions" id="mod-detail-desc-note" hidden={!mod?.descriptionFromJar}>모드 제작자가 쓴 설명이라 영어일 수 있어요.</p>
          <p className="versions" id="mod-detail-author" hidden={!detailAuthor}>{detailAuthor}</p>
          <div className="mod-detail-state" id="mod-detail-state" hidden={!showStatus && !showPending}>
            {showStatus && mod && <StatusEl mod={mod} />}
            {showPending && mod && <span className="mod-pending">{(mod.pending && MOD_PENDING[mod.pending]) || ''}</span>}
          </div>
          <dl className="mod-detail-info">
            <dt>파일</dt>
            <dd id="mod-detail-file">{mod?.fileName}</dd>
            <dt>크기</dt>
            <dd id="mod-detail-size">{mod?.size ? formatSize(mod.size) : '-'}</dd>
            <dt id="mod-detail-license-label" hidden={!mod?.license}>라이선스</dt>
            <dd id="mod-detail-license" hidden={!mod?.license}>{mod?.license || ''}</dd>
          </dl>
          <p className="versions" id="mod-detail-link-error" hidden={!linkError}>{linkError}</p>
          <div className="mod-detail-foot">
            <button className="outline-button" id="mod-detail-link" type="button" hidden={!mod?.link} title={mod?.link || ''} data-file={mod?.fileName} onClick={openLink}>
              <span className="icon" aria-hidden="true">{""}</span>
              원본 링크 열기
            </button>
          </div>
        </aside>
        {/* 셰이더 탭에서 고른 셰이더팩 자세히 */}
        <ShaderDetail shaders={shaders} hidden={!isShader} />
      </div>
    </section>
  );
}
