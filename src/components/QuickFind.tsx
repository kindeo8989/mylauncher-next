// 빠른 찾기 (Ctrl+K, 위쪽 줄의 돋보기): 인스턴스 바꾸기·화면 이동·자주 하는 일을 글자로 찾아 바로 한다.
// 위아래 화살표로 고르고 Enter, Esc로 닫는다. 목록은 열 때마다 새로 만든다 (인스턴스가 바뀌었을 수 있어서).
// 전체 검색(AG): 두 글자 이상 치면 모든 인스턴스의 모드·월드·리소스 팩·셰이더 팩(Rust game/search.rs search_index)과
// "설정에서 찾기"·"모드팩 찾기"도 보인다. 고르면 그 칸을 그 이름으로 걸러서 연다.
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import type { PageName } from '../app/pages';
import { isComposingKey, noteDialogClosed } from '../lib/escGuard';
import { inTauri, invoke } from '../lib/tauri';
import { openFind, openImportLocal, openInstance, openInstanceManage, openNewInstance } from '../lib/play/playFlow';
import { serversShown } from '../lib/play/serverStore';
import { rankByName } from '../lib/quickRank';
import { setStartFilter } from '../lib/searchJump';
import { searchSettings, showSettingsTab } from '../lib/settings/settingsStore';
import type { ListResult } from '../pages/instances/types';
import { loaderLabel } from '../pages/instances/types';
import { tabsFor } from '../pages/instances/tabs/InstanceTabs';

// 패널이 열리는 스프링 (designbookmark tokens.css의 --spring-soft 260/24를 linear()로 옮긴 곡선, 시간은 부드럽게 1.8배. motion.css의 --spring-soft-ease와 같다)
const SOFT_EASE = 'linear(0, 0.041, 0.102, 0.208, 0.296, 0.416, 0.503, 0.61, 0.682, 0.766, 0.819, 0.878, 0.914, 0.952, 0.973, 0.995, 1.006, 1.016, 1.022, 1.024, 1.024, 1.024, 1.022, 1.02, 1.017, 1.015, 1.012, 1.01, 1.007, 1.006, 1.004, 1.003, 1)';
const SOFT_MS = 471 * 1.8;
const openMotionOff = () => document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

// Rust game/search.rs search_index의 줄
type ContentKind = 'mods' | 'worlds' | 'resourcepacks' | 'shaderpacks';
interface SearchRow {
  kind: ContentKind;
  id: string; // 인스턴스 id
  inst: string; // 인스턴스 이름
  title: string; // 모드 이름(없으면 파일 이름)·월드의 게임 속 이름·팩 이름
  sub: string; // 모드: 파일 이름 · modId / 월드: 폴더 이름(다를 때만)
  key: string; // 그 칸에서 거를 글자
}
interface SearchIndex {
  ok: boolean;
  error?: string;
  rows?: SearchRow[];
  more?: boolean; // 너무 많아 뒤를 잘랐다
}
const KINDS: { kind: ContentKind; label: string }[] = [
  { kind: 'mods', label: '모드' },
  { kind: 'worlds', label: '월드' },
  { kind: 'resourcepacks', label: '리소스 팩' },
  { kind: 'shaderpacks', label: '셰이더 팩' },
];
const PER_KIND = 30; // 종류마다 이만큼만 보이고 나머지는 개수로
// 설정 화면의 묶음 (SettingsPage의 JUMP 이름)
const SETTING_SPOTS: [string, string, string][] = [
  ['account', '계정', '로그인 마이크로소프트'],
  ['memory', '메모리', '램 ram 최대 최소'],
  ['window', '게임 창', '창 크기 전체 화면 해상도'],
  ['options', '게임 옵션', '감도 fov 언어 소리'],
  ['java', 'Java', '자바 jdk jre jvm 옵션'],
  ['behave', '게임 실행', '닫기 시작 트레이 여러 개 모드 확인'],
  ['backup', '월드 백업', '세계 저장 세이브 복원'],
  ['timemachine', '되돌리기 기록', '타임머신 스냅샷'],
  ['look', '꾸미기', '화면 외관 색 밝기 테마 공유 홈 배경 배치 시간대 월페이퍼 계절 시작 화면'],
  ['storage', '저장 공간', '폴더 용량 캐시 정리 다른 런처 가져오기'],
  ['update', '업데이트', '시험판 새 버전'],
  ['network', '네트워크', '속도 프록시 받기 제한 시간'],
  ['advanced', '고급', '훅 명령 번역 deepl'],
];

