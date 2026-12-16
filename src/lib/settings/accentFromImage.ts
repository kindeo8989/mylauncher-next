// 배경 그림에서 포인트 색 하나를 뽑는다 (설정 › 화면 › 포인트 색 › "배경에서 뽑기").
// 그림을 작은 캔버스에 그려 픽셀을 읽고, 너무 어둡거나 밝거나 회색인 픽셀은 빼고, 색상별로 묶어 가장 눈에 띄는 색을 고른다.
// 읽기 쉽게 밝기를 고치는 일은 public/theme.js의 deriveAccent가 한다. 여기서는 색만 뽑는다.
// 내 스킨에서 뽑는 것도 여기 있다(skinBodyPixels·accentFromSkin): 몸통·팔 칸만 모아 같은 pickAccent로 색을 고른다.
// (시험: tests/accentFromImage.test.mts·accentFromSkin.test.mts — 그래서 이 파일은 순수 계산과 그림 읽기만 두고 아무것도 import하지 않는다)

const SIZE = 64; // 캔버스 한 변 (64×64 = 4096픽셀이면 충분하다)
const BINS = 24; // 색상 구간 수 (15°씩)
const MIN_SHARE = 0.02; // 쓸 만한 색 픽셀이 이보다 적으면 "색이 없는 그림"으로 본다 (회색·흑백 그림)

function toHsl(r: number, g: number, b: number): [number, number, number] {
  const rr = r / 255;
  const gg = g / 255;
  const bb = b / 255;
  const max = Math.max(rr, gg, bb);
  const min = Math.min(rr, gg, bb);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return [0, 0, l];
  const s = d / (1 - Math.abs(2 * l - 1));
  let h: number;
  if (max === rr) h = ((gg - bb) / d) % 6;
  else if (max === gg) h = (bb - rr) / d + 2;
  else h = (rr - gg) / d + 4;
  return [(h * 60 + 360) % 360, s, l];
}

const hex2 = (v: number) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0');

// RGBA 픽셀 배열(캔버스 getImageData().data)에서 포인트 색(#rrggbb)을 뽑는다. 색이 없는 그림이면 null.
export function pickAccent(data: ArrayLike<number>): string | null {
  const weight = new Float64Array(BINS);
  const sum = new Float64Array(BINS * 3);
  let counted = 0;
  let good = 0;
  for (let i = 0; i + 3 < data.length; i += 4) {
    if (data[i + 3] < 128) continue; // 투명한 곳
    counted += 1;
    const [h, s, l] = toHsl(data[i], data[i + 1], data[i + 2]);
    if (s < 0.25 || l < 0.15 || l > 0.85) continue; // 회색·너무 어두움·너무 밝음
    good += 1;
    const w = s * (1 - Math.abs(2 * l - 1)); // 선명하고 중간 밝기일수록 무겁다
    const bin = Math.min(BINS - 1, Math.floor(h / (360 / BINS)));
    weight[bin] += w;
    sum[bin * 3] += data[i] * w;
    sum[bin * 3 + 1] += data[i + 1] * w;
    sum[bin * 3 + 2] += data[i + 2] * w;
  }
  if (counted === 0 || good / counted < MIN_SHARE) return null;
  // 이웃 구간까지 더해서(경계에 걸친 색이 갈라지지 않게) 가장 무거운 곳
  let best = -1;
  let bestW = 0;
  for (let b = 0; b < BINS; b += 1) {
    const w = weight[b] + (weight[(b + 1) % BINS] + weight[(b + BINS - 1) % BINS]) * 0.5;
    if (w > bestW) {
      best = b;
      bestW = w;
    }
  }
  if (best < 0 || weight[best] === 0) return null;
  return `#${hex2(sum[best * 3] / weight[best])}${hex2(sum[best * 3 + 1] / weight[best])}${hex2(sum[best * 3 + 2] / weight[best])}`;
}

// 그림 주소(사진·멈춘 그림)를 읽어 포인트 색을 뽑는다. 못 읽으면 null.
export function accentFromUrl(url: string): Promise<string | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      try {
        const canvas = document.createElement('canvas');
        canvas.width = SIZE;
        canvas.height = SIZE;
        const ctx = canvas.getContext('2d', { willReadFrequently: true });
        if (!ctx) return resolve(null);
        ctx.drawImage(img, 0, 0, SIZE, SIZE);
        resolve(pickAccent(ctx.getImageData(0, 0, SIZE, SIZE).data));
      } catch {
        resolve(null); // 다른 곳의 그림이라 읽을 수 없을 때
      }
    };
    img.onerror = () => resolve(null);
    img.src = url;
  });
}

// ---- 내 스킨에서 뽑기 (설정 › 화면 › 포인트 색 › "스킨에서") ----
// 얼굴·머리·다리·투명한 칸은 빼고, 몸통과 두 팔(옷·소매 위층 포함)의 정면 그림만 본다.
// 스킨 그림 한 칸 (x, y, 너비, 높이). 64x64 새 형식 기준
type Box = [number, number, number, number];

// RGBA 픽셀 배열(너비 64, 높이 height)에서 몸통·팔 픽셀만 모아 RGBA 배열로 돌려준다.
// 새 형식(64x64)은 아래층 위에 위층(윗옷·소매)이 불투명하게 있으면 위층 색을 쓴다. 옛 형식(64x32)은 아래층뿐이고 왼팔이 따로 없어 오른팔을 쓴다.
// slim은 팔이 3칸인 가는 팔이다. 그림 크기가 이상하면(데이터가 모자라면) 빈 배열.
export function skinBodyPixels(data: ArrayLike<number>, height: number, slim: boolean): number[] {
  if ((height !== 32 && height !== 64) || data.length < 64 * height * 4) return [];
  const legacy = height === 32;
  const arm = slim ? 3 : 4;
  // [아래층 칸, 위층 칸 또는 null]
  const parts: [Box, Box | null][] = [
    [[20, 20, 8, 12], legacy ? null : [20, 36, 8, 12]], // 몸통
    [[44, 20, arm, 12], legacy ? null : [44, 36, arm, 12]], // 오른팔
    [legacy ? [44, 20, arm, 12] : [36, 52, arm, 12], legacy ? null : [52, 52, arm, 12]], // 왼팔
  ];
  const out: number[] = [];
  const at = (x: number, y: number) => (y * 64 + x) * 4;
  for (const [base, over] of parts) {
    for (let dy = 0; dy < base[3]; dy += 1) {
      for (let dx = 0; dx < base[2]; dx += 1) {
        const b = at(base[0] + dx, base[1] + dy);
        const o = over ? at(over[0] + dx, over[1] + dy) : -1;
        const from = o >= 0 && data[o + 3] >= 128 ? o : b; // 위층이 비어 있으면(투명) 아래층
        out.push(data[from], data[from + 1], data[from + 2], data[from + 3]);
      }
    }
  }
  return out;
}

// 스킨 그림(PNG)에서 포인트 색을 뽑는다. 색이 없는 스킨(회색·흑백)이거나 못 읽으면 null.
export function accentFromSkin(img: HTMLImageElement, slim: boolean): string | null {
  try {
    const h = img.naturalHeight || img.height;
    if (img.naturalWidth !== 64 || (h !== 64 && h !== 32)) return null;
    const canvas = document.createElement('canvas');
    canvas.width = 64;
    canvas.height = h;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0);
    return pickAccent(skinBodyPixels(ctx.getImageData(0, 0, 64, h).data, h, slim));
  } catch {
    return null;
  }
}
