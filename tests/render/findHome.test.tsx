// 찾기·홈 고침: 인스턴스 "바뀐 점"의 [번역], 단체가 올린 작품의 만든 사람 (npm run test:render).
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'Element', 'HTMLDialogElement', 'HTMLTextAreaElement', 'DOMParser', 'NodeFilter']) g[k] = w[k];
g.localStorage = window.localStorage;
window.HTMLElement.prototype.scrollTo = () => {};
g.IntersectionObserver = g.ResizeObserver = class {
  observe() {}
  disconnect() {}
};
const sent: [string, Record<string, unknown>][] = [];
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    if (cmd === 'translate_texts' || cmd === 'packs_by_author') sent.push([cmd, args]);
    if (cmd === 'translate_texts') return { engine: 'google', texts: (args.texts as string[]).map((t) => `번역(${t})`) };
    if (cmd === 'packs_by_author') return { ok: true, hits: [{ id: 'p', title: '모드팩', description: '', icon: null, downloads: 3, author: 'Cobbled Studios', kind: 'modpacks' }], total: 1, profile: { icon: null, created: null } };
    return { ok: true, versions: [], body: '소개', format: 'md', gallery: [], links: [] };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
// 화면 코드는 켜질 때 Tauri 안인지 보므로 흉내를 다 갖춘 뒤에 불러온다
const m = {} as {
  Notes: typeof import('../../src/components/TranslatableText').TranslatableNotes;
  Detail: typeof import('../../src/pages/find/PackDetail').default;
  Author: typeof import('../../src/pages/find/AuthorPage').default;
  App: typeof import('../../src/app/AppContext').AppContext;
};
before(async () => {
  m.Notes = (await import('../../src/components/TranslatableText')).TranslatableNotes;
  m.Detail = (await import('../../src/pages/find/PackDetail')).default;
  m.Author = (await import('../../src/pages/find/AuthorPage')).default;
  m.App = (await import('../../src/app/AppContext')).AppContext;
});
afterEach(() => {
  cleanup();
  sent.length = 0;
});
const api = { showPage() {}, goBack() {}, registerRefresh: () => () => {} };
const flush = () => act(async () => void (await new Promise((r) => setImmediate(r))));
const lines = () => [...document.querySelectorAll('li')].map((l) => `${l.className}|${l.textContent}`);

test('바뀐 점: 줄마다 번역하고, 묶음 제목·꺾쇠가 든 글을 지키고, 원문으로 되돌린다', async () => {
  render(<m.Notes notes={['Added:', 'Use <b> & "x" now', '한글 줄']} />);
  const before = ['head|Added:', '|Use <b> & "x" now', '|한글 줄'];
  assert.deepEqual(lines(), before);
  fireEvent.click(screen.getByRole('button', { name: '한국어로 번역' }));
  await flush();
  assert.deepEqual(sent, [['translate_texts', { texts: ['Added:', 'Use <b> & "x" now'] }]]); // 한글 줄은 보내지 않는다
  assert.deepEqual(lines(), ['head|번역(Added:)', '|번역(Use <b> & "x" now)', '|한글 줄']);
  fireEvent.click(screen.getByRole('button', { name: '원문 보기' }));
  assert.deepEqual(lines(), before);
});

test('바뀐 점: 영어가 없으면 번역 버튼을 두지 않는다', () => {
  render(<m.Notes notes={['모드 3개를 더했어요']} />);
  assert.equal(document.querySelector('.tr-btn'), null);
});

test('상세의 만든 사람: 단체가 올린 것은 단체 이름으로 보이고 "다른 작품 보기"라고 알린다', async () => {
  const hit = { id: 'p', title: '모드팩', description: '', icon: null, downloads: 0, author: 'CobbledStudios', org: { id: 'xDVugH2u', name: 'Cobbled Studios' }, provider: 'modrinth' as const };
  render(
    <m.App.Provider value={api}>
      <m.Detail active hit={hit} start="intro" jump={{ tag: { can: () => false, pick() {} }, author() {} }} />
    </m.App.Provider>,
  );
  await flush();
  const b = document.querySelector<HTMLButtonElement>('.pd-author')!;
  assert.deepEqual([b.textContent, b.title], ['Cobbled Studios', 'Cobbled Studios의 다른 작품 보기']);
});

test('제작자 화면: 단체면 단체의 작품을 달라고 한다', async () => {
  render(
    <m.App.Provider value={api}>
      <m.Author active hidden={false} author={{ provider: 'modrinth', who: 'xDVugH2u', name: 'Cobbled Studios', org: true }} onOpen={() => {}} />
    </m.App.Provider>,
  );
  await flush();
  assert.deepEqual(sent, [['packs_by_author', { provider: 'modrinth', who: 'xDVugH2u', org: true }]]);
  assert.equal(document.querySelector('.fa-badge')?.textContent, '단체');
  assert.equal(document.querySelectorAll('.fa-card').length, 1);
});
