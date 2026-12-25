// 콘텐츠 틀 하나: 모드 · 리소스 팩 · 셰이더 팩 · 월드의 설치된 목록이 모두 같은 모양을 쓴다.
//   위: 검색칸 · 보기 · 업데이트 확인 · 파일에서 추가 · 폴더 · [받기](따로 화면: ContentMarket). 아래: 폭을 다 쓰는 표(제목을 누르면 정렬). 줄을 누르면 그 아래에 자세히.
// 모든 명령은 인스턴스 id로 동작한다. RPG 서버의 모드는 ServerModsView(같은 틀 모양)가 맡는다.
import { ChangeGuard } from '../../../lib/changeGuard';
import { Fragment, useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { getMods, subscribeMods } from '../../../lib/mods/modsStore';
import { dismissContentTask, useContentTasks } from '../../../lib/instances/contentTasks';
import { ShaderTable, useShaders } from '../../mods/shaders';
import { inTauri, invoke } from '../../../lib/tauri';
import { formatSize } from '../../../lib/format';
import { ago } from '../../../lib/instances/instancesStore';
import { worldFolder, worldLabel } from '../../../lib/instances/worlds';
import { josa } from '../../../lib/josa';
import { byName } from '../../../lib/order';
import { focusLost, giveFocus, holdFocus, rowAfter } from '../../../lib/focusKeeper';
import { takeStartFilter } from '../../../lib/searchJump';
import { settleSelf } from '../../../lib/animOnce';
import { useSettled } from '../../../lib/useSettled';
import { Dropdown } from '../../../components/Dropdown';
import { G, Ico } from '../../../components/Ico';
import { EmptyState } from '../../../components/EmptyState';
import { GLYPH, Icon, RowSwitch } from '../../mods/helpers';
import { MOD_LINK_LABEL, type InstMod, type InstModsResult, type InstPack, type InstPacksResult, type InstWorld, type InstWorldsResult, type Instance, type ModLinkKind, type ModOnline, type ModUpdate, type OpenLinkResult } from '../types';
import { showToast } from '../../../lib/toast';
import { wordOf, marketOk as canMarket, modName, onlineOf, sameFile, type ContentKind } from '../content';
import type { AskUser } from './InstanceTabs';
import { ItemIcon } from '../ItemIcon';
import { useFileDrop } from '../useFileDrop';
import WorldCopyDialog from '../dialogs/WorldCopyDialog';
import ModsAddMenu from '../ModsAddMenu';
import ShaderModNote, { useShaderMod } from '../ShaderModNote';
import RestoreWorldDialog from '../../../dialogs/RestoreWorldDialog';
import { neededText, offerUndo, type DeleteInfo } from '../../../lib/instances/undoDelete';

const ROWS = 80;
const DONE_DELETE = '휴지통으로 보냈어요. 필요하면 휴지통에서 되돌릴 수 있어요.';

// 설치된 것 한 줄 (종류마다 다른 자료를 같은 모양으로 맞춘다)
type SortKey = 'name' | 'author' | 'size' | 'when';
interface Item {
  key: string; // 파일·폴더 이름 (명령에 그대로 보낸다)
  name: string;
  sub: string;
  author: string;
  version: string;
  when: number; // 마지막 플레이 (월드)
  size: number;
  icon: string | null;
  enabled: boolean | null; // 켜고 끌 수 없으면 null
  locked: string; // 지울 수 없는 이유 (서버가 받은 팩 등)
  raw: InstMod | InstPack | InstWorld;
}

function toItems(kind: ContentKind, r: { mods?: InstMod[]; packs?: InstPack[]; worlds?: InstWorld[] }): Item[] {
  if (kind === 'mods')
    return (r.mods ?? []).map((m) => ({ key: m.file, name: modName(m), sub: m.file, author: (m.authors ?? '').replace(/\s*<[^>]*@[^>]*>/g, ''), version: m.version ?? '', when: 0, size: m.size, icon: m.icon ?? null, enabled: m.enabled, locked: '', raw: m }));
  if (kind === 'worlds')
    return (r.worlds ?? []).map((w) => ({ key: w.name, name: w.title, sub: worldFolder(w), author: '', version: '', when: w.playedMs ?? 0, size: w.size, icon: w.icon, enabled: null, locked: '', raw: w }));
  return (r.packs ?? []).map((p) => ({ key: p.name, name: p.name.replace(/\.zip$/i, ''), sub: p.server ? '서버가 받은 팩' : p.folder ? '폴더' : '.zip 파일', author: '', version: '', when: 0, size: p.folder ? 0 : p.size, icon: p.icon ?? null, enabled: null, locked: p.server ? '서버가 받은 팩이라 여기서 지울 수 없어요' : '', raw: p }));
}

export default function ContentView({ inst, kind, busy, askUser, onMarket }: { inst: Instance; kind: ContentKind; busy: boolean; askUser: AskUser; onMarket: (query: string) => void }) {
  const id = inst.id;
  // 모드의 위키·이슈·소스 열기 (AC): 처음 보는 사이트면 토스트로 한 번 묻는다
  const openModLink = async (file: string, which: ModLinkKind, confirmed = false) => {
    const r = await invoke<OpenLinkResult>('open_mod_link', { id, file, kind: which, confirmed }).catch(() => null);
    if (r?.needConfirm) return showToast(`${r.host} 사이트를 브라우저로 열어요.`, false, { label: '열기', run: () => openModLink(file, which, true) });
    if (!r?.ok) showToast(r?.error ?? '열지 못했어요.', true);
  };
  const w = wordOf(inst, kind);
  const marketOk = canMarket(inst, kind);
  const [query, setQuery] = useState(() => takeStartFilter(`${inst.id}:${kind}`) ?? ''); // 빠른 찾기에서 왔으면 그 이름으로 걸러 둔다
  const [note, setNote] = useState('');
  const [working, setWorking] = useState(false);
  const [bulk, setBulk] = useState(false); // [모두 업데이트]가 도는 중 (사이사이에 버튼이 켜지지 않게)
  const locked = working || busy || bulk;
  const tasks = useContentTasks().filter((t) => t.instId === id && (t.kind === kind || (kind === 'worlds' && t.kind === 'datapacks'))); // 찾기 화면에서 시작한 받기 (받는 중인 것을 이 칸에서 보인다)

  // ---- 설치된 것 ----
  const [local, setItems] = useState<Item[] | null>(null);
  const [online, setOnline] = useState<Record<string, ModOnline>>({});
  const [viewPick, setView] = useState<'all' | 'on' | 'off' | 'upd'>('all');
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({ key: 'name', desc: false });
  const [selKey, setSelKey] = useState<string | null>(null);
  const [updates, setUpdates] = useState<Record<string, ModUpdate>>({});
  const [checking, setChecking] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(new Set()); // 여러 개 고르기 (모드)
  const [limit, setLimit] = useState(ROWS); // 아래로 내리면 이어서 그린다 (수백 줄을 한꺼번에 그리지 않게)

  const listCmd = kind === 'mods' ? 'inst_mods_list' : kind === 'worlds' ? 'inst_worlds_list' : 'inst_packs_list';
  const apply = useCallback(
    (r: InstModsResult & InstPacksResult & InstWorldsResult, okNote?: string) => {
      if (r.canceled) return false;
      if (!r.ok) {
        setNote(r.error ?? '바꾸지 못했어요.');
        return false;
      }
      setItems(toItems(kind, r));
      const parts: string[] = [];
      if (r.added?.length) parts.push(`${r.added.length}개를 넣었어요.`);
      if (r.skipped?.length) parts.push(`건너뜀: ${r.skipped.join(' / ')}`);
      setNote(parts.join(' ') || okNote || '');
      return true;
    },
    [kind],
  );
  const edits = useRef(new ChangeGuard()); // 목록을 바꾸는 일이 있었는지 (늦게 온 옛 읽기가 바꾼 결과를 덮지 못하게)
  const run = useCallback(
    async (cmd: string, args: Record<string, unknown>, okNote?: string, after?: (r: DeleteInfo & { ok: boolean }) => void) => {
      setWorking(true);
      edits.current.bump(); // 이 일이 시작되기 전에 시작한 읽기는 결과를 버린다
      try {
        const r = await invoke<InstModsResult & InstPacksResult & InstWorldsResult & DeleteInfo>(cmd, { id, kind, ...args });
        const ok = apply(r, okNote);
        after?.(r);
        return ok;
      } catch (e) {
        setNote(String(e));
        return false;
      } finally {
        edits.current.bump();
        setWorking(false);
      }
    },
    [id, kind, apply],
  );

  const [reading, setReading] = useState(false); // 모드 파일 안의 이름·그림을 읽는 중
  const [filesTick, setFilesTick] = useState(0);
  const [copyWorld, setCopyWorld] = useState<string | null>(null); // 다른 인스턴스로 복사할 월드 (AD)
  const [restoring, setRestoring] = useState(false); // 백업에서 복원 창
  useEffect(() => {
    const onFiles = (e: Event) => (e as CustomEvent<string>).detail === id && setFilesTick((n) => n + 1);
    window.addEventListener('mylauncher:inst-files', onFiles);
    return () => window.removeEventListener('mylauncher:inst-files', onFiles);
  }, [id]);
  useEffect(() => {
    if (!inTauri) return;
    let stale = false;
    const load = (quick: boolean): Promise<void> => {
      const token = edits.current.token();
      return invoke<InstModsResult & InstPacksResult & InstWorldsResult>(listCmd, { id, kind, ...(kind === 'mods' ? { quick } : {}) })
        .then((r) => {
          if (stale) return;
          if (!edits.current.fresh(token)) {
            // 읽는 동안 모드를 바꿨다: 옛 목록으로 덮지 않고, 모드는 자세한 정보를 새로 읽는다
            if (kind === 'mods') return load(false);
            return;
          }
          apply(r);
          setReading(quick && Boolean(r.pending));
          if (quick && r.pending) return load(false);
        })
        .catch((e) => {
          if (stale) return;
          setReading(false);
          setNote(String(e));
        });
    };
    load(kind === 'mods');
    return () => {
      stale = true;
    };
  }, [id, kind, listCmd, apply, filesTick]);

  // 모드 파일 안에 그림이나 이름이 없으면 인터넷에서 찾은 것으로 채운다 (목록을 먼저 보이고, 찾는 대로 바꾼다)
  // 리소스 팩·셰이더 팩도 같다 (zip 파일만. 팩 안에 pack.png가 있으면 그것을 먼저 쓴다)
  useEffect(() => setOnline({}), [id, kind]);
  const files = kind === 'mods' || kind === 'resourcepacks' || kind === 'shaderpacks' ? (local ?? []).filter((it) => kind === 'mods' || !(it.raw as InstPack).folder).map((it) => sameFile(it.key)).join('|') : '';
  useEffect(() => {
    if (!inTauri || !files) return;
    let stale = false;
    invoke<{ ok: boolean; mods?: Record<string, ModOnline> }>(kind === 'mods' ? 'inst_mods_online' : 'inst_packs_online', { id, kind })
      .then((r) => !stale && r.ok && r.mods && setOnline(r.mods))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [id, kind, files]);
  const items = useMemo(
    () =>
      kind === 'worlds'
        ? local
        : (local?.map((it) => {
            const o = onlineOf(online, it.key);
            if (!o) return it;
            // 사이트에서 받은 팩은 사이트의 제목을 크게, 파일 이름은 작게. 사이트에 없는 파일은 파일 이름 그대로
            if (kind !== 'mods') return { ...it, icon: it.icon ?? o.icon, ...(o.name ? { name: o.name, sub: it.sub === '.zip 파일' ? it.key : `${it.key} · ${it.sub}` } : {}) };
            const m = it.raw as InstMod;
            return { ...it, icon: it.icon ?? o.icon, name: m.name ? it.name : o.name || it.name, author: it.author || o.author || '' };
          }) ?? null),
    [kind, local, online],
  );

  // 파일을 넣는다. 모드는 넣기 전에 이 인스턴스와 맞는지 살펴 보고, 맞지 않을 수 있으면 "그래도 넣기"를 물어본다 (막지는 않는다).
  const addFiles = useCallback(
    async (files: string[]) => {
      if (kind === 'mods') {
        const c = await invoke<{ ok: boolean; warnings?: { name: string; reason: string }[] }>('inst_mods_check', { id, files }).catch(() => null);
        const warnings = c?.ok ? (c.warnings ?? []) : [];
        if (warnings.length) {
          const text = warnings.slice(0, 8).map((x) => `${x.name} — ${x.reason}`).join('\n') + (warnings.length > 8 ? `\n… 외 ${warnings.length - 8}개` : '');
          const ok = await askUser({ title: '이 인스턴스와 맞지 않을 수 있어요', text, okLabel: '그래도 넣기' });
          if (ok === null) return;
        }
      }
      await run(kind === 'mods' ? 'inst_mods_add_paths' : 'inst_packs_add_paths', { files });
    },
    [kind, id, run, askUser],
  );
  // "파일에서 추가" 버튼: 모드는 고르기 → 살펴 보기 → 넣기 두 단계로
  const pickAndAdd = async () => {
    if (kind !== 'mods') return void run('inst_packs_add', {});
    const r = await invoke<{ ok: boolean; canceled?: boolean; error?: string; files?: string[] }>('inst_mods_pick', { id }).catch((e) => ({ ok: false, error: String(e) }) as { ok: boolean; error?: string; files?: string[] });
    if (!r.ok) return void (r.error && setNote(r.error));
    await addFiles(r.files ?? []);
  };

  // 파일을 창에 끌어다 놓으면 넣는다 (월드 말고)
  // 다른 화면으로 가도 이 칸은 남아 있으므로, 안 보일 때 놓은 파일(설정의 홈 배경 등)은 받지 않는다
  const box = useRef<HTMLDivElement>(null);
  const onDrop = useCallback((files: string[]) => void (box.current?.offsetParent && addFiles(files)), [addFiles]);
  const dragging = useFileDrop(kind !== 'worlds' && !(kind === 'mods' && !marketOk), onDrop);

  const checkUpdates = async () => {
    setChecking(true);
    setNote('업데이트를 확인하는 중…');
    try {
      const r = await invoke<{ ok: boolean; error?: string; updates?: ModUpdate[] }>('inst_mods_check_updates', { id });
      if (!r.ok) return setNote(r.error ?? '확인하지 못했어요.');
      const list = r.updates ?? [];
      setUpdates(Object.fromEntries(list.map((u) => [u.file, u])));
      const free = list.filter((u) => !u.pinned).length;
      const pinNote = list.length > free ? ` (버전을 고정한 ${list.length - free}개는 빼고)` : '';
      setNote(free ? `${free}개 모드에 새 버전이 있어요.${pinNote}` : list.length ? '버전을 고정한 모드에만 새 버전이 있어요.' : '모두 최신이에요. (Modrinth에 없는 모드는 확인하지 못해요)');
      if (free) setView('upd');
    } catch (e) {
      setNote(String(e));
    } finally {
      setChecking(false);
    }
  };
  const updateOne = async (file: string) => {
    const u = updates[file];
    if (!u) return;
    if (await run('inst_mod_update', { fileName: file, versionId: u.versionId }, '새 버전으로 바꿨어요. 옛 파일은 휴지통에 있어요.'))
      setUpdates((cur) => {
        const { [file]: _gone, ...rest } = cur;
        return rest;
      });
  };
  // 하나가 실패해도 나머지를 계속하고, 끝에 실패한 이름을 알려 준다
  const updateAll = async () => {
    const todo = Object.values(updates).filter((x) => !x.pinned);
    let done = 0;
    const bad: string[] = [];
    setBulk(true);
    try {
      for (const [n, u] of todo.entries()) {
        setNote(`업데이트하는 중… ${n}/${todo.length} 완료${bad.length ? `, 실패 ${bad.length}` : ''}`);
        if (await run('inst_mod_update', { fileName: u.file, versionId: u.versionId })) {
          setUpdates((cur) => {
            const { [u.file]: _gone, ...rest } = cur;
            return rest;
          });
          done++;
        } else bad.push(u.file);
      }
    } finally {
      setBulk(false);
    }
    setNote(`${done}개를 새 버전으로 바꿨어요.${bad.length ? ` 바꾸지 못한 ${bad.length}개: ${bad.join(', ')}` : ' 옛 파일은 휴지통에 있어요.'}`);
  };
  const toggle = (it: Item, on: boolean) => run('inst_mod_set_enabled', { fileName: it.key, enabled: on });
  // 줄을 지우면 초점이 사라진다: 다음 줄(없으면 앞줄, 다 없으면 찾기 칸)로 옮긴다
  const focusRow = (key: string | null, release: () => void, tries = 30) =>
    window.setTimeout(() => {
      // 묻는 창이 닫히는 움직임(0.7초)이 끝날 때까지 기다린다. 그 전에는 초점이 아직 창 안에 있다
      if (tries > 0 && document.querySelector('dialog[open]')) return void focusRow(key, release, tries - 1);
      release();
      if (!box.current?.offsetParent || !focusLost()) return;
      const next = key !== null && [...box.current.querySelectorAll<HTMLElement>('[data-row]')].find((el) => el.dataset.row === key);
      giveFocus(next || box.current.querySelector<HTMLElement>('.cv-tool input[type="search"]'));
    }, 50); // 목록이 새로 그려지고 닫힌 창이 초점을 돌려준 뒤
  const nextRow = (removed: string[]) => rowAfter(shown.map((x) => x.key), removed);
  const remove = async (it: Item) => {
    const next = nextRow([it.key]);
    const release = holdFocus();
    const ok = await removeItem(it).catch(() => false);
    focusRow(ok ? next : it.key, release);
  };
  const removeItem = async (it: Item): Promise<boolean> => {
    const done = `${josa(`'${it.name}'`, '을/를')} 휴지통으로 보냈어요.`;
    if (kind === 'worlds') {
      const ok = await askUser({ title: `'${it.name}' 월드를 지울까요?`, text: (it.sub && `${it.sub}\n`) + '휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요. 지우기 전에 백업해 두면 더 안전해요.', okLabel: '휴지통으로 보내기', danger: true });
      if (ok === null || !(await run('inst_world_delete', { name: it.key }, `'${worldLabel(it.name, it.key)}' 월드를 휴지통으로 보냈어요.`))) return false;
      setSelKey(null);
      return true;
    }
    if (kind !== 'mods') {
      // 폴더로 된 팩 등 되돌릴 수 없으면 휴지통에 있다고 알린다
      const ok = await run('inst_pack_delete', { name: it.key }, undefined, (r) => void (r.ok && !offerUndo(id, r, done) && setNote(done + ' 필요하면 휴지통에서 되돌릴 수 있어요.')));
      if (ok) setSelKey(null);
      return ok;
    }
    const ok = await run('inst_mod_delete', { fileName: it.key }, undefined, (r) => {
      // 되돌릴 수 없으면 휴지통에 있다고 알린다
      if (r.ok && !offerUndo(id, r, done)) setNote(DONE_DELETE + neededText(r.neededBy));
    });
    if (ok) setSelKey(null);
    return ok;
  };
  const backup = (it: Item) => {
    setNote('백업하는 중… 큰 월드는 시간이 걸려요.');
    run('inst_world_backup', { name: it.key }, `'${worldLabel(it.name, it.key)}' 월드를 백업했어요. 백업 폴더에 있어요.`);
  };
  const openFolder = () =>
    invoke(kind === 'mods' ? 'inst_mods_open_folder' : kind === 'worlds' ? 'inst_worlds_open_folder' : 'inst_packs_open_folder', { id, kind });

  const q = query.trim().toLowerCase();
  const updCount = Object.values(updates).filter((u) => !u.pinned).length;
  const view = viewPick === 'upd' && !updCount ? 'all' : viewPick; // 다 업데이트했으면 빈 목록 대신 모두 보인다
  const shown = useMemo(() => {
    const list = (items ?? []).filter((it) => !q || it.name.toLowerCase().includes(q) || it.key.toLowerCase().includes(q) || it.author.toLowerCase().includes(q));
    const viewed = list.filter((it) => view === 'all' || (view === 'on' ? it.enabled !== false : view === 'off' ? it.enabled === false : Boolean(updates[it.key])));
    const by = (a: Item, b: Item) => (sort.key === 'size' ? a.size - b.size : sort.key === 'when' ? a.when - b.when : byName(a[sort.key], b[sort.key])) || byName(a.name, b.name);
    return [...viewed].sort((a, b) => (sort.desc ? by(b, a) : by(a, b)));
  }, [items, q, view, sort, updates]);

  useEffect(() => setLimit(ROWS), [q, view, sort]);
  const tail = useRef<HTMLTableRowElement>(null);
  const more = shown.length > limit;
  useEffect(() => {
    if (!more || !tail.current) return;
    const io = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && setLimit((n) => n + ROWS), { root: tail.current.closest('.ct-scroll'), rootMargin: '800px' });
    io.observe(tail.current);
    return () => io.disconnect();
  }, [more, limit]);

  // 여러 개 고르기: 목록에서 사라진 것은 고른 것에서도 뺀다
  const chosen = useMemo(() => (items ?? []).filter((it) => picked.has(it.key)), [items, picked]);
  const pickOne = (key: string) =>
    setPicked((s) => {
      const next = new Set(s);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  const manyEnabled = async (on: boolean) => {
    const files = chosen.filter((it) => it.enabled !== on).map((it) => it.key);
    if (files.length) await run('inst_mods_set_enabled_many', { files, enabled: on });
    setPicked(new Set());
  };
  const manyDelete = async () => {
    const files = chosen.map((it) => it.key);
    const which = chosen.slice(0, 3).map((it) => `'${it.name}'`).join(', ') + (chosen.length > 3 ? ` 외 ${chosen.length - 3}개` : ''); // 잘못 고른 것이 없는지 보이게
    const release = holdFocus();
    const ok = await askUser({ title: `모드 ${files.length}개를 지울까요?`, text: `${which} · 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.`, okLabel: '휴지통으로 보내기', danger: true });
    if (ok === null) return void focusRow(files[0], release);
    const next = nextRow(files);
    await run('inst_mods_delete_many', { files }, undefined, (r) => {
      if (!r.ok) return void offerUndo(id, r, '일부만 휴지통으로 보냈어요.'); // 되돌릴 것이 없으면 아무 일도 안 한다
      const done = `${files.length}개를 휴지통으로 보냈어요.`;
      if (!offerUndo(id, r, done)) setNote(done + ' 필요하면 휴지통에서 되돌릴 수 있어요.' + neededText(r.neededBy));
    });
    setPicked(new Set());
    setSelKey(null);
    focusRow(next, release);
  };

  // RPG 서버의 셰이더 팩(설치됨): 셰이더 사용 스위치 + 셰이더팩 하나 고르기 (옛 서버 모드 화면의 셰이더 칸)
  const serverShaders = Boolean(inst.managed) && kind === 'shaderpacks';
  const modsResult = useSyncExternalStore(subscribeMods, getMods).result;
  const shaders = useShaders(serverShaders ? modsResult : null);
  const loadShaders = shaders.load;
  useEffect(() => {
    if (serverShaders && inTauri) loadShaders();
  }, [serverShaders, loadShaders, filesTick]);

  // 셰이더를 켜 줄 모드(Iris·Oculus 등)가 있는지. 알게 된 뒤에 목록을 그린다 (안내가 늦게 끼어들어 줄이 밀리지 않게)
  const needShader = kind === 'shaderpacks' && !inst.managed;
  const shader = useShaderMod(inst, needShader, filesTick);
  const enableShader = async (file: string) => {
    const r = await invoke<InstModsResult>('inst_mod_set_enabled', { id, fileName: file, enabled: true }).catch((e): InstModsResult => ({ ok: false, error: String(e) }));
    if (r.ok) setFilesTick((n) => n + 1);
    return r.ok ? '' : (r.error ?? '켜지 못했어요.');
  };

  // ---- 그리기 ----
  useSettled(box, Boolean(items?.length) && !(needShader && shader.found === undefined)); // 처음 차례 나타남이 끝나면 다시 돌지 않게
  const isMods = kind === 'mods';
  const isWorlds = kind === 'worlds';
  const hasAuthor = isMods && (items ?? []).some((it) => it.author);
  const head = (id: SortKey, label: string, className?: string) => (
    <th className={className} aria-sort={sort.key === id ? (sort.desc ? 'descending' : 'ascending') : undefined}>
      <button
        type="button"
        onClick={() => {
          box.current?.setAttribute('data-settled', ''); // 나타나는 중에 정렬해도 표가 비지 않게
          setSort((s) => (s.key === id ? { key: id, desc: !s.desc } : { key: id, desc: id === 'size' || id === 'when' }));
        }}
      >
        {label}
        <Ico g={sort.key !== id ? '' : sort.desc ? G.chevDown : G.chevUp} />
      </button>
    </th>
  );
  // 켜고 끄면 파일 이름 끝(.disabled)만 바뀐다. 같은 줄로 보아야 스위치의 움직임과 초점이 이어진다 (둘 다 있으면 따로)
  const names = new Set((items ?? []).map((it) => it.key));
  const rowKey = (it: Item) => (names.has(sameFile(it.key)) ? it.key : sameFile(it.key));
  const row = (it: Item, n: number) => {
    // 월드는 펼쳐도 "파일 = 월드 이름" 한 줄뿐이라 펼치지 않는다
    const open = !isWorlds && selKey === it.key;
    const o = onlineOf(online, it.key);
    const text = isMods ? (it.raw as InstMod).description || o?.text : '';
    return (
      <Fragment key={rowKey(it)}>
        <tr className={`${open || picked.has(it.key) ? 'sel' : ''}${it.enabled === false ? ' off' : ''}${n < 8 ? ' m-stagger' : ''}${isWorlds ? ' ct-static' : ''}`} style={n < 8 ? ({ '--i': n } as CSSProperties) : undefined} onClick={isWorlds ? undefined : () => setSelKey(open ? null : it.key)}>
          {isMods && (
            <td className="ct-pick" onClick={(e) => e.stopPropagation()}>
              <label>
                <input type="checkbox" checked={picked.has(it.key)} aria-label={`${it.name} 고르기`} onChange={() => pickOne(it.key)} />
              </label>
            </td>
          )}
          <td className="ct-name">
            <div>
              <ItemIcon icon={it.icon} glyph={isWorlds ? G.world : undefined} />
              <button type="button" className="cv-text" data-row={it.key} aria-expanded={open} title={it.name === it.key ? it.key : `${it.name}\n${it.key}`}>
                <strong>{it.name}</strong>
                <span>{isMods ? it.key : it.sub}</span>
              </button>
              {isMods && (it.raw as InstMod).pinned && (
                <span className="icon cv-pin" title="버전을 고정한 모드예요. 업데이트하지 않아요." aria-label="버전 고정">
                  {''}
                </span>
              )}
              {updates[it.key]?.pinned && (
                <span className="ichip cv-upd" aria-disabled="true" title="버전을 고정해서 업데이트하지 않아요. 펼친 줄에서 고정을 풀 수 있어요.">
                  새 버전 {updates[it.key].number} · 고정됨
                </span>
              )}
              {updates[it.key] && !updates[it.key].pinned && (
                <button
                  type="button"
                  className="ichip cv-upd"
                  disabled={locked}
                  title="새 버전으로 바꿔요. 옛 파일은 휴지통으로 가요."
                  onClick={(e) => {
                    e.stopPropagation();
                    updateOne(it.key);
                  }}
                >
                  새 버전 {updates[it.key].number}
                </button>
              )}
            </div>
          </td>
          {hasAuthor && (
            <td className="ct-author" title={it.author}>
              {it.author}
            </td>
          )}
          {isMods && (
            <td className="ct-ver" title={it.version}>
              {it.version}
            </td>
          )}
          {isWorlds && <td className="ct-when">{it.when ? ago(it.when) : '기록 없음'}</td>}
          <td className="ct-size">{it.size > 0 ? formatSize(it.size) : ''}</td>
          <td className="ct-acts" onClick={(e) => e.stopPropagation()}>
            <div>
              {it.enabled !== null && <RowSwitch checked={it.enabled} label={`${it.name} 켜기`} disabled={locked} onChange={(on) => toggle(it, on)} />}
              {isWorlds && (
                <button type="button" className="fm-sq" title="다른 인스턴스로 복사" aria-label={`${worldLabel(it.name, it.key)} 다른 인스턴스로 복사`} disabled={locked} onClick={() => setCopyWorld(it.key)}>
                  <Ico g={'\uE8C8'} />
                </button>
              )}
              {isWorlds && (
                <button type="button" className="outline-button" title="이 월드를 복사해 백업해 둬요" aria-label={`${worldLabel(it.name, it.key)} 백업`} disabled={locked} onClick={() => backup(it)}>
                  백업
                </button>
              )}
              <button type="button" className="fm-sq ct-del" title={it.locked || '휴지통으로 보내기'} aria-label={`${isWorlds ? worldLabel(it.name, it.key) : it.name} 지우기`} disabled={locked || Boolean(it.locked)} onClick={() => remove(it)}>
                <Icon glyph={GLYPH.trash} />
              </button>
            </div>
          </td>
        </tr>
        {open && (
          <tr className="ct-more">
            <td colSpan={9}>
              <div onAnimationEnd={settleSelf}>
                {text && <p className="cv-desc">{text}</p>}
                <dl className="cv-info">
                  <dt>파일</dt>
                  <dd>{it.key}</dd>
                  {it.enabled !== null && (
                    <>
                      <dt>상태</dt>
                      <dd>{it.enabled ? '켜짐' : '꺼짐 (다음 게임에서 안 써요)'}</dd>
                    </>
                  )}
                </dl>
                {it.locked && <p className="versions">{it.locked}</p>}
                {isMods && (
                  <div className="cv-links">
                    <button
                      type="button"
                      className="outline-button"
                      disabled={working}
                      title="고정하면 모드 업데이트·모드팩 업데이트가 이 모드를 바꾸지 않아요. 끄기·지우기는 그대로 돼요."
                      onClick={() => run('inst_mod_pin', { fileName: it.key, pinned: !(it.raw as InstMod).pinned }, (it.raw as InstMod).pinned ? '버전 고정을 풀었어요.' : '버전을 고정했어요. 업데이트할 때 이 모드는 그대로 둬요.')}
                    >
                      {(it.raw as InstMod).pinned ? '버전 고정 풀기' : '버전 고정'}
                    </button>
                  </div>
                )}
                {isMods && (o?.url || o?.links) && (
                  <div className="cv-links">
                    {o?.url && (
                      <button type="button" className="outline-button" onClick={() => invoke('packs_open_link', { url: o.url })}>
                        모드 페이지 열기
                      </button>
                    )}
                    {(Object.keys(MOD_LINK_LABEL) as ModLinkKind[])
                      .filter((k) => o?.links?.[k])
                      .map((k) => (
                        <button key={k} type="button" className="outline-button" title={o?.links?.[k]} onClick={() => openModLink(it.key, k)}>
                          {MOD_LINK_LABEL[k]}
                        </button>
                      ))}
                  </div>
                )}
              </div>
            </td>
          </tr>
        )}
      </Fragment>
    );
  };

  let list: React.ReactNode;
  if (items === null || (needShader && shader.found === undefined)) list = <p className="versions cv-pad">목록을 읽는 중…</p>;
  else if (!items.length)
    list = (
      <EmptyState icon={isWorlds ? '\uE909' : '\uE7B8'} title={w.empty}>
        {marketOk ? (
          <>
            <p className="versions">받기에서 찾아 받거나, 파일을 이 창으로 끌어다 놓으세요.</p>
            <button type="button" className="outline-button" onClick={() => onMarket(query.trim())}>
              {w.noun} 받으러 가기
            </button>
          </>
        ) : isWorlds ? (
          <p className="versions">이 인스턴스로 게임을 켜서 월드를 만들면 여기에 나와요.</p>
        ) : isMods && inst.loader === 'vanilla' ? (
          <p className="versions">바닐라에는 모드를 넣을 수 없어요. 버전에서 Forge·Fabric 같은 모드 로더를 고르면 돼요.</p>
        ) : null}
      </EmptyState>
    );
  else if (!shown.length)
    list = (
      <EmptyState>
        <p className="versions">맞는 것이 없어요.</p>
        {q && marketOk && (
          <button type="button" className="outline-button" onClick={() => onMarket(query.trim())}>
            받기에서 '{query.trim()}' 찾기
          </button>
        )}
      </EmptyState>
    );
  else
    list = (
      <table className="ct-table">
        <thead>
          <tr>
            {isMods && (
              <th className="ct-pick">
                <label>
                  <input
                    type="checkbox"
                    aria-label="보이는 모드 모두 고르기"
                    checked={shown.length > 0 && shown.every((it) => picked.has(it.key))}
                    ref={(el) => {
                      if (el) el.indeterminate = shown.some((it) => picked.has(it.key)) && !shown.every((it) => picked.has(it.key));
                    }}
                    onChange={(e) => setPicked(e.target.checked ? new Set(shown.map((it) => it.key)) : new Set())}
                  />
                </label>
              </th>
            )}
            {head('name', `이름 (${shown.length}${shown.length < items.length ? ` / ${items.length}` : ''})`)}
            {hasAuthor && head('author', '만든 사람')}
            {isMods && <th className="ct-ver">버전</th>}
            {isWorlds && head('when', '마지막 플레이')}
            {head('size', '크기', 'ct-size')}
            <th aria-label="할 일"></th>
          </tr>
        </thead>
        <tbody>
          {shown.slice(0, limit).map((it, n) => row(it, n))}
          {more && (
            <tr ref={tail} className="ct-tail" aria-hidden="true">
              <td colSpan={9}></td>
            </tr>
          )}
        </tbody>
      </table>
    );

  return (
    <div ref={box} className={`cv${dragging ? ' dragging' : ''}`}>
      <div className="cv-tool">
        <label className="search-box">
          <span className="icon" aria-hidden="true">
            {'\uE721'}
          </span>
          <input type="search" value={query} placeholder="이름으로 찾기" aria-label={`${w.noun} 이름으로 찾기`} onChange={(e) => setQuery(e.target.value)} />
        </label>
        {isMods && (
          <>
            <span id="cv-view" className="sr-only">
              보기
            </span>
            <Dropdown
              value={view}
              onChange={(v) => setView(v as typeof view)}
              labelledBy="cv-view"
              options={[
                { value: 'all', label: '모두' },
                { value: 'on', label: '켜진 것' },
                { value: 'off', label: '꺼진 것' },
                ...(updCount ? [{ value: 'upd', label: `업데이트 ${updCount}` }] : []),
              ]}
            />
          </>
        )}
        {isMods &&
          marketOk &&
          (updCount ? (
            <button type="button" className="outline-button cv-folder" disabled={locked} onClick={updateAll}>
              모두 업데이트 ({updCount})
            </button>
          ) : (
            <button type="button" className="outline-button cv-folder" title="Modrinth에 있는 모드만 확인할 수 있어요" disabled={locked || checking || !items?.length} onClick={checkUpdates}>
              {checking ? '확인하는 중…' : '업데이트 확인'}
            </button>
          ))}
        {serverShaders && (
          <button type="button" className="fm-sq" title="셰이더 팩 추가 (zip)" aria-label="셰이더 팩 추가" disabled={shaders.state.busy || Boolean(shaders.state.data?.running)} onClick={shaders.add}>
            <Ico g={G.plus} />
          </button>
        )}
        {isMods && marketOk && !inst.managed && <ModsAddMenu inst={inst} locked={locked} askUser={askUser} onFile={pickAndAdd} />}
        {!isWorlds && !serverShaders && !isMods && (
          <button type="button" className="fm-sq" title={`파일에서 추가 (이 창으로 끌어다 놓아도 돼요. 같은 이름은 덮어쓰지 않아요)`} aria-label="파일에서 추가" disabled={locked} onClick={pickAndAdd}>
            <Ico g={G.plus} />
          </button>
        )}
        {isWorlds && (
          <button type="button" className="outline-button cv-folder" disabled={locked} onClick={() => setRestoring(true)}>
            백업에서 복원
          </button>
        )}
        {isWorlds && (
          <button type="button" className="fm-sq" title="백업 폴더 열기" aria-label="백업 폴더 열기" onClick={() => invoke('inst_backups_open_folder', { id })}>
            <Ico g={'\uE7B8'} />
          </button>
        )}
        <button type="button" className="fm-sq" title="폴더 열기" aria-label="폴더 열기" onClick={openFolder}>
          <Ico g={G.folder} />
        </button>
        {marketOk && (
          <button type="button" className="outline-button cv-folder" onClick={() => onMarket('')}>
            <Ico g={G.down} />
            {w.noun} 받기
          </button>
        )}
      </div>
      {tasks.length > 0 && (
        <ul className="ct-tasks" aria-label="받는 중">
          {tasks.map((t) => (
            <li key={t.key} className={`ct-task ${t.state}`} role="status">
              <ItemIcon icon={t.icon} />
              <span className="ct-task-text">
                <strong title={t.title}>{t.title}</strong>
                <small>
                  {t.state === 'running' && '받는 중…'}
                  {t.world && t.state !== 'failed' && ` · 월드 '${t.world}'에 넣어요`}
                  {t.state === 'waiting' && '기다리는 중'}
                  {t.state === 'done' && '넣었어요'}
                  {t.state === 'failed' && (t.error ?? '받지 못했어요.')}
                </small>
              </span>
              {t.state === 'running' && <span className="ct-bar" aria-hidden="true" />}
              {t.state === 'done' && <Ico g={G.check} />}
              {t.state === 'failed' && (
                <>
                  {t.openUrl && (
                    <button type="button" className="link-button" onClick={() => invoke('packs_open_link', { url: t.openUrl })}>
                      CurseForge 페이지 열기
                    </button>
                  )}
                  <button type="button" className="link-button" onClick={() => dismissContentTask(t.key)}>
                    닫기
                  </button>
                </>
              )}
            </li>
          ))}
        </ul>
      )}
      {needShader && shader.found !== undefined && !shader.failed && <ShaderModNote inst={inst} found={shader.found} locked={locked} onEnable={enableShader} />}
      {serverShaders ? (
        <ShaderTable shaders={shaders} result={modsResult} query={query} />
      ) : (
        <div className="ct-scroll">{list}</div>
      )}
      {/* 고른 것 줄과 안내는 목록 아래에: 위에 끼우면 누르려던 줄이 밀려나 다른 것을 누르게 된다 */}
      {chosen.length > 0 && (
        <div className="ct-bulk m-rise" role="group" aria-label="고른 모드">
          <strong>{chosen.length}개 고름</strong>
          <button type="button" className="outline-button" disabled={locked} onClick={() => manyEnabled(true)}>
            켜기
          </button>
          <button type="button" className="outline-button" disabled={locked} onClick={() => manyEnabled(false)}>
            끄기
          </button>
          <button type="button" className="outline-button" disabled={locked} onClick={manyDelete}>
            휴지통으로 보내기
          </button>
          <button type="button" className="link-button" onClick={() => setPicked(new Set())}>
            고르기 풀기
          </button>
        </div>
      )}
      {(note || reading) && (
        <p className="versions cv-note cv-foot" role="status">
          {note || '처음 여는 모드들의 이름과 그림을 읽고 있어요…'}
        </p>
      )}
      {isWorlds && <WorldCopyDialog inst={inst} world={copyWorld} title={items?.find((it) => it.key === copyWorld)?.name ?? copyWorld ?? ''} onClose={() => setCopyWorld(null)} />}
      {isWorlds && (
        <RestoreWorldDialog
          instId={id}
          open={restoring}
          onClose={() => setRestoring(false)}
          onRestored={(message) => void run('inst_worlds_list', {}, message)} // 목록을 새로 읽고 안내를 남긴다
        />
      )}
    </div>
  );
}
