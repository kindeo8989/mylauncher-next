// 화면 쪽 버전 규칙(src/lib/version.ts) 시험. Rust 쪽(src-tauri/src/core/version.rs)과 같은 규칙이어야 한다.
import test from 'node:test';
import assert from 'node:assert/strict';
import { parseVersionText, compareVersions } from '../src/lib/version.ts';

test('버전 글자 정리', () => {
  assert.equal(parseVersionText('v0.1.0-beta.3'), '0.1.0-beta.3');
  assert.equal(parseVersionText('latest'), null);
});

test('버전 비교 (Rust 쪽 시험과 같은 예)', () => {
  assert.equal(compareVersions('0.23.1', '0.9.0'), 1);
  assert.equal(compareVersions('1.0', '1.0.0'), 0);
  assert.equal(compareVersions('0.1.0', '0.1.0-beta.3'), 1);
  assert.equal(compareVersions('0.1.0-beta.10', '0.1.0-beta.9'), 1);
});

test('모드 버전 모양들의 순서 (Rust 쪽 시험과 같은 줄)', () => {
  const list = ['0.5.1', '0.5.1.b', '0.5.1.f', '0.5.3-beta9+mc1.20.1', '0.5.3-beta10+mc1.20.1', '0.5.3+1.20.1', '0.5.3a', '0.5.10+1.20.1', '0.6.0+mc1.20.1-forge', '1.20.1-0.5.3', '1.20.1-0.5.10', '1.20.1-99-FORGE', '1.20.1-446-FORGE'];
  const wrong: string[] = [];
  list.forEach((a, i) => list.forEach((b, j) => compareVersions(a, b) !== Math.sign(i - j) && wrong.push(`${a} ~ ${b} = ${compareVersions(a, b)}`)));
  assert.deepEqual(wrong, []);
  assert.equal(compareVersions('0.5.3+1.20.4', '0.5.3+1.20.1'), 0);
  assert.equal(compareVersions('0.5.3+mc1.20.1-forge', '0.5.3'), 0);
});
