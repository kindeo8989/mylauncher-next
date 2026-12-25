// 전체 설정: 왼쪽 목차(+찾기) + 오른쪽에 고른 묶음 한 쪽(11묶음, 찾는 중에는 맞는 줄을 한 장에). 계획 docs/settings-layout-plan.md.
// 값은 lib/settings/settingsStore.ts에 모이고, 묶음마다 pages/settings/*Section.tsx가 그린다. 바꾸면 바로 저장하고 아래 안내에 [되돌리기]가 붙는다.
// 다른 화면이 showSettingsTab('account' …)을 부르면 그 묶음으로 내려간다 (JUMP).
import { Fragment, useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import { reducedMotion as reduced } from '../lib/spring';
import { useApp } from '../app/AppContext';
import { SmallFace } from '../components/AccountCard';
import SkinPanel from '../components/SkinPanel';
import BackButton from '../components/BackButton';
import { MAX_ACCOUNTS, doLogin, getAccount, requestLogout, subscribeAccount, switchAccount, updateSkin } from '../lib/accountStore';
import { openInstanceManage } from '../lib/play/playFlow';
import { drawSkin } from '../lib/skin';
import { getSettings, getSettingsData, loadSettingsData, subscribeSettings } from '../lib/settings/settingsStore';
import { inTauri, invoke } from '../lib/tauri';
import AdvSection from './settings/AdvSection';
import BackupSection from './settings/BackupSection';
import GameSection from './settings/GameSection';
import { BehaveSection, DecorSection, NetSection, UpdateSection } from './settings/LauncherSections';
import StorageSection, { useLibraryInfo } from './settings/StorageSection';
import { runtimeText } from './settings/VersionInstallCard';
import { I, Row, ScopeTag, Sec, setOpenInstSettings, type ActiveInst } from './settings/sheet';

setOpenInstSettings((id, tab) => openInstanceManage(id, tab));

// 목차: 큰 묶음과 그 안의 작은 항목(sub, of = 속한 묶음). 작은 항목은 지금 보고 있는 묶음 것만 펼쳐진다
const TOC: { id: string; label: string; icon?: string; group?: string; sub?: boolean; of?: string }[] = [
  { id: 's-account', label: '계정', icon: '' },
  { id: 's-game', label: '게임 기본값', icon: '', group: '게임' },
  { id: 'g-mem', label: '메모리', sub: true, of: 's-game' },
  { id: 'g-win', label: '게임 창', sub: true, of: 's-game' },
  { id: 'g-opt', label: '게임 옵션', sub: true, of: 's-game' },
  { id: 'g-java', label: 'Java', sub: true, of: 's-game' },
  { id: 's-behave', label: '게임 실행', icon: '' },
  { id: 's-backup', label: '백업·되돌리기', icon: '' },
  { id: 'g-backup', label: '월드 백업', sub: true, of: 's-backup' },
  { id: 'b-tm', label: '되돌리기', sub: true, of: 's-backup' },
  { id: 's-look', label: '꾸미기', icon: '', group: '런처' },
  { id: 'g-look', label: '색·모양', sub: true, of: 's-look' },
  { id: 'g-share', label: '테마 공유', sub: true, of: 's-look' },
  { id: 'g-bg', label: '홈 배경', sub: true, of: 's-look' },
  { id: 'g-layout', label: '홈 배치', sub: true, of: 's-look' },
  { id: 'g-season', label: '계절 효과', sub: true, of: 's-look' },
  { id: 'g-launch', label: '시작 화면', sub: true, of: 's-look' },
  { id: 's-storage', label: '저장 공간', icon: '' },
  { id: 's-update', label: '업데이트', icon: '' },
  { id: 's-net', label: '네트워크', icon: '' },
  { id: 's-adv', label: '고급', icon: '', group: '그 밖' },
  // 정보(s-info)는 목록에 넣지 않고 목차 맨 아래 작은 버전 줄로 연다 (디스코드처럼)
];

// showSettingsTab(이름) → 내려갈 곳. 예전 탭 이름도 받는다
const JUMP: Record<string, string> = {
  account: 's-account',
  game: 's-game',
  memory: 'g-mem',
  window: 'g-win',
  options: 'g-opt',
  java: 'g-java',
  run: 's-behave',
  behave: 's-behave',
  backup: 'g-backup',
  timemachine: 'b-tm',
  look: 's-look',
  home: 's-look',
  folders: 's-storage',
  storage: 's-storage',
  update: 's-update',
  network: 's-net',
  advanced: 's-adv',
  info: 's-info',
};


// ---- 찾기: 화면 글자를 보고 거른다 (data-off로 숨김, data-why로 "별칭으로 찾음", data-last로 마지막 줄 선 없애기) ----
const lc = (s: string | null | undefined) => (s ?? '').toLowerCase();
const txt = (el: Element | null) => el?.textContent ?? '';
const isFold = (u: Element) => u.classList.contains('sp-fold');
const titleOf = (u: Element) =>
  lc(isFold(u) ? txt(u.querySelector(':scope > summary .sp-ft')) : u.classList.contains('sp-facts') ? txt(u) : [txt(u.querySelector(':scope > .sp-t > b, :scope > .sp-line > .sp-t > b')), ...[...u.querySelectorAll(':scope .sp-seg button')].map(txt)].join(' '));
const descOf = (u: Element) => lc(isFold(u) ? txt(u.querySelector(':scope > summary > .sp-m')) : [...u.querySelectorAll(':scope > .sp-t > .sp-m, :scope > .sp-line > .sp-t > .sp-m')].map(txt).join(' '));
const keysOf = (u: Element | null) => lc(u?.getAttribute('data-k')).split(' ').filter(Boolean);
type HL = { highlights?: { set(k: string, v: unknown): void; delete(k: string): boolean } };
type HighlightCtor = new (...r: Range[]) => unknown;

function clearSearch(sheet: HTMLElement) {
  sheet.querySelectorAll('[data-off]').forEach((e) => e.removeAttribute('data-off'));
  sheet.querySelectorAll('[data-why]').forEach((e) => e.removeAttribute('data-why'));
  sheet.querySelectorAll('[data-last]').forEach((e) => e.removeAttribute('data-last'));
  (CSS as unknown as HL).highlights?.delete('settings-find');
}

// 찾아서 거른다. 하나라도 남으면 true
function runSearch(sheet: HTMLElement, raw: string) {
  clearSearch(sheet);
  const folds = [...sheet.querySelectorAll<HTMLDetailsElement>('.sp-fold')];
  folds.forEach((d) => (d.open = false));
  const s = lc(raw.trim());
  if (!s) return true;
  const off = (e: Element) => e.setAttribute('data-off', '');
  const rows = [...sheet.querySelectorAll('.sp-row, .sp-facts')].filter((u) => !(u as HTMLElement).hidden);
  const strong = (u: Element) => titleOf(u).includes(s) || keysOf(u).includes(s) || keysOf(u.closest('.sp-fold')).includes(s);
  const loose = (u: Element) => strong(u) || descOf(u).includes(s);
  const test = [...rows, ...folds].some(strong) ? strong : loose;
  for (const d of folds) {
    const inner = [...d.querySelectorAll('.sp-row')];
    const whole = test(d);
    const hit = inner.filter(test);
    if (whole || hit.length) {
      d.open = true;
      if (!whole) inner.filter((r) => !hit.includes(r)).forEach(off);
    } else off(d);
  }
  for (const u of rows) if (!u.closest('.sp-fold') && !test(u)) off(u);
  sheet.querySelectorAll('.sp-card').forEach((c) => {
    if (![...c.children].some((x) => !x.hasAttribute('data-off') && !(x as HTMLElement).hidden && !x.classList.contains('sp-warn'))) off(c);
  });
  sheet.querySelectorAll('.sp-sec h3').forEach((h) => h.nextElementSibling?.hasAttribute('data-off') && off(h));
  sheet.querySelectorAll('.sp-note, .sp-confirm, .sp-related').forEach(off);
  // 별칭으로만 찾은 줄에는 왜 나왔는지 한 줄
  sheet.querySelectorAll('.sp-row').forEach((u) => {
    if (u.closest('[data-off]') || titleOf(u).includes(s) || descOf(u).includes(s) || !keysOf(u).includes(s)) return;
    u.querySelector('.sp-t')?.setAttribute('data-why', `‘${raw.trim()}’(으)로 찾았어요`);
  });
  // 걸러진 카드에서 마지막으로 보이는 줄 아래 선 없애기
  sheet.querySelectorAll('.sp-card, .sp-in').forEach((box) => {
    const vis = [...box.children].filter((x) => x.matches('.sp-row, .sp-fold') && !x.hasAttribute('data-off'));
    vis.at(-1)?.setAttribute('data-last', '');
  });
  let any = false;
  sheet.querySelectorAll('.sp-sec').forEach((sec) => {
    const vis = [...sec.querySelectorAll('.sp-card')].some((c) => !c.hasAttribute('data-off'));
    if (!vis) off(sec);
    any ||= vis;
  });
  // 찾은 글자 칠하기 (보이는 제목·설명만, 경로는 빼고)
  const H = (window as unknown as { Highlight?: HighlightCtor }).Highlight;
  const reg = (CSS as unknown as HL).highlights;
  if (H && reg) {
    const ranges: Range[] = [];
    const walk = document.createTreeWalker(sheet, NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) {
      const n = walk.currentNode as Text;
      const p = n.parentElement;
      if (!p || p.closest('[data-off], .sp-path, .sp-none, .sp-crumb, dialog, .dd-list')) continue;
      const t = lc(n.data);
      for (let i = t.indexOf(s); i >= 0; i = t.indexOf(s, i + s.length)) {
        const r = new Range();
        r.setStart(n, i);
        r.setEnd(n, i + s.length);
        ranges.push(r);
      }
    }
    reg.set('settings-find', new H(...ranges));
  }
  return any;
}

// ---- 계정: 지금 계정(스킨 바꾸기·로그아웃) → 저장된 다른 계정(바꾸기·로그아웃) → 계정 추가 (최대 ${MAX_ACCOUNTS}개) ----
function AccountSection({ active }: { active: boolean }) {
  const { name, uuid, skin, accounts, loginRunning } = useSyncExternalStore(subscribeAccount, getAccount);
  const draw = (canvas: HTMLCanvasElement | null) => {
    if (canvas && skin) drawSkin(canvas, skin.img, skin.slim);
  };
  // 설정 화면을 열 때마다 스킨 칸의 고른 것을 처음으로 돌린다
  const [skinSeq, setSkinSeq] = useState(0);
  useEffect(() => {
    if (active) setSkinSeq((n) => n + 1);
  }, [active]);
  const others = accounts.filter((a) => a.id !== uuid);
  const full = accounts.length >= MAX_ACCOUNTS;
  const K = '로그인 로그아웃 아이디 계정 마이크로소프트 스킨 전환 바꾸기 추가';
  return (
    <Sec id="s-account" title="계정" desc="게임에 들어갈 Microsoft 계정이에요. 여러 개를 저장해 두고 바꿔 쓸 수 있어요">
      <div className="sp-card">
        {name ? (
          <Row k={K} className="acct" title={name} desc="사용 중인 계정" after={uuid && <span className="sp-path" title={uuid}>UUID {uuid}</span>}>
            <span className={`sp-skin${skin ? '' : ' off'}`} aria-hidden="true">
              {skin ? <canvas width="16" height="32" ref={draw} /> : <I g={''} />}
            </span>
            <button type="button" className="sp-b" onClick={() => requestLogout()}>
              로그아웃
            </button>
          </Row>
        ) : (
          <Row k={K} className="acct" title="로그인이 필요해요" desc="마인크래프트를 가진 Microsoft 계정으로 로그인하면 게임을 할 수 있어요">
            <span className="sp-skin off" aria-hidden="true">
              <I g={''} />
            </span>
            <button type="button" className="sp-b strong" disabled={loginRunning} onClick={doLogin}>
              Microsoft로 로그인
            </button>
          </Row>
        )}
        {others.map((a) => (
          <Row
            key={a.id}
            k={K}
            className="acct-other"
            title={
              <span className="sp-who">
                <SmallFace uuid={a.id} />
                {a.name ?? a.id}
              </span>
            }
            desc="저장된 계정"
          >
            <button type="button" className="sp-b" disabled={loginRunning} onClick={() => void switchAccount(a)}>
              이 계정으로 바꾸기
            </button>
            <button type="button" className="sp-b" onClick={() => requestLogout(a)}>
              로그아웃
            </button>
          </Row>
        ))}
        {name && (
          <Row k={K} title="계정 추가" desc={full ? `계정은 ${MAX_ACCOUNTS}개까지 저장해요. 하나를 로그아웃하면 추가할 수 있어요` : `Microsoft 계정을 더 로그인해 둬요 · 저장된 계정 ${accounts.length}/${MAX_ACCOUNTS}개`}>
            <button type="button" className="sp-b" disabled={full || loginRunning} onClick={doLogin}>
              계정 추가
            </button>
          </Row>
        )}
      </div>
      {name && (
        <>
          <h3 id="g-skin">스킨</h3>
          <div className="sp-card">
            <Row col k="스킨 skin 캐릭터 모습 올리기 png 기본 스킨 적용" title="스킨 바꾸기" desc={`${name} 계정 · 64×64 또는 64×32 PNG, 24KB까지. 고르기만 해서는 안 바뀌고 [적용]을 눌러야 해요`}>
              <div className="skin-inline">
                <SkinPanel inline openSeq={skinSeq} active={active} />
              </div>
            </Row>
          </div>
        </>
      )}
    </Sec>
  );
}

export default function SettingsPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const settings = useSyncExternalStore(subscribeSettings, getSettings);
  const data = useSyncExternalStore(subscribeSettings, getSettingsData);
  const { name: accountName } = useSyncExternalStore(subscribeAccount, getAccount);
  const [loadSeq, setLoadSeq] = useState(0); // 설정을 새로 읽을 때마다 올라간다 (Java·폴더 정보도 같이 다시 확인한다)
  const [loadFailed, setLoadFailed] = useState(false);
  const [pack, setPack] = useState('확인 중…');
  const [own, setOwn] = useState<Set<string>>(new Set());
  const library = useLibraryInfo(loadSeq);

  // 설정 화면을 열 때마다 저장된 값을 다시 읽는다 (제목 줄 새로고침·F5도 같다)
  const load = useCallback(async () => {
    try {
      const d = await loadSettingsData();
      setLoadFailed(false);
      // 고른 인스턴스가 따로 정한 값 (꼬리표·안내 줄)
      const id = String(d.info.instanceId ?? '');
      if (inTauri && id) {
        const r = await invoke<{ ok: boolean; overrides?: Record<string, unknown> }>('instance_settings_get', { id }).catch(() => null);
        setOwn(new Set(Object.entries(r?.overrides ?? {}).filter(([, v]) => v !== null && v !== undefined).map(([k]) => k)));
      } else setOwn(new Set());
    } catch {
      setLoadFailed(true);
    }
    setLoadSeq((n) => n + 1);
  }, []);
  useEffect(() => {
    if (active) load();
  }, [active, load]);
  useEffect(() => registerRefresh('settings', load), [registerRefresh, load]);
  useEffect(() => {
    if (active) updateSkin(); // 설정 밖에서 바뀌었을 수 있다
  }, [active]);
  useEffect(() => {
    const on = () => active && load();
    window.addEventListener('mylauncher:instance', on);
    return () => window.removeEventListener('mylauncher:instance', on);
  }, [active, load]);

  const instId = String(data?.info.instanceId ?? '');
  const inst: ActiveInst | null = instId ? { id: instId, name: data?.info.instance || instId, own } : null;
  const managed = data?.info.managed === true;
  const version = data?.info.launcherVersion ?? '';

  // 모드팩 이름: 서버 인스턴스는 서버 목록에서 (60초 동안은 기억된 목록), 아니면 인스턴스에 적어 둔 모드팩 정보
  // (화면이 보일 때만 읽는다: 켤 때 숨은 설정 화면이 서버 모드 목록을 한 번 더 읽지 않게)
  useEffect(() => {
    if (!data || !active) return;
    if (!managed) {
      const p = data.info.pack;
      setPack(p ? `${p.title ?? ''} ${p.version ?? ''}`.trim() : '없음 (직접 만든 인스턴스)');
      return;
    }
    let alive = true;
    window.launcher
      .getModList(false)
      .then((r) => alive && setPack(r.ok ? `${r.pack} ${r.version}` : '확인하지 못했어요'))
      .catch(() => alive && setPack('확인하지 못했어요'));
    return () => {
      alive = false;
    };
  }, [data, managed, loadSeq, active]);

  // ---- 목차: 한 번에 한 묶음만 보인다 (디스코드 방식). 찾는 중에만 맞는 줄을 모든 묶음에서 한 장에 모은다 ----
  // 묶음은 모두 그려 두고 고르지 않은 것만 data-away로 숨긴다 (찾기가 화면 글자를 그대로 쓰게)
  const body = useRef<HTMLDivElement>(null);
  const sheet = useRef<HTMLDivElement>(null);
  const side = useRef<HTMLElement>(null);
  const [cur, setCur] = useState('s-account'); // 지금 보이는 묶음
  const [spot, setSpot] = useState<{ sec: string; sub: string }>({ sec: 's-account', sub: '' });
  const curRef = useRef(cur);
  curRef.current = cur;
  const searchingRef = useRef(false);
  const pickedSub = useRef(''); // 목차에서 마지막으로 누른 작은 항목
  // 켜진 목차: 찾는 중이 아니면 묶음은 고른 것, 작은 항목만 스크롤로 정한다 (화면 위 35% 기준)
  const spy = useCallback(() => {
    const b = body.current;
    const sh = sheet.current;
    if (!b || !sh) return;
    const top = b.getBoundingClientRect().top;
    const line = b.clientHeight * 0.35;
    const secs = searchingRef.current ? [...sh.querySelectorAll<HTMLElement>('.sp-sec:not([data-off])')] : [...sh.querySelectorAll<HTMLElement>('.sp-sec:not([data-away])')];
    let sec = secs[0]?.id ?? curRef.current;
    let sub = '';
    for (const s of secs) {
      if (s !== secs[0] && s.getBoundingClientRect().top - top >= line) break;
      sec = s.id;
      sub = '';
      for (const h of s.querySelectorAll<HTMLElement>('h3[id]:not([data-off])')) if (h.getBoundingClientRect().top - top < line) sub = h.id;
    }
    // 맨 아래까지 내렸으면 마지막 것 (짧은 끝 항목은 35% 선까지 못 올라오므로)
    if (b.scrollTop > 0 && b.scrollTop + b.clientHeight >= b.scrollHeight - 4 && secs.length) {
      if (searchingRef.current) [sec, sub] = [secs[secs.length - 1].id, ''];
      else sub = [...secs[0].querySelectorAll<HTMLElement>('h3[id]')].at(-1)?.id ?? sub;
    }
    // 목차에서 누른 작은 항목은 그 제목이 화면에 보이는 동안 켜 둔다 (짧은 쪽은 스크롤이 안 돼 선까지 못 온다)
    const picked = pickedSub.current ? document.getElementById(pickedSub.current) : null;
    if (picked && !searchingRef.current && picked.closest('.sp-sec')?.id === sec) {
      const y = picked.getBoundingClientRect().top - top;
      if (y >= -4 && y < b.clientHeight - 24) sub = picked.id;
      else pickedSub.current = '';
    }
    setSpot((o) => (o.sec === sec && o.sub === sub ? o : { sec, sub }));
  }, []);
  const forgetPick = () => {
    pickedSub.current = '';
  };
  const spyFrame = useRef(0);
  const onScroll = () => {
    cancelAnimationFrame(spyFrame.current);
    spyFrame.current = requestAnimationFrame(spy);
  };
  // 좁은 창(목차가 가로줄)에서는 켜진 목차가 보이게 옆으로 민다
  useEffect(() => {
    const a = side.current?.querySelector<HTMLElement>('a.on:not(.sub)');
    if (a && side.current && getComputedStyle(side.current).flexDirection === 'row') a.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [spot.sec]);
  // 목차·바로가기: 다른 묶음이면 그 묶음을 열고(맨 위로, 또는 그 작은 항목으로), 같은 묶음이면 그 자리로 내려간다
  const scrollTo = useRef('');
  const go = useCallback((id: string, smooth = true) => {
    const el = document.getElementById(id);
    const b = body.current;
    if (!el || !b) return;
    const sec = el.classList.contains('sp-sec') ? id : (el.closest('.sp-sec')?.id ?? '');
    if (!sec) return;
    pickedSub.current = id === sec ? '' : id;
    if (!searchingRef.current && sec !== curRef.current) {
      scrollTo.current = id; // 묶음이 보인 뒤(아래 useLayoutEffect)에 옮긴다
      setCur(sec);
      return;
    }
    if (id === sec && !searchingRef.current) b.scrollTo({ top: 0, behavior: smooth && !reduced() ? 'smooth' : 'auto' });
    else el.scrollIntoView({ behavior: smooth && !reduced() ? 'smooth' : 'auto', block: 'start' });
    requestAnimationFrame(spy); // 짧은 쪽은 스크롤이 일어나지 않아 onScroll이 안 온다
  }, [spy]);

  // ---- 찾기 ----
  const [query, setQuery] = useState('');
  const [found, setFound] = useState(true);
  const search = useRef<HTMLInputElement>(null);
  const searching = Boolean(query.trim());
  searchingRef.current = searching;
  // 고르지 않은 묶음 숨기기 (찾는 중에는 모두 보이고 찾기가 거른다). 묶음이 새로 그려져도 붙게 매번 확인한다
  useLayoutEffect(() => {
    sheet.current?.querySelectorAll<HTMLElement>('.sp-sec').forEach((s) => s.toggleAttribute('data-away', !searching && s.id !== cur));
  });
  useLayoutEffect(() => {
    const b = body.current;
    if (!b) return;
    const id = scrollTo.current;
    scrollTo.current = '';
    const el = id && id !== cur ? document.getElementById(id) : null;
    if (el) el.scrollIntoView({ block: 'start' });
    else b.scrollTop = 0;
    spy();
  }, [cur, spy]);
  useLayoutEffect(() => {
    if (!sheet.current) return;
    setFound(runSearch(sheet.current, query));
    if (body.current) body.current.scrollTop = 0;
    spy();
  }, [query, spy]);
  const dimmed = (id: string) => {
    if (!searching) return false;
    const el = document.getElementById(id);
    return !el || Boolean(el.closest('[data-off]'));
  };
  // 목차 누르기. 찾는 중에 맞는 줄이 없어 흐린 것을 누르면 찾기를 풀고 그 묶음으로 간다
  const pick = (id: string) => {
    if (!dimmed(id)) return go(id);
    setQuery('');
    requestAnimationFrame(() => go(id, false)); // 찾기가 풀린 뒤에
  };
  // 화면을 떠나면 찾기를 지운다 (다음에 열었을 때 "맞는 설정이 없어요"만 보이지 않게)
  useEffect(() => {
    if (!active) setQuery('');
  }, [active]);
  const clearQuery = () => {
    setQuery('');
    search.current?.focus();
  };
  // Ctrl+F: 설정 찾기 칸으로
  useEffect(() => {
    if (!active) return;
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f' && !document.querySelector('dialog[open]')) {
        e.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
    };
    document.addEventListener('keydown', key);
    return () => document.removeEventListener('keydown', key);
  }, [active]);

  // ---- 다른 화면이 부탁한 묶음으로 내려가기 (화면이 보인 뒤에) ----
  const pending = useRef('');
  useEffect(() => {
    const open = (e: Event) => {
      const name = (e as CustomEvent<string>).detail;
      pending.current = JUMP[name] ?? (/^[sg]-/.test(name) ? name : '');
      setQuery('');
      if (!active) return;
      requestAnimationFrame(() => {
        if (pending.current) go(pending.current, false);
        pending.current = '';
      });
    };
    window.addEventListener('mylauncher:settings-tab', open);
    return () => window.removeEventListener('mylauncher:settings-tab', open);
  }, [active, go]);
  // 빠른 찾기의 "설정에서 찾기": 찾기 칸에 그 글자를 넣는다
  useEffect(() => {
    const fill = (e: Event) => setQuery((e as CustomEvent<string>).detail);
    window.addEventListener('mylauncher:settings-search', fill);
    return () => window.removeEventListener('mylauncher:settings-search', fill);
  }, []);
  useEffect(() => {
    if (!active) return;
    requestAnimationFrame(() => {
      if (pending.current) go(pending.current, false);
      pending.current = '';
      spy();
    });
  }, [active, go, spy]);

  // ---- 저장 공간·백업 묶음이 화면에 보이면 용량을 계산한다 (열 때마다 한 번, 묶음마다 따로) ----
  const [storageSeen, setStorageSeen] = useState(false);
  const [backupSeen, setBackupSeen] = useState(false);
  useEffect(() => {
    if (!active) {
      setStorageSeen(false);
      setBackupSeen(false);
      return;
    }
    if (!body.current) return;
    const marks: [string, () => void][] = [['s-storage', () => setStorageSeen(true)], ['s-backup', () => setBackupSeen(true)]];
    const io = new IntersectionObserver((es) => es.forEach((x) => x.isIntersecting && marks.find(([id]) => id === x.target.id)?.[1]()), { root: body.current });
    for (const [id] of marks) {
      const el = document.getElementById(id);
      if (el) io.observe(el);
    }
    return () => io.disconnect();
  }, [active]);

  // 홈 배치가 다른 묶음(화면의 테마 코드, 홈의 기본값으로)에서 바뀌면 올려서 홈 배치 칸이 다시 읽게 한다
  const [layoutSeq, setLayoutSeq] = useState(0);
  const bumpLayout = useCallback(() => setLayoutSeq((n) => n + 1), []);

  const backupRoot = library && instId ? `${library.root}\\instances\\${instId}\\mylauncher-backups` : '';

  return (
    <section className="page sp" data-page="settings" hidden={!active}>
      <div className="sp-main">
        <nav className={`sp-side${searching ? ' searching' : ''}`} ref={side} aria-label="설정 목차">
          <div className="sp-back">
            <BackButton className="sp-sq" />
            <h1>전체 설정</h1>
          </div>
          <label className="sp-find">
            <I g={''} />
            <input
              ref={search}
              type="search"
              placeholder="설정 찾기"
              aria-label="설정 찾기"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape' && query) {
                  e.stopPropagation(); // 화면을 옮기지 않고 찾기만 지운다
                  setQuery('');
                }
              }}
            />
            {searching ? (
              <button type="button" className="sp-clr" aria-label="찾기 지우기" onClick={clearQuery}>
                <I g={''} />
              </button>
            ) : (
              <span className="sp-keys" aria-hidden="true">
                <kbd>Ctrl</kbd>+<kbd>F</kbd>
              </span>
            )}
          </label>
          <span className="sp-brk" />
          {TOC.filter((t) => !t.sub).map((t) => (
            <Fragment key={t.id}>
              <TocLink t={t} on={spot.sec === t.id} dim={dimmed(t.id)} onGo={pick} dot={t.id === 's-account' && !accountName} mark={t.id === 's-storage' && Boolean(library?.missing)} />
              {/* 작은 항목: 지금 묶음이면 부드럽게 펼쳐진다 (칸 높이만 바뀌고 위치는 안 튄다) */}
              {TOC.some((x) => x.of === t.id) && (
                <div className={`sp-subs${spot.sec === t.id ? ' open' : ''}`}>
                  <div className="sp-subs-in">
                    {TOC.filter((x) => x.of === t.id).map((x) => (
                      <TocLink key={x.id} t={x} on={spot.sub === x.id} dim={dimmed(x.id)} onGo={pick} dot={false} mark={false} />
                    ))}
                  </div>
                </div>
              )}
            </Fragment>
          ))}
          {/* 맨 아래: 버전 한 줄 = 정보 묶음 열기 */}
          <span className="sp-ver-gap" aria-hidden="true" />
          <a
            href="#s-info"
            className={`sp-ver${spot.sec === 's-info' ? ' on' : ''}${dimmed('s-info') ? ' dim' : ''}`}
            aria-current={spot.sec === 's-info' ? 'location' : undefined}
            aria-label="정보"
            onClick={(e) => {
              e.preventDefault();
              pick('s-info');
            }}
          >
            <span>{version ? `MyLauncher v${version}` : 'MyLauncher'}</span>
            <span className="sp-m">정보</span>
          </a>
        </nav>

        {/* 직접 굴리거나 누르면 목차에서 누른 작은 항목 기억을 버린다 (그다음부터는 스크롤 위치로) */}
        <div className="sp-body" ref={body} onScroll={onScroll} onWheel={forgetPick} onPointerDown={forgetPick} onKeyDown={forgetPick}>
          <div className={`sp-sheet${searching ? ' searching' : ''}`} ref={sheet}>
            {!found && (
              <div className="sp-none">
                <span className="sp-m">"{query.trim()}"에 맞는 설정이 없어요</span>
                <button type="button" className="sp-b" onClick={clearQuery}>
                  찾기 지우기
                </button>
              </div>
            )}
            <AccountSection active={active} />
            <GameSection settings={settings} data={data} inst={inst} loadSeq={loadSeq} loadFailed={loadFailed} />
            <BehaveSection settings={settings} />
            <BackupSection settings={settings} data={data} inst={inst} folderMissing={Boolean(library?.missing)} backupRoot={backupRoot} visible={backupSeen || searching} />
            <DecorSection settings={settings} inst={inst} active={active} loadSeq={loadSeq} layoutSeq={layoutSeq} onLayoutChanged={bumpLayout} />
            <StorageSection data={data} library={library} inst={inst} visible={storageSeen || searching} />
            <UpdateSection settings={settings} version={version} />
            <NetSection settings={settings} />
            <AdvSection settings={settings} inst={inst} />
            <Sec id="s-info" title="정보" desc="런처와 지금 고른 인스턴스예요">
              <div className="sp-card">
                <div className="sp-facts" data-k="버전 정보">
                  <span className="k">런처</span>
                  <span>{version ? `MyLauncher v${version}` : 'MyLauncher'}</span>
                  <span className="k">실행 환경</span>
                  <span className="sp-m">{runtimeText()}</span>
                  {inst ? (
                    <>
                      <span className="sub-head">
                        <ScopeTag inst={inst} />
                        <button type="button" className="sp-link" onClick={() => openInstanceManage(inst.id, 'overview')}>
                          인스턴스 화면에서 보기
                        </button>
                      </span>
                      <span className="k">마인크래프트</span>
                      <span>{[data?.info.minecraft, data?.info.forge].filter(Boolean).join(' · ')}</span>
                      <span className="k">모드팩</span>
                      <span>{pack}</span>
                      {managed && (
                        <>
                          <span className="k">서버 주소</span>
                          <span>{data?.info.server}</span>
                        </>
                      )}
                    </>
                  ) : (
                    <>
                      <span className="k">고른 인스턴스</span>
                      <span className="sp-m">없음</span>
                    </>
                  )}
                </div>
              </div>
            </Sec>
          </div>
        </div>
      </div>
    </section>
  );
}

function TocLink({ t, on, dim, dot, mark, onGo }: { t: (typeof TOC)[number]; on: boolean; dim: boolean; dot: boolean; mark: boolean; onGo: (id: string) => void }) {
  return (
    <>
      {t.group && <span className="sp-grp">{t.group}</span>}
      <a
        href={`#${t.id}`}
        className={`${t.sub ? 'sub' : ''}${on ? ' on' : ''}${dim ? ' dim' : ''}`}
        aria-current={on ? 'location' : undefined}
        onClick={(e) => {
          e.preventDefault();
          onGo(t.id);
        }}
      >
        {t.icon && <I g={t.icon} />}
        {t.label}
        {dot && <span className="sp-dot" role="img" aria-label="로그인이 필요해요" title="로그인이 필요해요" />}
        {mark && <I g={''} className="mark" />}
      </a>
    </>
  );
}