interface Item {
  id: string;
  group: string;
  label: string;
  sub?: string;
  keys?: string; // 찾을 때 같이 보는 낱말 (보이지 않음)
  run: () => unknown;
}

export default function QuickFind({ showPage }: { showPage: (p: PageName) => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState(false);
  const [items, setItems] = useState<Item[]>([]);
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  const [error, setError] = useState('');
  const [rows, setRows] = useState<SearchRow[]>([]);
  const [cur, setCur] = useState<{ id: string; name: string; mods: boolean } | null>(null);

  // Ctrl+K (어느 화면에서든). 글자 칸에 쓰는 중이어도 연다.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setOpen((o) => !o);
      }
    };
    const onOpen = () => setOpen(true);
    window.addEventListener('keydown', onKey);
    window.addEventListener('mylauncher:quick-find', onOpen);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('mylauncher:quick-find', onOpen);
    };
  }, []);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) {
      d.showModal();
      setQuery('');
      setIndex(0);
      setError('');
      // 위에서 아래로 내려온다: 열자마자 아래쪽을 다 잘라 두고(보이지 않음), 목록이 오면 위쪽 가장자리에서 아래로 스프링으로 펼친다
      const hidden = 'inset(0px 0px 100% 0px)';
      const still = !openMotionOff();
      if (still) d.style.clipPath = hidden;
      build().then((list) => {
        setItems(list);
        if (!still) return;
        requestAnimationFrame(() => {
          const radius = getComputedStyle(d).borderTopLeftRadius || '12px';
          const a = d.animate(
            [
              { clipPath: hidden, transform: 'translateY(-16px)' },
              { clipPath: `inset(0px 0px 0px 0px round ${radius})`, transform: 'translateY(0)' },
            ],
            { duration: SOFT_MS, easing: SOFT_EASE },
          );
          a.onfinish = a.oncancel = () => (d.style.clipPath = '');
          d.style.clipPath = ''; // 애니메이션이 시작 모양을 잡고 있다
        });
      });
      setTimeout(() => input.current?.focus(), 0);
    }
    if (!open && d.open) {
      d.style.clipPath = '';
      d.close();
    }
  }, [open]);

  // 할 수 있는 일 목록
  const build = async (): Promise<Item[]> => {
    const list: Item[] = [];
    let active = '';
    setCur(null);
    if (inTauri) {
      invoke<SearchIndex>('search_index').then(
        (r) => setRows(r.ok ? (r.rows ?? []) : []),
        () => setRows([]),
      );
      try {
        const r = await invoke<ListResult>('instances_list');
        if (r.ok) {
          active = r.active ?? '';
          const all = r.instances ?? [];
          const cur = all.find((i) => i.id === active);
          for (const i of [...all.filter((x) => x.managed), ...all.filter((x) => !x.managed)])
            list.push({ id: `inst:${i.id}`, group: '인스턴스로 바꾸기', label: i.name, sub: `${i.mcVersion} · ${i.loader === 'vanilla' ? '바닐라' : loaderLabel(i.loader)}${i.id === active ? ' · 지금 고른 것' : ''}`, keys: '인스턴스 바꾸기 열기', run: () => openInstance(i.id) });
          if (cur) {
            setCur({ id: cur.id, name: cur.name, mods: !cur.managed && cur.loader !== 'vanilla' });
            for (const t of tabsFor(cur))
              list.push({ id: `tab:${t.id}`, group: `'${cur.name}'`, label: t.label, keys: cur.managed && t.id === 'mods' ? '서버 모드' : '', run: () => openInstanceManage(cur.id, t.id) });
            if (!cur.managed && cur.loader !== 'vanilla') list.push({ id: 'find:mods', group: `'${cur.name}'`, label: '모드 받기', sub: '이 인스턴스에 맞는 모드', keys: '찾기 설치 다운로드', run: () => openFind({ kind: 'mods', id: cur.id }) });
            else if (!cur.managed) list.push({ id: 'find:mods', group: `'${cur.name}'`, label: '모드 받기', sub: '모드 로더를 먼저 골라요', keys: '찾기 설치 다운로드', run: () => openInstanceManage(cur.id, 'mods') });
            list.push({ id: 'find:rp', group: `'${cur.name}'`, label: '리소스 팩 받기', keys: '찾기 설치 다운로드', run: () => openFind({ kind: 'resourcepacks', id: cur.id }) });
            list.push({ id: 'find:sp', group: `'${cur.name}'`, label: '셰이더 팩 받기', keys: '찾기 설치 다운로드', run: () => openFind({ kind: 'shaderpacks', id: cur.id }) });
            list.push({ id: 'folder', group: `'${cur.name}'`, label: '인스턴스 폴더 열기', keys: 'mods saves config 탐색기', run: () => invoke('instance_open_folder', { id: cur.id }) });
          }
        }
      } catch {
        // 인스턴스를 못 읽어도 화면 이동은 된다
      }
    }
    list.push(
      { id: 'new:pack', group: '새 인스턴스', label: '모드팩 찾기', keys: 'modrinth curseforge ftb 찾기 설치', run: () => openFind({ kind: 'modpacks' }) },
      { id: 'new:create', group: '새 인스턴스', label: '직접 만들기', sub: '버전·모드 로더 고르기', keys: '만들기 추가 forge fabric', run: () => openNewInstance('create') },
      { id: 'new:import', group: '새 인스턴스', label: '모드팩 파일 불러오기', sub: '.mrpack · .zip', keys: '불러오기 가져오기', run: () => openNewInstance('import') },
      { id: 'new:local', group: '새 인스턴스', label: '다른 런처에서 가져오기', sub: 'CurseForge 앱 · Modrinth 앱 · 프리즘', keys: '가져오기 복사 불러오기 curseforge modrinth prism 프리즘 옮기기', run: () => openImportLocal() },
      { id: 'do:update', group: '할 일', label: '업데이트 확인', sub: '서버 모드 · 모드팩 · 런처', keys: '새 버전 확인 새로고침', run: () => void window.dispatchEvent(new Event('mylauncher:check-update')) },
      { id: 'do:tasks', group: '할 일', label: '받기와 업데이트 보기', keys: '다운로드 진행 작업', run: () => document.querySelector<HTMLButtonElement>('.top-tasks')?.click() },
      { id: 'page:home', group: '화면', label: '홈', keys: '처음 메인 시작', run: () => showPage('home') },
      ...(serversShown() ? [{ id: 'page:servers', group: '화면', label: '서버', sub: '내 서버 · 켜기', keys: '서버 호스트 접속 친구', run: () => showPage('servers') }] : []),
      { id: 'page:find', group: '화면', label: '찾기', sub: '모드팩 · 모드 · 셰이더 팩 · 리소스 팩', keys: '마켓 모드팩 모드 셰이더 리소스 스토어', run: () => showPage('find') },
      { id: 'page:instances', group: '화면', label: '인스턴스', sub: '모든 인스턴스 · 관리', keys: '내 자료 목록 관리', run: () => showPage('instances') },
      { id: 'page:news', group: '화면', label: '소식', sub: '공지 · 패치노트', keys: '바뀐 점 업데이트 이벤트', run: () => showPage('news') },
      { id: 'page:log', group: '화면', label: '로그', keys: '오류 문제 보고', run: () => showPage('log') },
      { id: 'page:settings', group: '화면', label: '설정', keys: '메모리 java 계정 외관', run: () => showPage('settings') },
    );
    for (const [name, label, keys] of SETTING_SPOTS)
      list.push({
        id: `set:${name}`,
        group: '설정',
        label,
        keys,
        run: () => {
          showSettingsTab(name);
          showPage('settings');
        },
      });
    return list;
  };

  const q = query.trim().toLowerCase();
  const typed = query.trim();
  const found: Item[] = [];
  if (q.length >= 2) {
    // 모든 인스턴스의 모드·월드·팩 (이름·파일 이름·modId로)
    for (const { kind, label } of KINDS) {
      const hits = rows.filter((r) => r.kind === kind && `${r.title} ${r.sub}`.toLowerCase().includes(q));
      const group = hits.length > PER_KIND ? `${label} · ${hits.length}개 중 ${PER_KIND}개` : label;
      hits.slice(0, PER_KIND).forEach((r, n) =>
        found.push({
          id: `f-${kind}-${n}`,
          group,
          label: r.title,
          sub: r.sub ? `${r.inst} · ${r.sub}` : r.inst,
          run: () => {
            setStartFilter(`${r.id}:${kind}`, r.key);
            return openInstanceManage(r.id, kind);
          },
        }),
      );
    }
  }
  if (typed) {
    found.push({
      id: 'more-settings',
      group: '더 찾기',
      label: `설정에서 '${typed}' 찾기`,
      run: () => {
        searchSettings(typed);
        showPage('settings');
      },
    });
    if (cur?.mods) found.push({ id: 'more-mods', group: '더 찾기', label: `'${cur.name}'에 넣을 모드 찾기: '${typed}'`, sub: 'Modrinth · CurseForge', run: () => openFind({ kind: 'mods', id: cur.id, query: typed }) });
    found.push({ id: 'more-packs', group: '더 찾기', label: `모드팩 찾기: '${typed}'`, sub: 'Modrinth · CurseForge · FTB', run: () => openFind({ kind: 'modpacks', query: typed }) });
  }
  // 이름이 맞는 것이 먼저 ("메모리" → Enter가 숨은 낱말로 걸린 "설정"이 아니라 메모리 칸을 열게)
  const shown = q ? [...rankByName(items.filter((i) => `${i.label} ${i.sub ?? ''} ${i.group} ${i.keys ?? ''}`.toLowerCase().includes(q)), q), ...found] : items;
  const at = Math.min(index, Math.max(shown.length - 1, 0));

  const run = async (item: Item | undefined) => {
    if (!item) return;
    const r = await item.run();
    // openInstance·openInstanceManage는 못 하면 이유(글자)를 돌려준다
    if (typeof r === 'string' && r) return setError(r);
    setOpen(false);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (isComposingKey(e.nativeEvent)) return; // 한글을 조합하는 중: Esc는 조합만 취소한다
    if (e.key === 'Escape') {
      // 글이 있어도 한 번에 닫는다. 브라우저의 "글 지우기"와 화면의 "홈으로"(playFlow)까지 가지 않게 여기서 끝낸다
      e.preventDefault();
      e.stopPropagation();
      noteDialogClosed();
      setOpen(false);
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setIndex((at + 1) % Math.max(shown.length, 1));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setIndex((at - 1 + shown.length) % Math.max(shown.length, 1));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      run(shown[at]);
    }
  };

  // 고른 줄이 보이게 스크롤
  useEffect(() => {
    ref.current?.querySelector('.quick-item.active')?.scrollIntoView({ block: 'nearest' });
  }, [at, query]);

  let lastGroup = '';
  return (
    <dialog ref={ref} className="quick-dialog" aria-label="빠른 찾기" onClose={() => setOpen(false)} onClick={(e) => e.target === ref.current && setOpen(false)}>
      <div className="quick-body" onKeyDown={onKeyDown}>
        <label className="search-box quick-search">
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          <input
            ref={input}
            type="search"
            value={query}
            placeholder="인스턴스·모드·월드·설정 찾기"
            aria-label="빠른 찾기"
            aria-controls="quick-list"
            aria-activedescendant={shown[at] ? `quick-${shown[at].id}` : undefined}
            onChange={(e) => {
              setQuery(e.target.value);
              setIndex(0);
              setError('');
            }}
          />
          <kbd className="quick-kbd">Esc</kbd>
        </label>
        {error && (
          <p className="versions bad quick-error" role="alert">
            {error}
          </p>
        )}
        <ul className="quick-list" id="quick-list" role="listbox" aria-label="찾은 것">
          {shown.map((item, n) => {
            const head = item.group !== lastGroup ? item.group : '';
            lastGroup = item.group;
            return (
              <li key={item.id} role="presentation" className="quick-row" style={{ '--i': n } as CSSProperties}>
                {head && (
                  <div className="quick-group" aria-hidden="true">
                    {head}
                  </div>
                )}
                <button type="button" id={`quick-${item.id}`} role="option" aria-selected={n === at} className={`quick-item${n === at ? ' active' : ''}`} onMouseMove={() => setIndex(n)} onClick={() => run(item)}>
                  <span>{item.label}</span>
                  {item.sub && <small>{item.sub}</small>}
                </button>
              </li>
            );
          })}
          {!shown.length && <li className="versions quick-empty">찾는 것이 없어요.</li>}
        </ul>
        <p className="versions quick-foot">↑↓ 고르기 · Enter 하기 · Ctrl+K 열고 닫기</p>
      </div>
    </dialog>
  );
}
