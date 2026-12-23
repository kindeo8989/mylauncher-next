import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { jvmLabel } from '../src/lib/settings/jvmLabel.ts';
import { packButton, pinnedNote } from '../src/pages/instances/packButton.ts';
import { rowAfter } from '../src/lib/focusKeeper.ts';
import { pushToast, shownToast, type ToastItem } from '../src/lib/toast.ts';

test('JVM 옵션: 기본값과 같으면 "기본" (띄어쓰기 차이는 무시)', () => {
  assert.equal(jvmLabel(' -XX:+UseG1GC\n -Xss2M ', '-XX:+UseG1GC -Xss2M'), '기본');
  assert.equal(jvmLabel('-XX:+UseZGC', '-XX:+UseG1GC'), '직접 넣음');
  assert.equal(jvmLabel('  ', '-XX:+UseG1GC'), '비워 둠');
  assert.equal(jvmLabel('', ''), '기본');
});

test('모드팩 버전 버튼: 덜 안정된 새 버전에는 [업데이트]를 붙이지 않는다', () => {
  const list = [['a2', 'alpha'], ['b2', 'beta'], ['r2', 'release'], ['b1', 'beta'], ['r1', 'release']].map(([id, type]) => ({ id, type }));
  const all = (cur: string, latest?: string) => list.map((_, n) => (packButton(list, n, cur, latest) === '업데이트' ? list[n].id : '')).filter(Boolean);
  assert.deepEqual(all('r1'), ['r2']);
  assert.deepEqual(all('r2'), []);
  assert.deepEqual(all('b1'), ['b2', 'r2']);
  assert.deepEqual(all('gone', 'r2'), ['r2']);
  assert.deepEqual(all('gone'), []);
  // 날짜는 새것이지만 번호가 더 낮은 정식은 업데이트가 아니다. 같은 번호의 정식은 업데이트
  const up = (number: string) => packButton([{ id: 'r', type: 'release', number }, { id: 'b', type: 'beta', number: '15.0.0-beta.6' }], 0, 'b');
  assert.deepEqual(['14.2.0', '15.0.0', '15.0', 'v15.1', 'final'].map(up), ['이 버전으로', '업데이트', '업데이트', '업데이트', '업데이트']);
});

test('모드팩 바꾸기 물음: 고정한 모드가 있을 때만 이름을 세 개까지 알린다', () => {
  assert.equal(pinnedNote([]), '');
  assert.equal(pinnedNote(['JEI']), '버전을 고정한 모드 1개(JEI)는 그대로 둬요.');
  assert.equal(pinnedNote(['A', 'B', 'C', 'D']), '버전을 고정한 모드 4개(A, B, C 등)는 그대로 둬요.');
});

test('지운 뒤 초점: 다음 줄, 없으면 앞줄, 다 없으면 없음', () => {
  assert.equal(rowAfter(['a', 'b', 'c'], ['b']), 'c');
  assert.equal(rowAfter(['a', 'b', 'c'], ['c']), 'b');
  assert.equal(rowAfter(['a', 'b', 'c', 'd'], ['b', 'c']), 'd');
  assert.equal(rowAfter(['a', 'b', 'c'], ['a', 'c']), 'b');
  assert.equal(rowAfter(['a'], ['a']), null);
});

test('안내: 하나만 보이고, 오류와 버튼 있는 안내는 뒤에서 기다린다', () => {
  const t = (key: number, o: Partial<ToastItem> = {}): ToastItem => ({ key, text: String(key), bad: false, ...o });
  const undo = { action: { label: '되돌리기', run: () => {} } };
  let l = pushToast(pushToast([], t(1)), t(2));
  assert.deepEqual(l.map((x) => x.key), [2]); // 가려진 일반 안내는 버린다
  l = pushToast(pushToast(pushToast([], t(1, { ...undo, leaving: true })), t(2, { bad: true })), t(3));
  assert.deepEqual(l.map((x) => x.key), [1, 2, 3]);
  assert.equal(l[0].leaving, false);
  assert.equal(shownToast(l, null)?.key, 3);
  assert.equal(shownToast(l, 1)?.key, 1); // 마우스가 올라가 있으면 바뀌지 않는다
  assert.equal(shownToast([], null), undefined);
});

test('스위치·점은 "각지게"를 골라도 둥글고, 메모리 막대 색은 부품 한 곳에서만 정한다', () => {
  const css = (f: string) => readFileSync(new URL(`../src/styles/css/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  const block = (f: string, sel: string) => css(f).split(`\n${sel} {`)[1].split('}')[0];
  for (const [f, sel] of [['components.css', '.slider'], ['components.css', '.slider .knob'], ['settings-page.css', '.sp-swatch'], ['settings-page.css', '.sp-side .sp-dot'], ['instance-settings.css', '.is-dot'], ['servers.css', '.sv-dot'], ['shell/01-frame.css', '.un'], ['shell/01-frame.css', '.top-badge'], ['shell/02-home.css', '.st-dot']])
    assert.match(block(f, sel), /border-radius: (999px|50%)/, `${f} ${sel}`);
  assert.match(block('settings-parts.css', '.ram-slider'), /--accent: var\(--switch-on\)/);
  assert.ok(!css('settings-page.css').includes('.sp-ram {'));
});
