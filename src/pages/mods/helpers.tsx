// 모드 화면이 같이 쓰는 상수와 작은 부품들
import { formatSize } from '../../lib/format';

import type { Json } from '../../lib/json';
import type { LocalModItem, LocalModRow, ModListResult, ModMeta, ModRow } from '../../lib/modTypes';
export type { Json };

// 상태 이름과 색 종류(ok/warn/muted). 색은 CSS(theme.css 변수)에서 정한다.
export const MOD_STATUS: Record<string, [string, string]> = {
  installed: ['최신', 'ok'],
  missing: ['받아야 함', 'warn'],
  update: ['업데이트 필요', 'warn'],
  changed: ['파일이 달라요', 'warn'],
};
export const MOD_PENDING: Record<string, string> = {
  download: '다음 게임 시작 때 받아요',
  delete: '다음 게임 시작 때 지워요',
  'own-file': '직접 넣은 파일이라 그대로 둬요',
  overwrite: '다음 게임 시작 때 서버 내용으로 덮어써요',
  keep: '내 설정을 그대로 둬요',
};
// 선택 리소스팩·셰이더팩의 종류 이름과 아이콘
export const PACK_KIND: Record<string, [string, string]> = { resourcepack: ['리소스팩', ''], shaderpack: ['셰이더팩', ''] };

export const GLYPH = { check: '', star: '', box: '', warn: '', move: '', trash: '', config: '' };

// 윈도우 아이콘 글꼴의 글자 하나
export function Icon({ glyph }: { glyph: string }) {
  return (
    <span className="icon" aria-hidden="true">
      {glyph}
    </span>
  );
}

// 줄 오른쪽의 파일 상태: 최신이면 청록 ✓ 글자, 아니면 알약
export function StatusEl({ mod }: { mod: Pick<ModRow, 'status'> }) {
  const [label, kind] = MOD_STATUS[mod.status] || ['알 수 없음', 'muted'];
  if (mod.status === 'installed') {
    return (
      <span className="status-ok">
        <Icon glyph={GLYPH.check} />
        {label}
      </span>
    );
  }
  return <span className={`chip ${kind}`}>{label}</span>;
}

// 모드 아이콘 칸: jar에서 읽은 로고가 있으면 그 그림, 없으면 주어진 글꼴 아이콘(자작은 별, 나머지는 상자). className은 'own' 같은 색 종류.
export function ModIconBox({ mod, className, glyph }: { mod: Pick<ModRow, 'icon'>; className: string; glyph: string }) {
  return (
    <div className={`mod-icon ${className}${mod.icon ? ' has-img' : ''}`.trim()}>
      {mod.icon ? <img src={mod.icon} alt="" decoding="async" /> : <Icon glyph={glyph} />}
    </div>
  );
}

// 목록 줄의 모드 이름: 길어서 "…"로 잘려도 마우스를 올리면 전체 이름이 보이게
export function NameEl({ text }: { text: string }) {
  return (
    <div className="mod-name" title={text}>
      {text}
    </div>
  );
}

// 줄 오른쪽의 파일 크기 (작은 회색 글자)
export function SizeEl({ mod }: { mod: Pick<ModRow, 'size'> }) {
  return <span className="mod-size">{mod.size ? formatSize(mod.size) : ''}</span>;
}

// 켜고 끄는 스위치 줄
export function RowSwitch({ checked, label, disabled, onChange }: { checked: boolean; label: string; disabled?: boolean; onChange: (value: boolean) => void }) {
  return (
    <label className="switch">
      <input type="checkbox" role="switch" aria-label={label} checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span className="slider"></span>
    </label>
  );
}

// 검색어가 이름·파일 이름·설명 중 하나에 들어 있으면 보여 준다 (대소문자 무시)
export function modMatches(mod: Partial<Pick<ModRow, 'name' | 'fileName' | 'description' | 'id'>>, query: string) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [mod.name, mod.fileName, mod.description, mod.id].some((text) => text && text.toLowerCase().includes(q));
}

export function relativeTime(at: number) {
  const minutes = Math.floor((Date.now() - at) / 60_000);
  if (minutes < 1) return '방금 전';
  if (minutes < 60) return `${minutes}분 전`;
  return `${Math.floor(minutes / 60)}시간 전`;
}

// 서버 모드로 관리하지 않는 인스턴스인가 (모드를 폴더에서 직접 관리한다)
export const isLocalList = (result: ModListResult | null) => Boolean(result && result.ok && result.unmanaged);

// 폴더의 모드 하나를 목록·상세 칸이 쓰는 모양으로 만든다 (jar 안에서 읽은 이름·설명·제작자·아이콘을 합친다).
export function localMod(item: LocalModItem, meta: Record<string, ModMeta>): LocalModRow {
  const m = meta[item.file] || {};
  return {
    id: `file:${item.file}`,
    fileName: item.file,
    name: m.name || item.file.replace(/\.jar(\.disabled)?$/i, ''),
    version: m.version || '',
    description: m.description || '',
    descriptionFromJar: Boolean(m.description),
    author: m.authors || '',
    license: m.license || '',
    link: m.url || '',
    icon: m.icon || null,
    size: item.size,
    enabled: item.enabled,
    local: true,
  };
}
