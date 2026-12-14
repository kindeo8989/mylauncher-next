// 마인크래프트 공식 소식·자바판 패치노트 (소식 화면의 "마인크래프트" 탭). Rust home/minecraft.rs가 모양을 맞춰 보낸다.
// 영어 원문 그대로이고, 안 읽음 표시는 따로 하지 않는다. 탭을 처음 열 때 받는다.
import { useEffect, useState } from 'react';
import { inTauri, invoke } from '../tauri';

export interface McNews {
  id: string;
  title: string;
  date: string;
  text: string;
  image: string | null;
  link: boolean; // 누르면 minecraft.net에서 읽는다
}
export interface McPatch {
  id: string;
  title: string;
  version: string;
  type: 'release' | 'snapshot';
  date: string;
  text: string;
  image: string | null;
}
export interface McList {
  ok: boolean;
  error?: string;
  fromCache?: boolean;
  news: McNews[];
  patches: McPatch[];
}

let data: McList | null = null;
let pending: Promise<void> | null = null;
const subs = new Set<() => void>();

export function loadMinecraft(fresh = false): Promise<void> {
  if (!inTauri) return Promise.resolve();
  if (pending) return pending;
  pending = invoke<McList>('mc_news', { fresh })
    .catch((): McList => ({ ok: false, error: '소식을 불러오는 중 문제가 생겼어요.', news: [], patches: [] }))
    .then((r) => {
      data = r;
      subs.forEach((fn) => fn());
    })
    .finally(() => {
      pending = null;
    });
  return pending;
}

// enabled가 처음 true가 될 때 한 번 받는다
export function useMinecraft(enabled: boolean) {
  const [, redraw] = useState(0);
  useEffect(() => {
    const fn = () => redraw((n) => n + 1);
    subs.add(fn);
    return () => {
      subs.delete(fn);
    };
  }, []);
  useEffect(() => {
    if (enabled && !data) loadMinecraft();
  }, [enabled]);
  return { data, loading: !data };
}

export function mcPatchBody(id: string) {
  return invoke<{ ok: boolean; body?: string; error?: string }>('mc_patch_body', { id }).catch(() => ({ ok: false, error: '본문을 불러오지 못했어요.' }) as { ok: boolean; body?: string; error?: string });
}
export const mcOpenLink = (id: string) => invoke<string>('mc_open_link', { id }).catch(() => '링크를 열지 못했어요.');
