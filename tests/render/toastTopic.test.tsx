// 같은 설정에 대한 새 안내가 오면 그 설정의 옛 [되돌리기]는 다시 나오지 않는다. 설정 저장·카드를 실제로 눌러 본다 (npm run test:render).
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import Toast from '../../src/components/Toast';
import { pushToast, showToast, type ToastItem } from '../../src/lib/toast';
import { fillSettings, getSettings, saveSettings, type Settings } from '../../src/lib/settings/settingsStore';

let values: Record<string, unknown> = {};
let fail = false;
before(() => {
  globalThis.HTMLTextAreaElement ??= window.HTMLTextAreaElement;
  globalThis.CustomEvent = window.CustomEvent;
  (globalThis as unknown as Record<string, unknown>).localStorage = window.localStorage;
  (window as unknown as Record<string, unknown>).launcher = {
    setSettings: async (c: Record<string, unknown>) => {
      if (fail) throw new Error('시험');
      values = { ...values, ...c };
      if (c.closeOnLaunch) values.hideToTray = false;
      return { ...values };
    },
    getSettings: async () => ({ settings: { ...values } }),
  };
});
afterEach(cleanup);

const start = (v: Record<string, unknown>) => {
  values = { ...v };
  fail = false;
  fillSettings({ ...v } as unknown as Settings);
  render(<Toast />);
};
const save = (changes: Record<string, unknown>, label: string) => act(async () => void (await saveSettings(changes, { label })));
const text = () => document.querySelector('.toast > span')?.textContent ?? null;
const close = () => act(() => void fireEvent.click(screen.getByRole('button', { name: '안내 닫기' })));
// 보이는 안내를 하나씩 닫으며 차례로 적는다
const drain = () => {
  const seen: string[] = [];
  while (text() !== null) {
    seen.push(text()!);
    close();
  }
  return seen;
};
const undoKey = () => act(async () => void fireEvent.keyDown(document, { key: 'z', ctrlKey: true }));

test('스위치를 켰다 바로 끄면 옛 "켬" 안내는 버리고, 다른 설정의 안내는 기다린다', async () => {
  start({ proxyEnabled: false, fullScreen: false });
  await save({ fullScreen: true }, '전체 화면: 켬');
  await save({ proxyEnabled: true }, '프록시: 켬');
  await save({ proxyEnabled: false }, '프록시: 끔');
  assert.deepEqual(drain(), ['프록시: 끔', '전체 화면: 켬']);
});

test('여러 칸·함께 꺼진 칸은 하나라도 겹치면 같은 설정이다', async () => {
  start({ width: 800, height: 600, closeOnLaunch: false, hideToTray: true });
  await save({ width: 1280, height: 720 }, '크기');
  await save({ height: 800 }, '세로');
  assert.deepEqual(drain(), ['세로']);
  await save({ closeOnLaunch: true }, '닫기'); // 트레이로 숨기기가 함께 꺼진다
  await save({ hideToTray: false }, '트레이');
  assert.deepEqual(drain(), ['트레이']);
});

test('[되돌리기] 뒤에도 옛 안내는 다시 나오지 않고, Ctrl+Z는 남은 것을 되돌린다', async () => {
  start({ proxyEnabled: false, fullScreen: false });
  await save({ fullScreen: true }, '전체 화면: 켬');
  await save({ proxyEnabled: true }, '프록시: 켬');
  await save({ proxyEnabled: false }, '프록시: 끔');
  await undoKey();
  assert.equal(values.proxyEnabled, true);
  assert.equal(text(), '되돌렸어요');
  close();
  assert.equal(text(), '전체 화면: 켬');
  await undoKey();
  assert.equal(values.fullScreen, false);
  assert.deepEqual(drain(), ['되돌렸어요']);
});

test('저장에 실패하면 옛 안내를 지우지 않는다', async () => {
  start({ proxyEnabled: false });
  await save({ proxyEnabled: true }, '프록시: 켬');
  fail = true;
  await save({ proxyEnabled: false }, '프록시: 끔');
  assert.deepEqual(drain(), ['저장하지 못했어요. 원래 값으로 돌려놨어요. 다시 해 보세요.', '프록시: 켬']);
  assert.equal(getSettings()!.proxyEnabled, true); // 화면 값은 저장되어 있는 값
});

test('마우스를 올려 둔 안내가 버려지면 새 안내가 보이고, 시간이 지나면 사라진다', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  start({});
  act(() => showToast('옛', false, undefined, ['x']));
  act(() => void fireEvent.mouseEnter(document.querySelector('.toast')!));
  act(() => showToast('새', false, undefined, ['x']));
  assert.equal(text(), '새');
  act(() => t.mock.timers.tick(3000));
  assert.equal(text(), null);
});

test('오류 안내와 무엇인지 없는 안내는 같은 설정이 와도 그대로다', () => {
  const t = (key: number, o: Partial<ToastItem>): ToastItem => ({ key, text: String(key), bad: false, ...o });
  const undo = { label: '되돌리기', run: () => {} };
  let l = pushToast([], t(1, { bad: true, topic: ['x'] }));
  l = pushToast(l, t(2, { action: undo }));
  l = pushToast(l, t(3, { topic: ['x'] }));
  assert.deepEqual(l.map((x) => x.key), [1, 2, 3]);
});

test('통째로 되돌리는 카드는 카드 단위로 옛 안내를 버린다', async () => {
  const { default: LaunchCard } = await import('../../src/pages/settings/LaunchCard');
  start({});
  render(<LaunchCard />);
  const toggle = () => act(() => void fireEvent.click(document.getElementById('set-splash-bg')!));
  toggle();
  toggle();
  assert.equal(drain().length, 1);
  toggle();
  await undoKey();
  assert.deepEqual(drain(), ['되돌렸어요']);
});

test('저장된 값이 틀려서 칸이 직접 알릴 때(label이 null)는 앞의 "저장했어요"도 치운다', async () => {
  start({ proxyAddress: '' });
  await save({ proxyAddress: 'http://a:1' }, '프록시 주소를 저장했어요');
  assert.equal(text(), '프록시 주소를 저장했어요');
  await act(async () => void (await saveSettings({ proxyAddress: '' }, { label: () => null })));
  assert.equal(text(), null);
});
