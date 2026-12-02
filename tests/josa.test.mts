import test from 'node:test';
import assert from 'node:assert/strict';
import { josa, pickJosa } from '../src/lib/josa.ts';

test('한글 받침', () => {
  assert.equal(josa('모드', '을/를'), '모드를');
  assert.equal(josa('리소스 팩', '이/가'), '리소스 팩이');
  assert.equal(josa('파일', '으로/로'), '파일로');
  assert.equal(josa('폴더 안', '으로/로'), '폴더 안으로');
});
test('숫자와 영어', () => {
  assert.equal(josa('26.3', '으로/로'), '26.3으로');
  assert.equal(josa('1.21.1', '으로/로'), '1.21.1로');
  assert.equal(josa('Sodium', '을/를'), 'Sodium을');
  assert.equal(josa('Create', '을/를'), 'Create를');
});
test("따옴표·괄호는 건너뛴다", () => {
  assert.equal(pickJosa("'월드'", '을/를'), '를');
  assert.equal(pickJosa('Java (팩)', '을/를'), '을');
});
