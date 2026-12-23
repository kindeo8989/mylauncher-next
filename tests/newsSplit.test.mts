import test from 'node:test';
import assert from 'node:assert/strict';
import { splitNews, type Placed } from '../src/lib/news/newsSplit.ts';

const text = (key: string): Placed => ({ key, own: true });
const photo = (key: string, own = false): Placed => ({ key, own, image: `${key}.webp` });
const keys = (l: Placed[]) => l.map((c) => c.key);

test('소식 전체: 같은 소식은 한 곳에만 있고 어느 것도 사라지지 않는다', () => {
  const cards = [text('런처1'), photo('공지사진', true), text('공지1'), photo('mc1'), text('런처2'), photo('mc2'), text('공지2'), text('런처3'), { key: 'mc글만' } as Placed];
  for (const side of [3, 4]) {
    const r = splitNews([cards[1], cards[3]], cards, side);
    assert.deepEqual(keys(r.hero), ['공지사진', 'mc1']);
    assert.equal(r.side.length, side);
    assert.deepEqual(keys(r.grid), ['mc2', 'mc글만']); // 사진이 없는 마인크래프트 소식은 카드로 (오른쪽은 우리 소식만)
    assert.deepEqual([...keys(r.hero), ...keys(r.side), ...keys(r.grid), ...keys(r.rest)].sort(), keys(cards).sort());
  }
  assert.deepEqual(keys(splitNews([cards[1]], cards, 4).rest), ['런처3']);
});

test('사진 소식이 하나도 없으면 가장 새 글 소식이 배너로 가고 오른쪽에서는 빠진다. 0개면 모두 빈다', () => {
  const r = splitNews([], [text('a'), text('b')], 4);
  assert.deepEqual([keys(r.hero), keys(r.side), r.grid.length, r.rest.length], [['a'], ['b'], 0, 0]);
  assert.deepEqual(splitNews([], [text('a')], 4), { hero: [text('a')], side: [], grid: [], rest: [] });
  assert.deepEqual(splitNews([], [], 4), { hero: [], side: [], grid: [], rest: [] });
});
