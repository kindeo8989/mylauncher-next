import test from 'node:test';
import assert from 'node:assert/strict';
import { packDoneNow, packResultLine, resumeLabel, updateWait, waitingName } from '../src/lib/instances/packResult.ts';
import { installConfirmLines, samePackNames } from '../src/pages/find/installConfirm.ts';

const done = (gameNote: string | null, note: string | null = null) => ({ state: 'done' as const, result: { instanceId: 'a', name: '팩', manual: [], gameNote, note } });

test('게임 파일 받기만 취소·실패했으면 "마쳤어요"라고 하지 않는다', () => {
  const cancel = packResultLine(done('모드팩은 넣었어요. 게임 파일 받기는 취소했어요. 플레이를 누르면 이어서 받아요.'), '팩', false);
  assert.match(cancel.text, /^팩: 모드팩은 넣었어요\. 게임 파일 받기는 취소/);
  assert.doesNotMatch(cancel.text, /마쳤|플레이를/); // 로그인 전에는 플레이 버튼이 없다: 글 옆의 버튼이 대신한다
  assert.equal(resumeLabel(cancel.bad), '이어서 받기');
  assert.equal(cancel.bad, false);
  const fail = packResultLine(done('모드팩은 넣었어요. 게임 파일은 받지 못했어요.'), '팩', false);
  assert.doesNotMatch(fail.text, /마쳤/);
  assert.equal(fail.bad, true);
  assert.equal(packResultLine(done(null), '팩', false).text, "'팩' 설치를 마쳤어요.");
});

test('여러 개를 가져온 글은 어느 것인지 몰라서 버튼 없이 글을 그대로 둔다', () => {
  const note = '둘째: 파일은 가져왔어요. 게임 파일 받기는 취소했어요. 플레이를 누르면 이어서 받아요.';
  assert.equal(packResultLine(done(note), '팩', false).text, `팩: ${note}`);
});

test('↓ 창의 [업데이트]를 못 누르는 까닭', () => {
  assert.equal(updateWait({ packName: '새 팩', playing: false, busy: true }), "'새 팩' 받기가 끝나면 할 수 있어요.");
  assert.equal(updateWait({ playing: true, busy: true }), '게임을 끄면 할 수 있어요.');
  assert.equal(updateWait({ playing: false, busy: true }), '지금 받는 것이 끝나면 할 수 있어요.');
  assert.equal(updateWait({ playing: false, busy: false }), undefined);
});

test('치우지 못한 옛 파일이 있으면 끝난 글에 붙여 알린다', () => {
  const left = '옛 파일 1개를 지우지 못했어요: a.jar';
  assert.deepEqual(packResultLine(done(null, left), '팩', true), { text: `'팩' 업데이트를 마쳤어요. ${left}`, bad: true });
  const s = done('모드팩은 업데이트했어요. 게임 파일 받기는 취소했어요.', left);
  const line = packResultLine(s, '팩', true);
  assert.ok(line.text.endsWith(left) && line.bad);
  assert.deepEqual(packDoneNow(s, line, [{ id: 'a', installed: true }]), { text: `'팩' 게임 파일까지 다 받았어요. ${left}`, bad: true });
});

test('직접 넣은 모드를 어떻게 했는지는 알리되 잘못된 것으로 보이지 않는다', () => {
  const note = '직접 넣은 모드 1개는 모드팩 것보다 새 버전이거나 고정해 둬서 그대로 뒀어요: x-2.jar.';
  assert.deepEqual(packResultLine(done(null, note), '팩', true), { text: `'팩' 업데이트를 마쳤어요. ${note}`, bad: false });
});

test('취소·실패 글은 설치와 업데이트를 가린다', () => {
  assert.equal(packResultLine({ state: 'error', error: '받기를 취소했어요.' }, '팩', true).text, "'팩' 업데이트를 취소했어요.");
  assert.equal(packResultLine({ state: 'error', error: '공간 부족' }, '팩', false).text, "'팩' 설치 실패: 공간 부족");
});

test('받는 중인 모드팩이 다른 인스턴스의 것일 때만 플레이를 막는다', () => {
  const pack = { name: '새 팩' };
  assert.equal(waitingName(pack, null, 'a', false), '새 팩'); // 새로 설치
  assert.equal(waitingName(pack, 'b', 'a', false), '새 팩');
  assert.equal(waitingName(pack, 'a', 'a', false), null); // 자기 자신을 받는 중
  assert.equal(waitingName(pack, 'b', 'a', true), null); // 이미 켜진 게임은 "실행 중" 그대로
  assert.equal(waitingName(null, null, 'a', false), null);
});

test('같은 모드팩 인스턴스가 있으면 확인 창에서 알린다', () => {
  const list = [
    { name: '하나', source: { provider: 'modrinth', projectId: 'x' } },
    { name: '둘', source: { provider: 'curseforge', projectId: 'x' } },
    { name: '셋', source: null },
  ];
  const have = samePackNames(list, 'modrinth', 'x');
  assert.deepEqual(have, ['하나']);
  assert.match(installConfirmLines({ title: '팩', have }).join('\n'), /이미 같은 모드팩 인스턴스가 있어요: '하나'/);
  assert.doesNotMatch(installConfirmLines({ title: '팩', have: [] }).join('\n'), /이미 같은/);
});

test('나머지 게임 파일을 마저 받으면 "취소했어요"가 남지 않는다', () => {
  const s = done('모드팩은 넣었어요. 게임 파일 받기는 취소했어요.');
  const line = packResultLine(s, '팩', false);
  assert.equal(packDoneNow(s, line, [{ id: 'a', installed: false }]), line);
  assert.equal(packDoneNow(s, line, [{ id: 'b', installed: true }]), line);
  assert.equal(packDoneNow(s, line, [{ id: 'a', installed: true }]).text, "'팩' 게임 파일까지 다 받았어요.");
});

// 가져온 모드에서 악성코드 흔적을 찾았다: 원래 런처에도 남아 있어서 사용자가 할 일이 있다 (글은 Rust import_local의 origin_note)
test('원래 런처에 남은 악성 모드는 할 일로 보인다', () => {
  const note = "악성코드 흔적이 있던 모드가 원래 런처의 '팩' 폴더에는 그대로 남아 있어요. 거기서도 지워 주세요.";
  assert.deepEqual(packResultLine(done(null, note), '팩', false), { text: `'팩' 설치를 마쳤어요. ${note}`, bad: true });
});
