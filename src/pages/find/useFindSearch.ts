// 찾기: 고른 곳들(Modrinth·CurseForge·FTB)에서 같이 찾아 섞고, 아래로 내리면 이어서 받는다.
// FindPage(모드팩)와 ContentMarket(인스턴스의 모드·팩)이 같이 쓴다. 무엇을 어떻게 찾을지는 fetch가 정한다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { inTauri } from '../../lib/tauri';
import type { Hit } from '../instances/types';
import { mergeHits, totalDownloads } from './merge';

export type Provider = 'modrinth' | 'curseforge' | 'ftb';
export type CatProvider = 'modrinth' | 'curseforge';
export type Cats = Record<CatProvider, string[]>;
export const PROVIDER_NAME: Record<Provider, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', ftb: 'FTB' };
export const NO_CATS: Cats = { modrinth: [], curseforge: [] };
// alt: 두 사이트에 같이 있어서 하나로 합쳤을 때 다른 쪽 (find/merge.ts). 남는 쪽(provider)은 Modrinth
export type Found = Hit & { provider: Provider; alt?: { provider: CatProvider; id: string; downloads: number } };
export const makerOf = (h: Hit) => h.org?.name ?? h.author; // 화면에 보일 만든 사람 (단체가 올린 것이면 단체 이름)
export const keyOf = (h: Found) => `${h.provider}:${h.id}`;
export interface SearchResult {
  ok: boolean;
  error?: string;
  hits?: Hit[];
  total?: number;
}
const PAGE = 20; // 한 번에 받는 수 (Rust의 limit·pageSize와 같다)

// 분류를 켜고 끈다 (CurseForge는 하나만)
export const toggleCat = (c: Cats, p: CatProvider, id: string): Cats => ({ ...c, [p]: c[p].includes(id) ? c[p].filter((x) => x !== id) : p === 'curseforge' ? [id] : [...c[p], id].slice(-8) });

// 어디서 찾을지. 한쪽 분류만 골랐으면 그쪽에서만 찾는다 (다른 쪽은 그 분류를 모른다)
export const sourcesFor = (all: CatProvider[], cats: Cats): CatProvider[] => (cats.modrinth.length || cats.curseforge.length ? all.filter((p) => cats[p].length > 0) : all);

interface Options {
  active: boolean; // 화면이 보이는 동안만 찾는다
  paused: boolean; // 상세를 보는 중에는 이어서 받지 않는다
  from: Provider[];
  byDownloads: boolean;
  blocked: string; // 찾을 수 없는 이유
  none: string; // 결과가 없을 때 글자
  key: string; // 바뀌면 처음부터 다시 찾는다
  fetch: (provider: Provider, offset: number) => Promise<SearchResult>;
}

export function useFindSearch(o: Options) {
  const [hits, setHits] = useState<Found[]>([]);
  const [more, setMore] = useState<Provider[]>([]); // 더 받을 것이 남은 곳
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [loading, setLoading] = useState(false);
  const seq = useRef(0);
  const page = useRef(0);
  const scroller = useRef<HTMLDivElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const opt = useRef(o);
  opt.current = o;
  const moreRef = useRef(more);
  moreRef.current = more;

  const search = useCallback(async (first: boolean) => {
    const { from: all, byDownloads, blocked, none, fetch } = opt.current;
    const mine = ++seq.current;
    if (first) page.current = 0;
    if (blocked) {
      setHits([]);
      setMore([]);
      setTotal(0);
      setLoading(false);
      return setNote(blocked);
    }
    const from = first ? all : all.filter((p) => moreRef.current.includes(p));
    if (!from.length) return;
    const offset = page.current * PAGE;
    setLoading(true);
    setNote(first ? '찾는 중…' : '');
    const results = await Promise.all(from.map((p) => fetch(p, offset).catch((e): SearchResult => ({ ok: false, error: String(e) }))));
    if (mine !== seq.current) return;
    setLoading(false);
    page.current++;
    const lists = results.map((r, n) => (r.ok && r.hits ? r.hits.map((h): Found => ({ ...h, provider: from[n] })) : []));
    // 많이 받은 순은 받은 수(두 곳에 있으면 더한 값)로, 나머지는 한 곳씩 번갈아 섞는다. 두 곳에 같이 있는 것은 한 줄로 합친다
    let mixed: Found[] = [];
    if (byDownloads) mixed = mergeHits([], lists.flat()).sort((a, b) => totalDownloads(b) - totalDownloads(a));
    else {
      for (let i = 0; i < Math.max(...lists.map((l) => l.length)); i++) for (const l of lists) if (l[i]) mixed.push(l[i]);
      mixed = mergeHits([], mixed);
    }
    const failed = results.map((r, n) => (r.ok && r.hits ? '' : `${PROVIDER_NAME[from[n]]}: ${r.error ?? '찾지 못했어요.'}`)).filter(Boolean);
    setHits((old) => mergeHits(first ? [] : old, mixed));
    setMore(from.filter((_, n) => lists[n].length > 0 && offset + lists[n].length < (results[n].total ?? 0)));
    if (first) {
      setTotal(results.reduce((sum, r) => sum + (r.total ?? 0), 0));
      scroller.current?.scrollTo({ top: 0 });
    }
    setNote(failed.length ? failed.join(' · ') : first && !mixed.length ? none : '');
  }, []);

  // 화면에 다시 들어올 때는 찾는 조건이 그대로고 결과도 있으면 다시 찾지 않는다 (목록이 깜빡이고 맨 위로 올라가서)
  const lastKey = useRef<string | null>(null);
  const hasHits = useRef(false);
  hasHits.current = hits.length > 0;
  useEffect(() => {
    if (!o.active || !inTauri) return;
    if (lastKey.current === o.key && hasHits.current) return;
    const t = setTimeout(() => {
      lastKey.current = o.key;
      search(true);
    }, 400);
    return () => clearTimeout(t);
  }, [o.active, o.key, search]);

  // 아래 끝이 보이면 이어서 받는다
  const canMore = more.length > 0 && !loading && !o.paused;
  useEffect(() => {
    const el = end.current;
    if (!el || !canMore || !o.active) return;
    const io = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && search(false), { root: scroller.current, rootMargin: '400px' });
    io.observe(el);
    return () => io.disconnect();
  }, [canMore, o.active, hits.length, search]);

  return { hits, total, note, loading, canMore, search, scroller, end };
}
export type FindSearch = ReturnType<typeof useFindSearch>;
