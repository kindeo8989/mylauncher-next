import test from 'node:test';
import assert from 'node:assert/strict';
import { pickAccent, skinBodyPixels } from '../src/lib/settings/accentFromImage.ts';

// 64 x height 투명한 스킨 그림에 칸(x,y,w,h)을 한 색으로 칠한다
function blank(height: number) {
  return new Uint8ClampedArray(64 * height * 4);
}
function paint(data: Uint8ClampedArray, x: number, y: number, w: number, h: number, rgba: [number, number, number, number]) {
  for (let dy = 0; dy < h; dy += 1) for (let dx = 0; dx < w; dx += 1) data.set(rgba, ((y + dy) * 64 + x + dx) * 4);
}
const hue = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (h * 60 + 360) % 360;
};

test('몸통·팔 칸만 모은다 (보통 팔: 96 + 48 + 48 = 192칸)', () => {
  const data = blank(64);
  paint(data, 0, 0, 64, 64, [255, 0, 0, 255]);
  assert.equal(skinBodyPixels(data, 64, false).length, 192 * 4);
  assert.equal(skinBodyPixels(data, 64, true).length, (96 + 36 + 36) * 4); // 가는 팔은 3칸 너비
});

test('얼굴·다리 칸은 보지 않는다: 얼굴·다리만 칠한 스킨은 색이 없다', () => {
  const data = blank(64);
  paint(data, 8, 8, 8, 8, [255, 0, 0, 255]); // 얼굴
  paint(data, 4, 20, 4, 12, [255, 0, 0, 255]); // 오른다리
  paint(data, 20, 52, 4, 12, [255, 0, 0, 255]); // 왼다리
  paint(data, 40, 8, 8, 8, [255, 0, 0, 255]); // 모자
  assert.equal(pickAccent(skinBodyPixels(data, 64, false)), null); // 몸·팔이 투명이라 쓸 픽셀이 없다
});

test('투명한 몸통·팔은 무시되고, 칠해진 칸의 색이 나온다', () => {
  const data = blank(64);
  paint(data, 20, 20, 8, 12, [0, 120, 255, 255]); // 파란 몸통
  const hex = pickAccent(skinBodyPixels(data, 64, false));
  assert.ok(hex && hue(hex) > 190 && hue(hex) < 240, String(hex));
});

test('회색 스킨은 색이 없다 → null (런처는 횃불로 돌아간다)', () => {
  const data = blank(64);
  paint(data, 20, 20, 8, 12, [128, 128, 128, 255]);
  paint(data, 44, 20, 4, 12, [90, 90, 90, 255]);
  paint(data, 36, 52, 4, 12, [200, 200, 200, 255]);
  assert.equal(pickAccent(skinBodyPixels(data, 64, false)), null);
});

test('위층(윗옷)이 불투명하면 위층 색이 이기고, 투명하면 아래층', () => {
  const data = blank(64);
  paint(data, 20, 20, 8, 12, [255, 0, 0, 255]); // 빨간 몸통
  paint(data, 20, 36, 8, 12, [0, 200, 0, 255]); // 초록 윗옷이 덮는다
  const over = skinBodyPixels(data, 64, false);
  assert.deepEqual(over.slice(0, 4), [0, 200, 0, 255]);
  paint(data, 20, 36, 8, 12, [0, 200, 0, 0]); // 윗옷이 투명
  assert.deepEqual(skinBodyPixels(data, 64, false).slice(0, 4), [255, 0, 0, 255]);
});

test('옛 형식(64x32): 위층 없이 아래층만, 왼팔은 오른팔을 쓴다', () => {
  const data = blank(32);
  paint(data, 20, 20, 8, 12, [255, 128, 0, 255]);
  paint(data, 44, 20, 4, 12, [255, 128, 0, 255]);
  const px = skinBodyPixels(data, 32, false);
  assert.equal(px.length, 192 * 4);
  assert.ok(px.every((v, i) => i % 4 === 3 ? v === 255 : true)); // 팔 두 개 모두 칠해진 칸
  const hex = pickAccent(px);
  assert.ok(hex && hue(hex) > 15 && hue(hex) < 45, String(hex));
});

test('이상한 크기·모자란 데이터는 빈 배열', () => {
  assert.deepEqual(skinBodyPixels(new Uint8ClampedArray(64 * 64 * 4), 48, false), []);
  assert.deepEqual(skinBodyPixels(new Uint8ClampedArray(10), 64, false), []);
  assert.deepEqual(skinBodyPixels([], 32, true), []);
});
