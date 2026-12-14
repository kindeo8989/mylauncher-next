import { type ReactNode } from 'react';
import { newsDate } from '../../lib/news/newsFeed';
import { type PackVersion } from '../instances/types';

export type DetailTab = 'intro' | 'contents' | 'changes' | 'shots' | 'versions';

// 인스턴스에 넣을 때: 어느 인스턴스의 어떤 종류인지, 지금 상태, 받기
export interface ContentTarget {
  id: string;
  kind: string;
  name: string;
  mc: string;
  fit: string; // "마인크래프트 1.20.1 · Forge"
  have: boolean;
  state: string; // '받는 중…' · '기다리는 중' · ''
  install: (versionId?: string) => Promise<unknown>;
  problem: ReactNode;
  page?: string; // 이 화면이 속한 화면 이름 (기본 instances. 서버 화면은 servers)
}

export interface Shot {
  url: string;
  thumb: string;
  title?: string | null;
  text?: string | null;
}
export interface Detail {
  ok: boolean;
  error?: string;
  body: string;
  format: 'md' | 'html';
  gallery: Shot[];
  banner?: string | null;
  page: string | null;
  links?: { name: string; url: string }[]; // ⋯ 메뉴의 [링크] 칸: 위키·이슈·소스 코드·디스코드 중 있는 것
  created?: string | null;
  updated?: string | null;
  tags?: string[];
  mc?: string[]; // 지원하는 마인크래프트 버전 (Modrinth game_versions, CurseForge 최신 파일 목록. FTB는 없다)
  loaders?: string[];
}
export interface Item {
  kind: string;
  file: string;
  name: string | null;
  author: string | null;
  icon: string | null;
  text: string | null;
  url: string | null;
  bundled?: boolean; // 모드팩 파일 안에 직접 든 것
}
export interface Log {
  ok: boolean;
  error?: string;
  text?: string;
  format?: 'md' | 'html';
}

export const TABS: { id: DetailTab; label: string }[] = [
  { id: 'intro', label: '소개' },
  { id: 'contents', label: '들어 있는 것' },
  { id: 'changes', label: '바뀐 점' },
  { id: 'shots', label: '스크린샷' },
  { id: 'versions', label: '버전' },
];
export const KINDS: { id: string; label: string }[] = [
  { id: 'mods', label: '모드' },
  { id: 'resourcepacks', label: '리소스 팩' },
  { id: 'shaderpacks', label: '셰이더 팩' },
  { id: 'datapacks', label: '데이터 팩' },
  { id: 'worlds', label: '월드' },
];
export const SHOW = 60; // 버전 표에 처음 보이는 수
export const PAGE = 50; // 버전 칸의 한 쪽 (Rust packs::VERSION_PAGE와 같다)
export type VersionPage = { ok: boolean; error?: string; versions?: PackVersion[]; total?: number };


// 버전 칸의 정렬·거르기
export type VerSort = 'name' | 'date' | 'downloads' | 'type';
export const TYPE_RANK: Record<string, number> = { release: 0, beta: 1, alpha: 2 };
export const nums = (v: string) => v.split(/\D+/).filter(Boolean).map(Number);
// 마인크래프트 버전: 새것부터 (26.3 > 1.21.11 > 1.21.1)
export const mcDesc = (a: string, b: string) => {
  const x = nums(a);
  const y = nums(b);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? -1) !== (y[i] ?? -1)) return (y[i] ?? -1) - (x[i] ?? -1);
  return b.localeCompare(a);
};
// 날짜 글자(ISO) 또는 초 단위 시각(FTB)
export const day = (when?: string | number | null) => (!when ? '' : newsDate((typeof when === 'number' ? new Date(when * 1000).toISOString() : when).slice(0, 10)));
export const versionName = (v: PackVersion) => (v.number || v.name).replace(/\.zip$/i, '');
