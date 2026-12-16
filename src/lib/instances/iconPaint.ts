// 아이콘 그림판의 계산 (순수 함수만: 시험은 tests/iconPaint.test.mts). 16x16 칸에 칠하고, 저장할 때 128x128(8배)로 키운다.
// 칸 하나는 '#rrggbb' 또는 null(투명). 칸 번호는 y * 16 + x. 화면 쪽 그림판: pages/instances/dialogs/IconPainterDialog.tsx
// (그림판 색은 "내용물"이라 JS 상수로 두고, 화면 꾸밈 색은 건드리지 않는다)

export const GRID = 16; // 그림판 한 변의 칸 수
export const SCALE = 8; // 저장할 때 키우는 배수 (16 x 8 = 128)
export const OUT = GRID * SCALE;
export type Cell = string | null;
export type Grid = Cell[];

// 기본 16색 (직접 고르는 색은 따로)
export const PALETTE16 = ['#1a1a1a', '#5b5b5b', '#9b9b9b', '#ffffff', '#a8282e', '#e5533d', '#f0902f', '#f2d24a', '#7bc24a', '#2f8f4e', '#3fb8b0', '#4a90e2', '#2f4fa8', '#7a4fc2', '#d96ab0', '#8a5a3a'];

export const emptyGrid = (): Grid => Array.from({ length: GRID * GRID }, () => null);

// '#rrggbb'(대소문자 무관)만 소문자로 받고, 나머지는 null
export function cleanColor(v: unknown): string | null {
  return typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v) ? v.toLowerCase() : null;
}

const inside = (i: number) => Number.isInteger(i) && i >= 0 && i < GRID * GRID;

// 한 칸 칠하기(color가 null이면 지우개). 범위 밖이면 그대로
export function paint(grid: Grid, i: number, color: Cell): Grid {
  if (!inside(i) || grid[i] === color) return grid;
  const next = grid.slice();
  next[i] = color;
  return next;
}

// 두 칸 사이를 이어서 칠한다 (빨리 끌어도 끊기지 않게). 브레젠험 선
export function paintLine(grid: Grid, from: number, to: number, color: Cell): Grid {
  if (!inside(from) || !inside(to)) return grid;
  let x0 = from % GRID;
  let y0 = Math.floor(from / GRID);
  const x1 = to % GRID;
  const y1 = Math.floor(to / GRID);
  const dx = Math.abs(x1 - x0);
  const dy = -Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1;
  const sy = y0 < y1 ? 1 : -1;
  let err = dx + dy;
  let out = grid;
  for (;;) {
    out = paint(out, y0 * GRID + x0, color);
    if (x0 === x1 && y0 === y1) break;
    const e2 = 2 * err;
    if (e2 >= dy) {
      err += dy;
      x0 += sx;
    }
    if (e2 <= dx) {
      err += dx;
      y0 += sy;
    }
  }
  return out;
}

// 채우기: 누른 칸과 같은 색으로 이어진 칸(상하좌우)을 모두 color로. 같은 색이면 그대로
export function fill(grid: Grid, i: number, color: Cell): Grid {
  if (!inside(i)) return grid;
  const target = grid[i];
  if (target === color) return grid;
  const next = grid.slice();
  const stack = [i];
  while (stack.length) {
    const c = stack.pop()!;
    if (next[c] !== target) continue;
    next[c] = color;
    const x = c % GRID;
    if (x > 0) stack.push(c - 1);
    if (x < GRID - 1) stack.push(c + 1);
    if (c >= GRID) stack.push(c - GRID);
    if (c < GRID * (GRID - 1)) stack.push(c + GRID);
  }
  return next;
}

// 칸 → 128x128 RGBA (이웃 칸 색 그대로 8배, 흐려지지 않는다)
export function gridToRgba(grid: Grid): Uint8ClampedArray<ArrayBuffer> {
  const out = new Uint8ClampedArray(OUT * OUT * 4);
  for (let y = 0; y < OUT; y += 1) {
    for (let x = 0; x < OUT; x += 1) {
      const c = cleanColor(grid[Math.floor(y / SCALE) * GRID + Math.floor(x / SCALE)]);
      if (!c) continue; // 투명
      const o = (y * OUT + x) * 4;
      out[o] = parseInt(c.slice(1, 3), 16);
      out[o + 1] = parseInt(c.slice(3, 5), 16);
      out[o + 2] = parseInt(c.slice(5, 7), 16);
      out[o + 3] = 255;
    }
  }
  return out;
}

const hex2 = (v: number) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0');

// 16x16 RGBA(기존 아이콘을 16x16으로 줄인 것) → 칸. 반투명(알파 128 미만)은 투명, 나머지는 불투명 색. 크기가 안 맞으면 빈 그림
export function rgbaToGrid(data: ArrayLike<number>): Grid {
  if (data.length < GRID * GRID * 4) return emptyGrid();
  return Array.from({ length: GRID * GRID }, (_, i) => (data[i * 4 + 3] < 128 ? null : `#${hex2(data[i * 4])}${hex2(data[i * 4 + 1])}${hex2(data[i * 4 + 2])}`));
}

// 칠한 칸이 하나도 없으면 true (빈 그림은 저장하지 않는다)
export const isBlank = (grid: Grid) => grid.every((c) => c === null);
