// 화면 쪽 버전 규칙(public/legacy/version.js) 시험. Rust 쪽(src-tauri/src/core/version.rs)과 같은 규칙이어야 한다.
const test = require('node:test');
const assert = require('node:assert/strict');
const { parseVersionText, compareVersions } = require('../public/legacy/version.js');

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
