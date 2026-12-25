// 저장할 때 빠진 것을 알리는 말, 창 크기 칸, 안내가 칸을 피하는 자리
import test from 'node:test';
import assert from 'node:assert/strict';
import { commandDropped, envDropped, jvmDropped, windowSize } from '../src/lib/settings/dropped.ts';
import { toastLift } from '../src/lib/toast.ts';

test('환경 변수: 빠진 줄과 이유를 말한다 (저장된 글은 Rust clean_env가 돌려주는 모양)', () => {
  assert.equal(envDropped('A=1\n\n B = two words \r\n', 'A=1\nB=two words'), null);
  assert.equal(envDropped('', ''), null);
  assert.match(envDropped('bad line', '')!, /1줄을 빼고 저장했어요: bad line \("이름=값" 모양이 아니에요\)/);
  assert.match(envDropped('A=1\nbad\n1X=2', 'A=1')!, /2줄을 .*: bad 외/);
  assert.match(envDropped('_java_options=-x', '')!, /쓸 수 없는 이름/);
  assert.match(envDropped('1X=2', '')!, /숫자로 시작/);
  assert.match(envDropped(`A=${'x'.repeat(301)}`, '')!, /300자까지/);
  const many = Array.from({ length: 23 }, (_, i) => `V${i}=1`);
  assert.match(envDropped(many.join('\n'), many.slice(0, 20).join('\n'))!, /20줄까지라서 3줄/);
});

test('한 줄 명령: 통째로 버려졌을 때만 말한다', () => {
  assert.equal(commandDropped('preLaunchCmd', '게임 시작 전 명령', ' echo a ', 'echo a'), null);
  assert.equal(commandDropped('preLaunchCmd', '게임 시작 전 명령', '', ''), null);
  assert.match(commandDropped('wrapperCmd', 'Java 앞에 붙일 명령', '"C:\\x', '')!, /짝이 맞지 않아요/);
});

test('JVM 옵션: 뺀 것과, 저장돼도 쓰지 않는 -Xmx를 말한다', () => {
  assert.equal(jvmDropped('-XX:+UseG1GC -Xss2M', '-XX:+UseG1GC -Xss2M'), null);
  assert.match(jvmDropped('-Xmx8G -XX:+UseG1GC', '-Xmx8G -XX:+UseG1GC')!, /^-Xmx8G: 메모리는 위의 메모리 막대에서/);
  assert.match(jvmDropped('-Dx=1 -Xms2g', '-Xms2g')!, /빼고 저장했어요: -Dx=1 · -Xms2g: /);
});

test('창 크기 칸: 0·빈 칸·글자·범위 밖은 쓰지 않는다', () => {
  assert.equal(windowSize('width', '1280'), 1280);
  assert.equal(windowSize('height', '240'), 240);
  for (const bad of ['', ' ', '0', '-5', 'abc', '319', '7681']) assert.equal(windowSize('width', bad), null, bad);
});

test('안내 자리: 고치던 칸을 가릴 때만 그 칸 위로 올린다', () => {
  const toast = { width: 400, height: 40 };
  const view = { width: 1200, height: 800 };
  const at = (top: number, left = 500, h = 32) => ({ left, right: left + 100, top, bottom: top + h });
  assert.equal(toastLift(toast, null, view), null);
  assert.equal(toastLift(toast, at(300), view), null); // 멀리 있는 칸
  assert.equal(toastLift(toast, at(730, 20), view), null); // 아래쪽이지만 옆에 있는 칸
  assert.equal(toastLift(toast, at(730), view), 78); // 안내의 아래 끝이 칸보다 8px 위
  assert.equal(toastLift(toast, at(50, 500, 740), view), null); // 위에 자리가 없으면 그대로
  assert.equal(toastLift(toast, { left: 0, right: 0, top: 0, bottom: 0 }, view), null); // 숨은 칸
});
