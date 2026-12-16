// 홈에 어떤 배경을 보일지 정한다. 순서: 인스턴스 배경 > 시간대 배경 > 전체 배경 > 지금 방식(null: RPG는 HeroSlides, 나머지는 usePhoto).
// 지워졌거나 목록에 없는 id는 건너뛴다. (시험: tests/background.test.mts — 그래서 이 파일은 아무것도 import하지 않는다)

// Rust home/background.rs가 보내는 모양
export interface BgItem {
  id: string;
  name: string;
  kind: 'image' | 'video';
  ext: string;
  size: number;
  source: 'file' | 'wallpaper-engine';
  weId?: string;
  added: string;
  url: string;
  poster: string | null; // 멈춘 그림 (동영상·gif)
  width?: number; // 동영상만
  height?: number;
}

// 순서: 인스턴스 > 시간대(켜져 있을 때) > 전체
export function pickBackground<T extends { id: string }>(items: T[], instanceBg: string | null | undefined, globalBg: string | null | undefined, timeBg?: string | null): T | null {
  return items.find((i) => i.id === instanceBg) ?? items.find((i) => i.id === timeBg) ?? items.find((i) => i.id === globalBg) ?? null;
}

// 움직이는 파일: 멈춘 그림(poster)이 따로 필요하다
export const isMoving = (i: { kind: string; ext: string }) => i.kind === 'video' || i.ext === 'gif';

// QHD(2560×1440)보다 큰 동영상은 그래픽 카드를 눈에 띄게 더 쓴다
export const isHeavy = (i: { kind: string; width?: number; height?: number }) => i.kind === 'video' && (i.width ?? 0) * (i.height ?? 0) > 2560 * 1440;
