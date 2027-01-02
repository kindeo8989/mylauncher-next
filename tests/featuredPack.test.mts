import test from 'node:test';
import assert from 'node:assert/strict';
import { createPackLookup, hide, instanceGroups, isHidden, packCardState, PIN_LABEL, type DecodedPack, type PackInst } from '../src/lib/news/featuredPack.ts';

const inst = (id: string, provider: string, projectId: string, versionId: string, extra: Partial<PackInst> = {}): PackInst => ({
  id,
  managed: null,
  source: { provider, projectId, versionId, versionName: `v${versionId}` },
  ...extra,
});
const target = { provider: 'modrinth', projectId: 'AAA', versionId: '2' };

test('모드팩 카드: 없으면 받기, 같은 버전이면 열기, 다른 버전이면 업데이트', () => {
  assert.deepEqual(packCardState([], target), { kind: 'get' });
  assert.deepEqual(packCardState([inst('a', 'modrinth', 'AAA', '2')], target), { kind: 'open', id: 'a' });
  assert.deepEqual(packCardState([inst('a', 'modrinth', 'AAA', '1')], target), { kind: 'update', id: 'a', current: 'v1' });
});

test('모드팩 카드: 제공처·모드팩 번호가 다르면 없는 것, 서버 인스턴스는 뺀다, 같은 버전이 있으면 그것을 먼저', () => {
  assert.equal(packCardState([inst('a', 'curseforge', 'AAA', '2'), inst('b', 'modrinth', 'BBB', '2')], target).kind, 'get');
  assert.equal(packCardState([inst('s', 'modrinth', 'AAA', '2', { managed: 'rpg' })], target).kind, 'get');
  assert.equal(packCardState([{ id: 'n', managed: null, source: null }], target).kind, 'get');
  assert.deepEqual(packCardState([inst('old', 'modrinth', 'AAA', '1'), inst('new', 'modrinth', 'AAA', '2')], target), { kind: 'open', id: 'new' });
});

test('모드팩 카드: 닫으면 그 코드만 숨고, 새 코드가 오면 다시 뜬다', () => {
  const mem = new Map<string, string>();
  const store = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v) };
  const a = { code: 'ML1-A', title: 't', date: '2026-12-01', noticeId: 1 };
  assert.equal(isHidden(a, store), false);
  hide(a, store);
  assert.equal(isHidden(a, store), true);
  assert.equal(isHidden({ ...a, code: 'ML1-B' }, store), false);
  assert.equal(isHidden(null, store), true);
});

test('인스턴스 목록: 고정한 것은 맨 위에 한 번만, 나머지 순서는 그대로', () => {
  const list = [inst('p1', 'modrinth', 'BBB', '1'), inst('rpg', 'modrinth', 'RPG', '1', { managed: 'rpg' }), { id: 'mine', managed: null, source: null }, inst('pin', 'modrinth', 'AAA', '1'), inst('p2', 'modrinth', 'CCC', '1')];
  const ids = (pinned: string | null) => instanceGroups(list, pinned).map((g) => [g.label, ...g.list.map((i) => i.id)]);
  assert.deepEqual(ids('pin'), [[PIN_LABEL, 'pin'], ['서버', 'rpg'], ['모드팩', 'p1', 'p2'], ['내가 만든 것', 'mine']]);
  assert.deepEqual(ids(null), [['서버', 'rpg'], ['모드팩', 'p1', 'pin', 'p2'], ['내가 만든 것', 'mine']]);
  assert.deepEqual(ids('없는것'), ids(null));
  // 고정하느라 묶음이 비면 그 묶음 제목은 없다
  assert.deepEqual(instanceGroups([list[3]], 'pin').map((g) => g.label), [PIN_LABEL]);
  assert.deepEqual(instanceGroups([], null), []);
});

test('인스턴스 목록: 설치 중인 모드팩은 source가 아직 없어도 모드팩 묶음에 있다', () => {
  const list = [{ id: 'new', managed: null, source: null }, { id: 'mine', managed: null, source: null }, inst('p1', 'modrinth', 'BBB', '1')];
  const ids = (installing: string | null, pinned: string | null = null) => instanceGroups(list, pinned, installing).map((g) => [g.label, ...g.list.map((i) => i.id)]);
  assert.deepEqual(ids('new'), [['모드팩', 'new', 'p1'], ['내가 만든 것', 'mine']]);
  assert.deepEqual(ids(null), [['모드팩', 'p1'], ['내가 만든 것', 'new', 'mine']]);
  assert.deepEqual(ids('new', 'new'), [[PIN_LABEL, 'new'], ['모드팩', 'p1'], ['내가 만든 것', 'mine']]);
});

test('모드팩 코드 확인: 코드마다 한 번만 묻고, 늦게 온 옛 응답은 버리고, 실패하면 지난 결과를 두고 다시 묻는다', async () => {
  const asked: { code: string; ok: (d: DecodedPack) => void; fail: () => void }[] = [];
  let changes = 0;
  const look = createPackLookup((code) => new Promise((ok, fail) => asked.push({ code, ok, fail: () => fail(new Error('끊김')) })), () => changes++);
  const data = (title: string, ok = true): DecodedPack => ({ ...target, ok, title, versionName: '1' });
  const tick = () => new Promise((r) => setImmediate(r));

  look.need('');
  assert.equal(asked.length, 0);
  look.need('A');
  look.need('A'); // 두 화면이 같이 물어도 한 번
  assert.equal(asked.length, 1);
  look.need('B'); // 코드가 바뀌었다
  asked[1].ok(data('나'));
  await tick();
  asked[0].ok(data('가')); // 늦게 온 옛 응답
  await tick();
  assert.equal(look.get()?.data.title, '나');
  assert.equal(changes, 1);
  look.need('B');
  assert.equal(asked.length, 2);

  look.need('C');
  asked[2].fail();
  await tick();
  assert.equal(look.get()?.code, 'B'); // 지난 결과는 그대로 (화면은 코드가 다르면 쓰지 않는다)
  look.need('C');
  asked[3].ok(data('다', false));
  await tick();
  assert.equal(look.get()?.code, 'B');
  look.need('C');
  asked[4].ok(data('다'));
  await tick();
  assert.equal(look.get()?.data.title, '다');
  assert.equal(asked.length, 5);
});
