// 전체 설정: 왼쪽 목차(+찾기) + 오른쪽 한 장(9묶음). 목업 docs/mockup/settings.html, 계획 docs/archive/settings-plan.md.
// 값은 lib/settings/settingsStore.ts에 모이고, 묶음마다 pages/settings/*Section.tsx가 그린다. 바꾸면 바로 저장하고 아래 안내에 [되돌리기]가 붙는다.
// 다른 화면이 showSettingsTab('account' …)을 부르면 그 묶음으로 내려간다 (JUMP).
import { useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useApp } from '../app/AppContext';
import BackButton from '../components/BackButton';
import { MAX_ACCOUNTS, doLogin, getAccount, requestLogout, requestSkinChange, subscribeAccount, updateSkin } from '../lib/accountStore';
import { openInstanceManage } from '../lib/play/playFlow';
import { drawSkin } from '../lib/skin';
import { getSettings, getSettingsData, loadSettingsData, subscribeSettings } from '../lib/settings/settingsStore';
import { inTauri, invoke } from '../lib/tauri';
import AdvSection from './settings/AdvSection';
import GameSection from './settings/GameSection';
import { BehaveSection, LookSection, NetSection, UpdateSection } from './settings/LauncherSections';
import StorageSection, { useLibraryInfo } from './settings/StorageSection';
import { runtimeText } from './settings/VersionInstallCard';
import { I, Row, ScopeTag, Sec, setOpenInstSettings, type ActiveInst } from './settings/sheet';

setOpenInstSettings((id, tab) => openInstanceManage(id, tab));

// 목차: 큰 묶음과 게임 기본값 안의 작은 묶음(sub)
const TOC: { id: string; label: string; icon?: string; group?: string; sub?: boolean }[] = [
  { id: 's-account', label: '계정', icon: '' },
  { id: 's-game', label: '게임 기본값', icon: '', group: '게임' },
  { id: 'g-mem', label: '메모리', sub: true },
  { id: 'g-win', label: '게임 창·옵션', sub: true },
  { id: 'g-backup', label: '월드 백업', sub: true },
  { id: 'g-java', label: 'Java', sub: true },
  { id: 's-behave', label: '런처 동작', icon: '', group: '런처' },
  { id: 's-look', label: '테마', icon: '' },
  { id: 's-storage', label: '저장 공간', icon: '' },
  { id: 's-update', label: '업데이트', icon: '' },
  { id: 's-net', label: '네트워크', icon: '' },
  { id: 's-adv', label: '고급', icon: '', group: '그 밖' },
  { id: 's-info', label: '정보', icon: '' },
];

// showSettingsTab(이름) → 내려갈 곳. 예전 탭 이름도 받는다
const JUMP: Record<string, string> = {
  account: 's-account',
  game: 's-game',
  memory: 'g-mem',
  window: 'g-win',
  backup: 'g-backup',
  java: 'g-java',
  run: 's-behave',
  behave: 's-behave',
  look: 's-look',
  folders: 's-storage',
  storage: 's-storage',
  update: 's-update',
  network: 's-net',
  advanced: 's-adv',
  info: 's-info',
};

const reduced = () => document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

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
  sheet.querySelectorAll('.sp-note, .sp-confirm').forEach(off);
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
      if (!p || p.closest('[data-off], .sp-path, .sp-none, dialog, .dd-list')) continue;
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

