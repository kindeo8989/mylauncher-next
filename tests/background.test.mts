import test from 'node:test';
import assert from 'node:assert/strict';
import { isHeavy, isMoving, pickBackground } from '../src/lib/settings/background.ts';

const items = [{ id: 'bg-a' }, { id: 'bg-b' }];

test('인스턴스 배경이 전체 배경보다 먼저다', () => {
  assert.equal(pickBackground(items, 'bg-b', 'bg-a')?.id, 'bg-b');
  assert.equal(pickBackground(items, undefined, 'bg-a')?.id, 'bg-a');
});
test('없는 배경은 건너뛰고, 아무것도 없으면 지금 방식(null)', () => {
  assert.equal(pickBackground(items, 'bg-gone', 'bg-a')?.id, 'bg-a');
  assert.equal(pickBackground(items, null, 'bg-gone'), null);
  assert.equal(pickBackground(items, undefined, ''), null);
  assert.equal(pickBackground([], 'bg-a', 'bg-a'), null);
});
test('동영상과 gif는 움직이는 파일', () => {
  assert.equal(isMoving({ kind: 'video', ext: 'mp4' }), true);
  assert.equal(isMoving({ kind: 'image', ext: 'gif' }), true);
  assert.equal(isMoving({ kind: 'image', ext: 'jpg' }), false);
});
test('QHD보다 큰 동영상만 큰 영상', () => {
  assert.equal(isHeavy({ kind: 'video', width: 3840, height: 2160 }), true);
  assert.equal(isHeavy({ kind: 'video', width: 2560, height: 1440 }), false);
  assert.equal(isHeavy({ kind: 'video' }), false);
  assert.equal(isHeavy({ kind: 'image', width: 8000, height: 6000 }), false);
});
