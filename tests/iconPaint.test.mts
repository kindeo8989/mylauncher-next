import test from 'node:test';
import assert from 'node:assert/strict';
import { GRID, OUT, SCALE, PALETTE16, cleanColor, emptyGrid, fill, gridToRgba, isBlank, paint, paintLine, rgbaToGrid } from '../src/lib/instances/iconPaint.ts';

const at = (x: number, y: number) => y * GRID + x;

test('크기: 16칸을 8배 해서 128x128', () => {
  assert.equal(GRID * SCALE, 128);
  assert.equal(OUT, 128);
  assert.equal(emptyGrid().length, 256);
  assert.ok(isBlank(emptyGrid()));
});

test('기본 16색은 모두 #rrggbb이고 서로 다르다', () => {
  assert.equal(PALETTE16.length, 16);
  assert.ok(PALETTE16.every((c) => cleanColor(c) === c));
  assert.equal(new Set(PALETTE16).size, 16);
});

test('색은 #rrggbb만 받는다 (대문자는 소문자로)', () => {
  assert.equal(cleanColor('#AABBCC'), '#aabbcc');
  for (const v of ['red', '#fff', '#12345g', '', null, undefined, 5, '#1234567', 'rgb(0,0,0)']) assert.equal(cleanColor(v), null);
});

test('칠하기·지우개, 범위 밖은 그대로', () => {
  const g = paint(emptyGrid(), at(3, 4), '#ff0000');
  assert.equal(g[at(3, 4)], '#ff0000');
  assert.equal(paint(g, at(3, 4), null)[at(3, 4)], null);
  assert.equal(paint(g, -1, '#00ff00'), g);
  assert.equal(paint(g, 256, '#00ff00'), g);
  assert.equal(paint(g, 1.5, '#00ff00'), g);
  assert.equal(paint(g, at(3, 4), '#ff0000'), g); // 같은 색이면 새로 만들지 않는다
});

test('선 긋기: 가로·세로·대각선이 끊기지 않는다', () => {
  const h = paintLine(emptyGrid(), at(0, 2), at(15, 2), '#000000');
  assert.equal(h.filter(Boolean).length, 16);
  const d = paintLine(emptyGrid(), at(0, 0), at(15, 15), '#000000');
  for (let i = 0; i < 16; i += 1) assert.equal(d[at(i, i)], '#000000');
  const back = paintLine(emptyGrid(), at(10, 3), at(2, 9), '#000000');
  assert.ok(back[at(10, 3)] && back[at(2, 9)]);
  // 이웃한 점끼리 이어져 있다: 8방향 이웃이 하나 이상
  const cells = back.map((c, i) => (c ? i : -1)).filter((i) => i >= 0);
  for (const i of cells) assert.ok(cells.some((j) => j !== i && Math.abs((j % GRID) - (i % GRID)) <= 1 && Math.abs(Math.floor(j / GRID) - Math.floor(i / GRID)) <= 1), String(i));
  assert.equal(paintLine(emptyGrid(), -1, 5, '#000000').every((c) => c === null), true);
});

test('채우기: 이어진 같은 색만 바꾸고, 벽(다른 색)을 넘지 않는다', () => {
  let g = emptyGrid();
  for (let y = 0; y < GRID; y += 1) g = paint(g, at(8, y), '#111111'); // 세로 벽
  const filled = fill(g, at(0, 0), '#ff0000');
  assert.equal(filled[at(7, 15)], '#ff0000');
  assert.equal(filled[at(8, 5)], '#111111');
  assert.equal(filled[at(9, 0)], null); // 벽 건너편은 그대로
  assert.equal(filled.filter((c) => c === '#ff0000').length, 8 * 16);
  assert.equal(fill(g, at(8, 3), '#111111'), g); // 같은 색이면 그대로
  assert.equal(fill(g, 999, '#ff0000'), g);
  // 지우개로 채우기(투명으로)
  const cleared = fill(filled, at(0, 0), null);
  assert.equal(cleared[at(0, 0)], null);
});

test('128x128로 키울 때 이웃 칸 색 그대로 (흐려지지 않는다), 투명 칸은 알파 0', () => {
  let g = emptyGrid();
  g = paint(g, at(1, 0), '#336699');
  const px = gridToRgba(g);
  assert.equal(px.length, 128 * 128 * 4);
  const get = (x: number, y: number) => [...px.slice((y * OUT + x) * 4, (y * OUT + x) * 4 + 4)];
  for (const [x, y] of [[8, 0], [15, 7], [8, 7], [15, 0]]) assert.deepEqual(get(x, y), [0x33, 0x66, 0x99, 255]); // 칸 안은 모두 같은 색
  assert.deepEqual(get(7, 0), [0, 0, 0, 0]); // 왼쪽 칸은 투명
  assert.deepEqual(get(16, 0), [0, 0, 0, 0]); // 오른쪽 칸도
  // 이상한 칸 값은 투명으로 본다
  const bad = emptyGrid();
  bad[0] = 'red' as unknown as string;
  assert.deepEqual([...gridToRgba(bad).slice(0, 4)], [0, 0, 0, 0]);
});

test('16x16 RGBA를 칸으로: 반투명은 투명, 모자란 데이터는 빈 그림', () => {
  const data = new Uint8ClampedArray(16 * 16 * 4);
  data.set([255, 128, 0, 255], 0);
  data.set([10, 10, 10, 127], 4);
  const g = rgbaToGrid(data);
  assert.equal(g[0], '#ff8000');
  assert.equal(g[1], null);
  assert.ok(isBlank(rgbaToGrid(new Uint8ClampedArray(10))));
});

test('왕복: 칸 → 128px → 16px로 줄여 읽으면 같은 그림 (모서리 샘플)', () => {
  let g = emptyGrid();
  g = paint(g, at(5, 5), '#abcdef');
  g = paint(g, at(0, 15), '#010203');
  const big = gridToRgba(g);
  const small = new Uint8ClampedArray(16 * 16 * 4);
  for (let y = 0; y < 16; y += 1) for (let x = 0; x < 16; x += 1) small.set(big.slice(((y * 8 + 4) * OUT + x * 8 + 4) * 4, ((y * 8 + 4) * OUT + x * 8 + 4) * 4 + 4), (y * 16 + x) * 4);
  assert.deepEqual(rgbaToGrid(small), g);
});
