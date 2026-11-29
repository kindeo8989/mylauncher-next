// 빠른 찾기 (Ctrl+K, 제목 줄의 "빠른 찾기" 버튼): 인스턴스 바꾸기·화면 이동·자주 하는 일을 글자로 찾아 바로 한다.
// 위아래 화살표로 고르고 Enter, Esc로 닫는다. 목록은 열 때마다 새로 만든다 (인스턴스가 바뀌었을 수 있어서).
import { useEffect, useRef, useState } from 'react';
import type { PageName } from '../app/pages';
import { inTauri, invoke } from '../lib/tauri';
import { openFind, openInstance, openInstanceManage, openNewInstance } from '../lib/playFlow';
import type { ListResult } from '../pages/instances/types';
import { loaderLabel } from '../pages/instances/types';
import { TABS, fixedVersion } from '../pages/instances/InstanceTabs';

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
      build().then(setItems);
      setTimeout(() => input.current?.focus(), 0);
    }
    if (!open && d.open) d.close();
  }, [open]);

  // 할 수 있는 일 목록
  const build = async (): Promise<Item[]> => {
    const list: Item[] = [];
    let active = '';
    if (inTauri) {
      try {
        const r = await invoke<ListResult>('instances_list');
        if (r.ok) {
          active = r.active ?? '';
          const all = r.instances ?? [];
          const cur = all.find((i) => i.id === active);
          for (const i of [...all.filter((x) => x.managed), ...all.filter((x) => !x.managed)])
            list.push({ id: `inst:${i.id}`, group: '인스턴스로 바꾸기', label: i.name, sub: `${i.mcVersion} · ${i.loader === 'vanilla' ? '바닐라' : loaderLabel(i.loader)}${i.id === active ? ' · 지금 고른 것' : ''}`, keys: '인스턴스 바꾸기 열기', run: () => openInstance(i.id) });
          if (cur) {
            for (const t of TABS.filter((t) => t.id !== 'version' || !fixedVersion(cur)))
              list.push({ id: `tab:${t.id}`, group: `'${cur.name}'`, label: t.id === 'overview' ? '첫 화면' : t.label, keys: cur.managed && t.id === 'mods' ? '서버 모드' : '', run: () => openInstanceManage(cur.id, t.id) });
            if (!cur.managed && cur.loader !== 'vanilla') list.push({ id: 'find:mods', group: `'${cur.name}'`, label: '모드 받기', sub: '이 인스턴스에 맞는 모드', keys: '찾기 설치 다운로드', run: () => openFind({ kind: 'mods', id: cur.id }) });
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
      { id: 'new:pack', group: '새 인스턴스', label: '모드팩 마켓에서 찾기', keys: 'modrinth curseforge ftb 찾기 설치', run: () => openFind({ kind: 'modpacks' }) },
      { id: 'new:create', group: '새 인스턴스', label: '직접 만들기', sub: '버전·모드 로더 고르기', keys: '만들기 추가 forge fabric', run: () => openNewInstance('create') },
      { id: 'new:import', group: '새 인스턴스', label: '모드팩 파일 불러오기', sub: '.mrpack · .zip', keys: '불러오기 가져오기', run: () => openNewInstance('import') },
      { id: 'do:update', group: '할 일', label: '업데이트 확인', sub: '서버 모드 · 모드팩 · 런처', keys: '새 버전 확인 새로고침', run: () => document.getElementById('nav-update')?.click() },
      { id: 'do:tasks', group: '할 일', label: '받는 중인 것 보기', keys: '다운로드 진행 작업', run: () => document.querySelector<HTMLButtonElement>('.tb-tasks')?.click() },
      { id: 'page:find', group: '화면', label: '모드팩 마켓', keys: '찾기 모드팩 스토어', run: () => showPage('find') },
      { id: 'page:instances', group: '화면', label: '내 자료', sub: '계정 · 모든 인스턴스', keys: '목록 카드 계정 로그인', run: () => openNewInstance('list') },
      { id: 'page:patchnotes', group: '화면', label: '패치노트', keys: '바뀐 점 업데이트', run: () => showPage('patchnotes') },
      { id: 'page:log', group: '화면', label: '로그', keys: '오류 문제 보고', run: () => showPage('log') },
      { id: 'page:settings', group: '화면', label: '설정', keys: '메모리 java 계정 외관', run: () => showPage('settings') },
    );
    return list;
  };

  const q = query.trim().toLowerCase();
  const shown = q ? items.filter((i) => `${i.label} ${i.sub ?? ''} ${i.group} ${i.keys ?? ''}`.toLowerCase().includes(q)) : items;
  const at = Math.min(index, Math.max(shown.length - 1, 0));

  const run = async (item: Item | undefined) => {
    if (!item) return;
    const r = await item.run();
    // openInstance·openInstanceManage는 못 하면 이유(글자)를 돌려준다
    if (typeof r === 'string' && r) return setError(r);
    setOpen(false);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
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
            placeholder="인스턴스·화면·할 일 찾기"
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
              <li key={item.id} role="presentation">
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