// ---- 계정 ----
function AccountSection() {
  const { name, uuid, skin, accounts, loginRunning } = useSyncExternalStore(subscribeAccount, getAccount);
  const draw = (canvas: HTMLCanvasElement | null) => {
    if (canvas && skin) drawSkin(canvas, skin.img, skin.slim);
  };
  return (
    <Sec id="s-account" title="계정" desc="게임에 들어갈 Microsoft 계정이에요">
      <div className="sp-card">
        {name ? (
          <Row k="로그인 로그아웃 아이디 계정 마이크로소프트" className="acct" title={name} desc="사용자 이름" after={uuid && <span className="sp-path" title={uuid}>UUID {uuid}</span>}>
            <span className={`sp-skin${skin ? '' : ' off'}`} aria-hidden="true">
              {skin ? <canvas width="16" height="32" ref={draw} /> : <I g={''} />}
            </span>
            <button type="button" className="sp-b" onClick={requestSkinChange}>
              스킨 바꾸기
            </button>
            {accounts.length < MAX_ACCOUNTS && (
              <button type="button" className="sp-b" disabled={loginRunning} onClick={doLogin}>
                계정 추가
              </button>
            )}
            <button type="button" className="sp-b" onClick={() => requestLogout()}>
              로그아웃
            </button>
          </Row>
        ) : (
          <Row k="로그인 로그아웃 아이디 계정 마이크로소프트" className="acct" title="로그인이 필요해요" desc="마인크래프트를 가진 Microsoft 계정으로 로그인하면 게임을 할 수 있어요">
            <span className="sp-skin off" aria-hidden="true">
              <I g={''} />
            </span>
            <button type="button" className="sp-b strong" disabled={loginRunning} onClick={doLogin}>
              Microsoft로 로그인
            </button>
          </Row>
        )}
      </div>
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
      .then((r: { ok: boolean; pack?: string; version?: string }) => alive && setPack(r.ok ? `${r.pack} ${r.version}` : '확인하지 못했어요'))
      .catch(() => alive && setPack('확인하지 못했어요'));
    return () => {
      alive = false;
    };
  }, [data, managed, loadSeq, active]);

  // ---- 목차: 누르면 내려가고, 내리면 지금 묶음이 켜진다 (화면 위 35% 기준) ----
  const body = useRef<HTMLDivElement>(null);
  const sheet = useRef<HTMLDivElement>(null);
  const side = useRef<HTMLElement>(null);
  const [spot, setSpot] = useState<{ sec: string; sub: string }>({ sec: 's-account', sub: '' });
  const spy = useCallback(() => {
    const b = body.current;
    const sh = sheet.current;
    if (!b || !sh) return;
    const top = b.getBoundingClientRect().top;
    const line = b.clientHeight * 0.35;
    const secs = [...sh.querySelectorAll<HTMLElement>('.sp-sec:not([data-off])')];
    let sec = secs[0]?.id ?? '';
    let sub = '';
    for (const s of secs) {
      if (s.getBoundingClientRect().top - top >= line) break;
      sec = s.id;
      sub = '';
      for (const h of s.querySelectorAll<HTMLElement>('h3[id]:not([data-off])')) if (h.getBoundingClientRect().top - top < line) sub = h.id;
    }
    if (b.scrollTop > 0 && b.scrollTop + b.clientHeight >= b.scrollHeight - 4 && secs.length) [sec, sub] = [secs[secs.length - 1].id, ''];
    setSpot((o) => (o.sec === sec && o.sub === sub ? o : { sec, sub }));
  }, []);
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
  const go = useCallback((id: string, smooth = true) => {
    const el = document.getElementById(id);
    if (!el || !body.current) return;
    el.scrollIntoView({ behavior: smooth && !reduced() ? 'smooth' : 'auto', block: 'start' });
  }, []);

  // ---- 찾기 ----
  const [query, setQuery] = useState('');
  const [found, setFound] = useState(true);
  const search = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    if (!sheet.current) return;
    setFound(runSearch(sheet.current, query));
    if (body.current) body.current.scrollTop = 0;
    spy();
  }, [query, spy]);
  const searching = Boolean(query.trim());
  const dimmed = (id: string) => {
    if (!searching) return false;
    const el = document.getElementById(id);
    return !el || Boolean(el.closest('[data-off]'));
  };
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

  // ---- 저장 공간 묶음이 화면에 보이면 용량을 계산한다 (열 때마다 한 번) ----
  const [storageSeen, setStorageSeen] = useState(false);
  useEffect(() => {
    if (!active) return setStorageSeen(false);
    const el = document.getElementById('s-storage');
    if (!el || !body.current) return;
    const io = new IntersectionObserver((es) => es.some((x) => x.isIntersecting) && setStorageSeen(true), { root: body.current });
    io.observe(el);
    return () => io.disconnect();
  }, [active]);

  const backupRoot = library && instId ? `${library.root}\\instances\\${instId}\\mylauncher-backups` : '';

  return (
    <section className="page sp" data-page="settings" hidden={!active}>
      <div className="sp-main">
        <nav className={`sp-side${spot.sec === 's-game' ? ' in-game' : ''}${searching ? ' searching' : ''}`} ref={side} aria-label="설정 목차">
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
          {TOC.map((t) => (
            <TocLink key={t.id} t={t} on={t.sub ? spot.sub === t.id : spot.sec === t.id} dim={dimmed(t.id)} onGo={go} dot={t.id === 's-account' && !accountName} mark={t.id === 's-storage' && Boolean(library?.missing)} />
          ))}
        </nav>

        <div className="sp-body" ref={body} onScroll={onScroll}>
          <div className="sp-sheet" ref={sheet}>
            {!found && (
              <div className="sp-none">
                <span className="sp-m">"{query.trim()}"에 맞는 설정이 없어요</span>
                <button type="button" className="sp-b" onClick={clearQuery}>
                  찾기 지우기
                </button>
              </div>
            )}
            <AccountSection />
            <GameSection settings={settings} data={data} inst={inst} folderMissing={Boolean(library?.missing)} backupRoot={backupRoot} loadSeq={loadSeq} loadFailed={loadFailed} />
            <BehaveSection settings={settings} />
            <LookSection loadSeq={loadSeq} settings={settings} active={active} />
            <StorageSection data={data} library={library} inst={inst} visible={storageSeen || searching} />
            <UpdateSection settings={settings} version={version} />
            <NetSection settings={settings} />
            <AdvSection settings={settings} data={data} inst={inst} />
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
        tabIndex={dim ? -1 : undefined}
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
