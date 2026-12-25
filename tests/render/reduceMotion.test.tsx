// 움직임 줄이기: 윈도우 설정(@media)과 런처 설정(.reduce-motion)이 같은 모습이어야 한다.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const dir = 'src/styles/css';
const css = (readdirSync(dir, { recursive: true }) as string[])
  .filter((f) => f.endsWith('.css'))
  .map((f) => readFileSync(join(dir, f), 'utf8').replace(/\/\*[\s\S]*?\*\//g, ''))
  .join('\n');

// 가장 안쪽 규칙들을 [고르는 글, 속성, 윈도우 설정용인지]로 뽑는다
const rules: { sel: string[]; body: string; media: boolean }[] = [];
const at = '@media (prefers-reduced-motion: reduce) {';
let media = '';
let rest = '';
for (let i = 0; i < css.length; ) {
  const j = css.indexOf(at, i);
  if (j < 0) {
    rest += css.slice(i);
    break;
  }
  rest += css.slice(i, j);
  let k = j + at.length;
  for (let depth = 1; depth; k++) depth += css[k] === '{' ? 1 : css[k] === '}' ? -1 : 0;
  media += css.slice(j + at.length, k - 1);
  i = k;
}
const take = (text: string, isMedia: boolean) => {
  for (const m of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) rules.push({ sel: m[1].split(',').map((s) => s.trim()), body: m[2], media: isMedia });
};
take(media, true);
take(rest, false);
const bodies = (sel: string, isMedia: boolean) => {
  const want = isMedia ? sel : `.reduce-motion ${sel}`;
  return rules.filter((r) => r.media === isMedia && r.sel.includes(want)).map((r) => r.body).join('');
};

for (const isMedia of [true, false]) {
  const where = isMedia ? '윈도우 설정' : '런처 설정';
  test(`${where}: 끝을 모르는 막대는 가득 차고 흐리다 (30%에서 멈춘 것처럼 보이지 않게)`, () => {
    for (const sel of ['.task-bar.unknown i', '.ct-bar::after', '.inst-progress-bar.unknown .inst-progress-fill', '.splash-bar-fill']) {
      const b = bodies(sel, isMedia);
      assert.match(b, /width: 100%/, sel);
      assert.match(b, /animation: none/, sel);
      assert.match(b, /opacity: 0\.[45]/, sel);
    }
  });
  test(`${where}: display로 사라지는 창은 모두 닫힐 때도 흐려지고, 홈 배경은 덮일 때까지 남는다`, () => {
    const fading = [...rest.matchAll(/([^{}]+)\{([^{}]*display var\([^{}]*allow-discrete[^{}]*)\}/g)].map((m) => m[1].trim());
    assert.ok(fading.length >= 5, String(fading));
    for (const sel of fading) {
      assert.match(bodies(sel, isMedia), /transition-property: [^;]*display/, sel);
      assert.match(bodies(sel, isMedia), /transition-behavior: allow-discrete !important/, sel);
    }
    assert.match(bodies('.hm-layer', isMedia), /transition-property: opacity, visibility/);
  });
}

test('화면을 부드럽게 굴리는 곳은 모두 움직임 줄이기를 본다', () => {
  const files = (readdirSync('src', { recursive: true }) as string[]).filter((f) => /\.tsx?$/.test(f));
  for (const f of files) {
    for (const line of readFileSync(join('src', f), 'utf8').split('\n')) {
      if (/behavior:.*'smooth'/.test(line)) assert.match(line, /reduced/, `${f}: ${line.trim()}`);
    }
  }
});
