// 홈 배경·사진이 바뀔 때: 새것이 준비될 때까지 옛것을 두고, 흐려지는 중에 또 바꿔도 하던 것을 갈아 끼우지 않는다.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { act, cleanup, render } from '@testing-library/react';
import type { BgItem } from '../../src/lib/settings/background';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
g.CustomEvent = w.CustomEvent;
g.localStorage = window.localStorage;
const M = (w.HTMLMediaElement as { prototype: HTMLMediaElement }).prototype;
M.play = async () => {};
M.pause = M.load = () => {};
Object.defineProperty((w.HTMLVideoElement as { prototype: object }).prototype, 'videoWidth', { get: () => 640 });

const m = {} as { PhotoFade: typeof import('../../src/components/PhotoFade').default; Backdrop: typeof import('../../src/components/HomeBackdrop').default };
before(async () => {
  m.PhotoFade = (await import('../../src/components/PhotoFade')).default;
  m.Backdrop = (await import('../../src/components/HomeBackdrop')).default;
});
afterEach(cleanup);
const fire = (el: Element, ...types: string[]) => act(() => void types.forEach((t) => el.dispatchEvent(new window.Event(t, { bubbles: t.toLowerCase().includes('end') }))));
const wait = (ms: number) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
const all = (q: string) => [...document.querySelectorAll<HTMLElement>(q)];

test('사진: 빠르게 두 번 바꿔도 흐려지던 사진이 그대로 남고, 새 사진이 다 덮으면 치운다', () => {
  const r = render(<m.PhotoFade src="a.jpg" />);
  r.rerender(<m.PhotoFade src="b.jpg" />);
  const b = all('img')[1];
  assert.match(b.className, /swap/);
  r.rerender(<m.PhotoFade src="c.jpg" />);
  assert.deepEqual(all('img').map((i) => i.getAttribute('src')), ['a.jpg', 'b.jpg', 'c.jpg']);
  assert.equal(all('img')[1], b, '같은 요소라서 하던 움직임이 이어진다');
  assert.match(b.className, /swap/);
  r.rerender(<m.PhotoFade src={undefined} />); // 아직 모르는 사진이면 그대로
  assert.equal(all('img').length, 3);
  fire(all('img')[2], 'animationend', 'webkitAnimationEnd');
  assert.deepEqual(all('img').map((i) => i.getAttribute('src')), ['c.jpg']);
  assert.doesNotMatch(all('img')[0].className, /swap|fresh/);
});

const bg = (id: string, kind: 'image' | 'video'): BgItem => ({ id, name: id, kind, ext: kind === 'video' ? 'mp4' : 'jpg', size: 1, source: 'file', added: '', url: `${id}.${kind}`, poster: null });

test('직접 고른 배경: 첫 장면이 준비된 뒤에 나타나고, 그동안 옛 배경이 남는다', async () => {
  const photo = bg('p', 'image');
  const video = bg('v', 'video');
  const layer = () => all('.hm-custom')[0];
  const r = render(<m.Backdrop item={null} active />);
  assert.equal(layer(), undefined);
  r.rerender(<m.Backdrop item={photo} active />);
  assert.equal(layer().classList.contains('on'), false, '사진을 읽기 전에는 보이지 않는다');
  fire(all('.bg-slot img')[0], 'load');
  await wait(60);
  assert.equal(layer().classList.contains('on'), true);

  r.rerender(<m.Backdrop item={video} active />);
  await wait(60);
  assert.equal(layer().classList.contains('on'), true);
  assert.deepEqual(all('.bg-slot').map((s) => s.classList.contains('in')), [true, false], '동영상이 준비되기 전에는 사진이 보인다');
  fire(all('video')[0], 'loadeddata');
  await wait(60);
  assert.deepEqual(all('.bg-slot').map((s) => s.classList.contains('in')), [true, true]);
  // 목록을 다시 읽어 같은 배경이 새 객체로 와도 또 얹지 않는다
  r.rerender(<m.Backdrop item={{ ...video }} active />);
  assert.equal(all('.bg-slot').length, 2);
  await wait(1450);
  assert.equal(all('.bg-slot').length, 1);
  assert.equal(all('video').length, 1);

  r.rerender(<m.Backdrop item={null} active />);
  assert.equal(layer().classList.contains('on'), false);
  assert.equal(all('video').length, 1, '흐려지는 동안 남는다');
  await wait(1450);
  assert.equal(layer(), undefined);
});

test('CSS: 여백도 배경마다 같이 흐려지고, 원래 배경은 다 덮인 뒤에 숨고, 새 버전 줄은 자리를 넓히며 나타난다', () => {
  const home = readFileSync('src/styles/css/shell/02-home.css', 'utf8');
  assert.match(home, /\.hm-custom\.contain \.bg-slot \{\s*background: var\(--bg-dim\);/);
  assert.match(home, /\.hm-bg:has\(> \.hm-custom\.on\) > \.hm-layer:not\(\.hm-custom\) \{\s*visibility: hidden;\s*transition: visibility 0s linear var\(--motion-normal\);/);
  assert.match(readFileSync('src/styles/css/motion.css', 'utf8'), /@keyframes hm-new-in \{\s*from \{\s*height: 0;/);
});
