import test from 'node:test';
import assert from 'node:assert/strict';
import { TOAST_MAX, isUndoAction, pushToast, spendAction, toastLife, undoTarget, type ToastItem } from '../src/lib/toast.ts';
import { stopConfirm } from '../src/pages/servers/stopConfirm.ts';
import { installConfirmLines } from '../src/pages/find/installConfirm.ts';

const t = (key: number, extra: Partial<ToastItem> = {}): ToastItem => ({ key, text: `t${key}`, bad: false, ...extra });
const act = (label: string) => ({ label, run: () => {} });

test('토스트: 최대 3개, 넘치면 오래된 일반 안내부터 빠진다', () => {
  let l: ToastItem[] = [];
  l = pushToast(l, t(1, { bad: true }));
  l = pushToast(l, t(2));
  l = pushToast(l, t(3, { action: act('되돌리기') }));
  l = pushToast(l, t(4));
  assert.equal(l.length, TOAST_MAX);
  assert.deepEqual(l.map((x) => x.key), [1, 3, 4]); // 일반인 2가 빠짐, 오류(1)·버튼(3)은 남음
});

test('토스트: 모두 중요한 안내면 가장 오래된 것이 빠진다', () => {
  let l: ToastItem[] = [];
  for (let i = 1; i <= 4; i++) l = pushToast(l, t(i, { bad: true }));
  assert.deepEqual(l.map((x) => x.key), [2, 3, 4]);
});

test('토스트: 오류 8초, 버튼 6초, 일반 3초', () => {
  assert.equal(toastLife({ bad: true }), 8000);
  assert.equal(toastLife({ bad: false, action: act('플레이') }), 6000);
  assert.equal(toastLife({ bad: false }), 3000);
});

test('토스트: Ctrl+Z는 가장 최근 [되돌리기]에만, 다른 버튼에는 안 쓴다', () => {
  assert.equal(isUndoAction(act('되돌리기')), true);
  assert.equal(isUndoAction(act('그래도 켜기')), false);
  const l = [t(1, { action: act('되돌리기') }), t(2, { action: act('되돌리기') }), t(3, { action: act('플레이') })];
  assert.equal(undoTarget(l)?.key, 2);
  assert.equal(undoTarget([t(1, { action: act('플레이') })]), undefined);
});

test('토스트: 쓴 [되돌리기]는 빠지고 다음 Ctrl+Z는 그 앞 것', () => {
  const l = spendAction([t(1, { action: act('되돌리기') }), t(2, { action: act('되돌리기') })], 2);
  assert.equal(undoTarget(l)?.key, 1);
  assert.equal(undoTarget(spendAction(l, 1)), undefined);
});

test('서버 멈추기: 강제 종료는 늘 묻고, 멈추기·다시 시작은 접속자가 있을 때만', () => {
  assert.ok(stopConfirm('kill', 0));
  assert.match(stopConfirm('kill', 2)!.lines.join(' '), /2명/);
  assert.equal(stopConfirm('stop', 0), null);
  assert.equal(stopConfirm('restart', 0), null);
  assert.match(stopConfirm('stop', 3)!.lines[0], /3명/);
  assert.equal(stopConfirm('restart', 1)!.okLabel, '다시 시작');
});

test('모드팩 설치 확인: 크기를 모르면 받으면서 확인한다고 적는다', () => {
  const a = installConfirmLines({ title: '팩', number: '1.2', mc: '1.20.1', loader: 'Forge' }).join('\n');
  assert.match(a, /이름: 팩/);
  assert.match(a, /1\.2 \(1\.20\.1 · Forge\)/);
  assert.match(a, /받으면서 확인/);
  const b = installConfirmLines({ title: '팩', size: '5MB' }).join('\n');
  assert.match(b, /크기: /);
  assert.doesNotMatch(b, /받으면서 확인/);
});
