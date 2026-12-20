// 소식 한곳: RPG 공지 · RPG 패치노트(서버 모드) · 런처 패치노트 · 모드팩 변경 내역을 날짜순으로 모은다.
// 공지는 newsStore(GitHub)에서, 패치노트는 Rust home/patchnotes.rs에서 온다. 읽음 표시는 이 컴퓨터에만 기억한다.
import { useSyncExternalStore } from 'react';
import { getNews, subscribeNews, hasNoticePhoto, type Notice } from './newsStore';
import { inTauri, invoke } from '../tauri';
import { packItemsOrKept, type KeptPack } from './keepPack';
import { wantsServerNotes } from './serverNotes';
import type { Instance, ListResult } from '../../pages/instances/types';
import type { PatchEntry, PatchNotesResult } from '../../bridge/types';

export type NewsKind = 'notice' | 'server' | 'launcher' | 'pack';
const NEWS_KINDS: { id: NewsKind; label: string }[] = [
  { id: 'notice', label: 'RPG 공지' },
  { id: 'server', label: 'RPG 패치노트' },
  { id: 'launcher', label: '런처' },
  { id: 'pack', label: '모드팩' },
];
export const kindLabel = (k: NewsKind) => NEWS_KINDS.find((x) => x.id === k)!.label;

export interface NewsItem {
  id: string;
  kind: NewsKind;
  label: string; // 이벤트, 버전 번호 등
  title: string;
  date: string; // YYYY-MM-DD (모르면 빈 글자)
  body: string; // 공지 글
  notes: string[]; // 패치노트 줄
  image?: string;
  link?: boolean;
  noticeId?: Notice['id'];
  instId?: string; // 모드팩이면 그 인스턴스
  read: boolean;
}

type Entry = PatchEntry;

const KEEP = { server: 40, launcher: 40, pack: 5 }; // 종류마다 보여 줄 개수 (모드팩은 하나에 5개)
const READ_KEY = 'newsRead';
const FRESH_DAYS = 7; // 처음 쓰는 사람에게는 이 안의 소식만 "안 읽음"으로

let readIds: Set<string> | null = null;
let notes: NewsItem[] = []; // 패치노트들 (공지는 newsStore에 있다)
let loading = true;
let errors: string[] = []; // 받지 못한 종류
let snapshot: { items: NewsItem[]; loading: boolean; errors: string[] } = { items: [], loading, errors };
const listeners = new Set<() => void>();

function saveRead() {
  try {
    localStorage.setItem(READ_KEY, JSON.stringify([...(readIds ?? [])].slice(-600)));
  } catch {
    // 저장하지 못해도 지금 화면에는 적용된다
  }
}
function loadRead() {
  try {
    const v = JSON.parse(localStorage.getItem(READ_KEY) ?? 'null');
    if (Array.isArray(v)) return new Set(v.map(String));
  } catch {
    // 망가졌으면 처음부터
  }
  return null;
}

// 첫 줄에서 제목이 될 앞부분을 고른다 ("잠재능력 옵션이 늘었어요 — 장갑…" → "잠재능력 옵션이 늘었어요").
// 앞 꼬리표 "(관리자) "는 떼고, 깔끔하게 자를 곳이 없거나 너무 길면 쓰지 않는다 (문장 중간에서 끊긴 제목을 만들지 않으려고).
function headline(e: Entry, fallback: string) {
  if (e.title && e.title !== e.version) return e.title;
  const first = (e.notes[0] ?? '').replace(/^\s*[([][^)\]]{1,12}[)\]]\s*/, '');
  const head = first.split(/ — | - | → |: |, |\. | \(/)[0].trim();
  return head.length >= 4 && head.length <= 34 ? head : fallback;
}

function toItem(kind: NewsKind, e: Entry, name: string, key = ''): NewsItem {
  const pack = kind === 'pack';
  return {
    id: `${kind}:${key}:${e.version}`,
    kind,
    label: kind === 'server' ? `모드 ${e.version}` : e.version,
    title: pack ? `${name} ${e.version}` : headline(e, `${name} ${e.version} 업데이트`),
    date: e.date ?? '',
    body: '',
    notes: e.notes,
    instId: pack ? key : undefined,
    read: true,
  };
}

function rebuild() {
  // 자동으로 만든 업데이트 소식(id가 update-로 시작)은 패치노트와 같은 내용이라 뺀다
  const notices = (getNews().result?.notices ?? [])
    .filter((n) => !String(n.id).startsWith('update-'))
    .map((n): NewsItem => ({
      id: `notice:${n.id}`,
      kind: n.label === '런처' ? 'launcher' : 'notice', // '런처' 공지는 서버와 상관없는 런처 소식
      label: n.label === '런처' ? '공지' : n.label,
      title: n.title,
      date: n.date,
      body: n.detail || n.body || '자세한 내용이 없는 공지예요.',
      notes: [],
      image: hasNoticePhoto(n) ? n.imageUrl : undefined,
      link: Boolean(n.link),
      noticeId: n.id,
      read: true,
    }));
  const all = [...notices, ...notes].sort((a, b) => b.date.localeCompare(a.date));
  readIds ??= loadRead();
  // 처음 한 번: 옛 소식은 읽은 것으로 (공지까지 온 뒤에)
  if (!readIds && !loading && getNews().result) {
    const since = new Date(Date.now() - FRESH_DAYS * 86_400_000).toISOString().slice(0, 10);
    readIds = new Set(all.filter((i) => i.date < since).map((i) => i.id));
    saveRead();
  }
  snapshot = { items: all.map((i) => ({ ...i, read: readIds ? readIds.has(i.id) : true })), loading, errors };
  listeners.forEach((fn) => fn());
}

