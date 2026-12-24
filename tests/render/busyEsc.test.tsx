// 닫히면 안 되는 창(data-busy)이 열려 있을 때의 Esc (lib/ui.ts guardBusyDialogs).
// 가짜 브라우저는 Esc로 창을 닫지 않으므로 "브라우저의 닫기를 막았는지"(defaultPrevented)를 본다. 진짜로 안 닫히는지는 앱에서 본다.
import test, { afterEach, before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';

const D = window.HTMLDialogElement.prototype;
D.close = function () {
  this.removeAttribute('open');
};
let ui: typeof import('../../src/lib/ui');
let off = () => {};
before(async () => {
  ui = await import('../../src/lib/ui');
});
beforeEach(() => {
  off = ui.guardBusyDialogs();
});
afterEach(() => {
  off();
  document.body.innerHTML = '';
});

const add = (id: string, busy: boolean, inside = '<button>단추</button>') => {
  document.body.insertAdjacentHTML('beforeend', `<dialog id="${id}" open${busy ? ' data-busy="true"' : ''}>${inside}</dialog>`);
  const d = document.getElementById(id) as HTMLDialogElement;
  d.querySelector('button')!.focus();
  return d;
};
// 눌러서, 브라우저의 닫기를 막았으면 true
const esc = (init: KeyboardEventInit = {}) => !document.activeElement!.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true, ...init }));

test('닫히면 안 되는 창: Esc를 거듭 눌러도 막고 열어 둔다', () => {
  const d = add('busy', true);
  for (let i = 0; i < 3; i++) assert.equal(esc(), true);
  assert.equal(esc({ repeat: true }), true);
  assert.equal(d.open, true);
});

test('보통 창만 있으면 건드리지 않는다 (브라우저와 App.tsx의 cancel이 닫는다)', () => {
  const d = add('plain', false);
  assert.equal(esc(), false);
  assert.equal(d.open, true);
});

test('일이 끝나 data-busy가 없어지면 다시 보통 창이다', () => {
  const d = add('busy', true);
  assert.equal(esc(), true);
  delete d.dataset.busy;
  assert.equal(esc(), false);
});

test('위에 겹친 보통 창만 닫는다 (문서에서 앞에 있는 창이 위에 떠 있어도)', () => {
  const plain = add('plain', false);
  const busy = add('busy', true);
  plain.querySelector('button')!.focus(); // 초점이 있는 창이 맨 위다
  assert.equal(esc(), true);
  assert.equal(plain.open, false);
  assert.equal(busy.open, true);
});

test('창 안의 작은 메뉴가 열려 있으면 창은 닫지 않는다', () => {
  add('busy', true);
  const plain = add('plain', false, '<button aria-haspopup="menu" aria-expanded="true">메뉴</button>');
  assert.equal(esc(), true);
  assert.equal(plain.open, true);
});
