// 서버의 게임 규칙 숫자 칸: 음수를 받는 규칙에는 -1을 적을 수 있고, 다 적지 않은 값은 저장하지 않는다.
import test, { afterEach, before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { Server } from '../../src/pages/servers/types';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLDialogElement', 'Element', 'CSS']) g[k] = w[k] ?? g[k];
g.localStorage = window.localStorage;

let values: Record<string, string> = {};
let saved: unknown[] = [];
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    if (cmd === 'server_props_get') return { ok: true, exists: true, values };
    if (cmd === 'server_props_set') {
      saved.push(args.changes);
      return { ok: true };
    }
    return { ok: false, error: '시험' };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};

let RulesTab: (typeof import('../../src/pages/servers/RulesTab'))['default'];
let AppContext: (typeof import('../../src/app/AppContext'))['AppContext'];
let toasts: string[] = [];
before(async () => {
  RulesTab = (await import('../../src/pages/servers/RulesTab')).default;
  ({ AppContext } = await import('../../src/app/AppContext'));
  window.addEventListener('mylauncher:toast', (e) => toasts.push((e as CustomEvent<{ text: string }>).detail.text));
});
beforeEach(() => {
  saved = [];
  toasts = [];
  values = { 'max-tick-time': '60000', 'max-chained-neighbor-updates': '2147483647', 'view-distance': '10' };
});
afterEach(cleanup);

const open = async () => {
  render(
    <AppContext value={{ registerRefresh: () => () => {} } as never}>
      <RulesTab server={{ id: 's', state: 'stopped', mcVersion: '1.21.4' } as Server} />
    </AppContext>,
  );
  await act(() => new Promise<void>((r) => setTimeout(r, 10)));
};
const box = (label: string) => screen.getByLabelText<HTMLInputElement>(label);
const type = async (label: string, text: string) => {
  fireEvent.change(box(label), { target: { value: text } });
  const shown = box(label).value;
  await act(async () => void fireEvent.blur(box(label)));
  return shown;
};

test('-1을 받는 규칙은 모두 -1을 그대로 적고 저장한다', async () => {
  await open();
  const keys = { '압축 기준 크기': 'network-compression-threshold', '멈춤 감지 시간 (ms)': 'max-tick-time', '연쇄 블록 갱신 한계': 'max-chained-neighbor-updates', '빈 서버 멈춤 시간 (초)': 'pause-when-empty-seconds' };
  for (const [label, key] of Object.entries(keys)) {
    saved = [];
    assert.equal(await type(label, '-1'), '-1');
    assert.deepEqual(saved, [{ [key]: '-1' }]);
    assert.equal(box(label).value, '-1');
  }
});

test('음수를 못 쓰는 규칙에 -1을 적으면 1로 바꿔 저장하지 않고 까닭을 알린다', async () => {
  await open();
  assert.equal(await type('최대 인원', '-1'), '-1');
  assert.equal(toasts.at(-1), '1 이상이어야 해요.');
  assert.equal(box('최대 인원').value, '20');
  assert.deepEqual(saved, []);
});

test('빼기만 적거나 비우거나 범위 밖이면 저장하지 않고 원래 값으로 돌아간다', async () => {
  await open();
  for (const [text, why] of [['-', '숫자를 적어 주세요.'], ['', '숫자를 적어 주세요.'], ['-2', '-1 이상이어야 해요.']]) {
    await type('멈춤 감지 시간 (ms)', text);
    assert.equal(box('멈춤 감지 시간 (ms)').value, '60000');
    assert.equal(toasts.at(-1), why);
  }
  assert.deepEqual(saved, []);
});

test('가장 큰 값까지 적을 수 있고, 파일에 있던 -1·긴 값도 그대로 보인다', async () => {
  values['network-compression-threshold'] = '-1';
  await open();
  const long = box('연쇄 블록 갱신 한계');
  assert.equal(long.value, '2147483647');
  assert.ok(long.maxLength >= '2147483647'.length, `maxLength ${long.maxLength}`); // 가짜 브라우저는 글자 수를 자르지 않아서 값으로 본다
  assert.equal(box('압축 기준 크기').value, '-1');
  assert.equal(box('압축 기준 크기').classList.contains('bad'), false);
});
