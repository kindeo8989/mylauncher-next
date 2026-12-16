import test from 'node:test';
import assert from 'node:assert/strict';
import { pickAccent } from '../src/lib/settings/accentFromImage.ts';

// 같은 색 픽셀 n개짜리 RGBA 배열
const fill = (r: number, g: number, b: number, n = 100, a = 255) => Array.from({ length: n }, () => [r, g, b, a]).flat();
const hue = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return { r, g, b };
};

test('빨강이 많은 그림은 빨강 계열을 뽑는다', () => {
  const c = pickAccent([...fill(200, 30, 30, 80), ...fill(40, 40, 200, 20)]);
  assert.ok(c);
  const { r, g, b } = hue(c!);
  assert.ok(r > g * 2 && r > b * 2, c!);
});

test('회색·검정·흰색뿐인 그림은 색이 없다(null)', () => {
  assert.equal(pickAccent([...fill(128, 128, 128, 50), ...fill(0, 0, 0, 30), ...fill(255, 255, 255, 20)]), null);
});

test('색이 거의 없는 그림(쓸 만한 픽셀 2% 미만)도 null', () => {
  assert.equal(pickAccent([...fill(128, 128, 128, 990), ...fill(200, 30, 30, 10)]), null);
});

test('너무 어둡거나 너무 밝은 색은 무시하고, 선명한 쪽을 고른다', () => {
  const c = pickAccent([...fill(10, 0, 0, 500), ...fill(255, 250, 250, 300), ...fill(30, 160, 60, 40)]);
  assert.ok(c);
  const { r, g, b } = hue(c!);
  assert.ok(g > r && g > b, c!);
});

test('투명한 픽셀과 빈 배열은 무시한다', () => {
  assert.equal(pickAccent([]), null);
  assert.equal(pickAccent(fill(200, 30, 30, 100, 0)), null);
});

test('색상 경계에 걸친 색도 한 색으로 모인다', () => {
  // 주황 두 가지가 서로 이웃 구간에 걸쳐도 결과는 주황 계열
  const c = pickAccent([...fill(224, 120, 40, 50), ...fill(224, 140, 40, 50)]);
  assert.ok(c);
  const { r, g, b } = hue(c!);
  assert.ok(r > 200 && g > 100 && g < 160 && b < 60, c!);
});

test('결과는 #rrggbb 모양', () => {
  assert.match(pickAccent(fill(10, 200, 120, 30))!, /^#[0-9a-f]{6}$/);
});
