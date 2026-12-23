// 소식 화면의 "전체": 어떤 소식을 어디에 둘지 (import 없이 유지: 시험이 직접 읽는다). NewsPage.tsx가 쓴다.
export interface Placed {
  key: string;
  image?: string | null;
  own?: boolean; // 공지·런처·RPG 소식 (마인크래프트 공식 소식이 아니다)
}

// 배너(사진 있는 것) · 배너 오른쪽(글만 있는 우리 소식, side개까지) · 카드(나머지 사진 소식과 마인크래프트 소식) · 아래 목록(오른쪽에 못 들어간 글 소식).
// 같은 소식은 한 곳에만 있고, 어느 것도 사라지지 않는다. slides가 비면 가장 새 글 소식이 배너로 간다(그림은 화면이 기본 그림을 쓴다).
export function splitNews<T extends Placed>(slides: T[], cards: T[], side: number): { hero: T[]; side: T[]; grid: T[]; rest: T[] } {
  const isText = (c: T) => Boolean(c.own) && !c.image;
  const lone = slides.length ? undefined : cards.find(isText);
  const hero = slides.length ? slides : lone ? [lone] : [];
  const used = new Set(hero.map((c) => c.key));
  const left = cards.filter((c) => !used.has(c.key));
  const texts = left.filter(isText);
  return { hero, side: texts.slice(0, side), grid: left.filter((c) => !isText(c)), rest: texts.slice(side) };
}