async function getNotes(kind: 'server' | 'launcher' | 'pack', fresh: boolean, id?: string): Promise<PatchNotesResult> {
  try {
    return await window.launcher.getPatchNotes(kind, fresh, id);
  } catch {
    return { ok: false, entries: [] };
  }
}

let running = false;
let again = false;
const keptPacks = new Map<string, KeptPack<NewsItem>>(); // 인스턴스마다 지난번에 받은 모드팩 소식 (못 받았을 때 보이던 것을 유지)
export async function loadNews(fresh = false): Promise<void> {
  if (running) {
    again = true;
    return;
  }
  if (!inTauri) return;
  running = true;
  const bad: string[] = [];
  try {
    const list = await invoke<ListResult>('instances_list').catch((): ListResult => ({ ok: false }));
    const packs: Instance[] = (list.instances ?? []).filter((i) => i.source && i.source.provider !== 'file');
    // RPG 패치노트는 RPG 서버 인스턴스가 있는 사람만 받는다 (없으면 요청도 오류 알림도 없다). 목록을 못 읽었으면 받지 않고 지난번 것을 둔다.
    const want = wantsServerNotes(list);
    const none: PatchNotesResult = { ok: true, entries: [] };
    const [server, launcher, ...rest] = await Promise.all([want === true ? getNotes('server', fresh) : none, getNotes('launcher', fresh), ...packs.map((i) => getNotes('pack', fresh, i.id))]);
    if (!server.ok) bad.push('RPG 패치노트');
    if (!launcher.ok) bad.push('런처 패치노트');
    rest.forEach((r, n) => !r.ok && bad.push(`${packs[n].name} 변경 내역`));
    // 모드팩 변경 내역을 못 받았으면 같은 모드팩에서 보이던 소식은 그대로 둔다 (다른 인스턴스·다른 모드팩 것은 남기지 않는다)
    const packItems = rest.map((r, n) => {
      const inst = packs[n];
      const pack = `${inst.source?.provider}:${inst.source?.projectId}`;
      const items = packItemsOrKept(
        r.ok,
        r.entries.slice(0, KEEP.pack).map((e) => toItem('pack', e, inst.name, inst.id)),
        keptPacks.get(inst.id),
        pack,
      );
      keptPacks.set(inst.id, { pack, items });
      return items;
    });
    if (list.ok) {
      for (const id of [...keptPacks.keys()]) if (!packs.some((i) => i.id === id)) keptPacks.delete(id);
    } else {
      packItems.push(...[...keptPacks.values()].map((k) => k.items)); // 인스턴스 목록을 못 읽었으면 보이던 모드팩 소식을 그대로 둔다
    }
    notes = [
      ...(want === 'unknown' ? notes.filter((i) => i.kind === 'server') : []), // 목록을 못 읽었으면 보이던 RPG 패치노트 유지
      ...server.entries.slice(0, KEEP.server).map((e) => toItem('server', e, 'RPG 모드')),
      ...launcher.entries.slice(0, KEEP.launcher).map((e) => toItem('launcher', e, '런처')),
      ...packItems.flat(),
    ];
  } finally {
    running = false;
    loading = false;
    errors = bad;
    rebuild();
  }
  if (again) {
    again = false;
    return loadNews();
  }
}

// 켤 때 한 번 (App.tsx). 공지가 새로 오면 다시 모은다. 인스턴스가 늘거나 바뀌면 모드팩 패치노트도 다시 읽는다 (5분은 기억해 둔 것을 쓴다).
export function startNewsFeed() {
  const stop = subscribeNews(rebuild);
  loadNews();
  const timer = setInterval(() => !document.hidden && loadNews(), 10 * 60 * 1000);
  let wait = 0;
  const later = () => {
    window.clearTimeout(wait);
    wait = window.setTimeout(() => loadNews(), 2000);
  };
  window.addEventListener('mylauncher:instances', later);
  return () => {
    stop();
    clearInterval(timer);
    window.clearTimeout(wait);
    window.removeEventListener('mylauncher:instances', later);
  };
}

export function markRead(ids: string[]) {
  readIds ??= new Set();
  if (ids.every((i) => readIds!.has(i))) return;
  ids.forEach((i) => readIds!.add(i));
  saveRead();
  rebuild();
}
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
};
export const useNewsFeed = () => useSyncExternalStore(subscribe, () => snapshot);

// 이 사람과 관련된 소식만: RPG 공지·패치노트는 RPG 서버 인스턴스가 있는 사람에게만 (홈의 소식 판·안 읽음 점)
export const relevant = (items: NewsItem[], server: boolean) => items.filter((i) => server || (i.kind !== 'notice' && i.kind !== 'server'));

// 소식 화면을 열고 그 소식을 바로 보여 준다 (kind만 주면 그 종류로 거른다)
export function openNews(target: { id?: string; kind?: NewsKind } = {}) {
  window.__reactNav.showPage('news');
  setTimeout(() => window.dispatchEvent(new CustomEvent('mylauncher:news', { detail: target })), 0);
}

// 읽기 화면용: "2026년 11월 27일" (몇 월 며칠인지 바로 보이게)
export function fullDate(date: string) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  return m ? `${m[1]}년 ${Number(m[2])}월 ${Number(m[3])}일` : date;
}

// "오늘 · 어제 · 3일 전 · 11월 27일"
export function newsDate(date: string) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  if (!m) return date;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])).getTime();
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - d) / 86_400_000);
  if (days === 0) return '오늘';
  if (days === 1) return '어제';
  if (days > 1 && days < 7) return `${days}일 전`;
  return `${Number(m[1]) !== new Date().getFullYear() ? `${m[1]}년 ` : ''}${Number(m[2])}월 ${Number(m[3])}일`;
}
