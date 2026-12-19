import test from 'node:test';
import assert from 'node:assert/strict';
import { explainStartError } from '../src/lib/play/startError.ts';
import { friendlyError, friendlyResult } from '../src/lib/friendlyError.ts';

test('시작 오류: "받기 실패"가 붙어도 디스크·권한 문제는 인터넷 탓으로 하지 않는다', () => {
  assert.match(explainStartError('a.jar 받기 실패: 디스크 공간이 부족합니다. (os error 112)').reason, /디스크/);
  assert.equal(explainStartError('a.jar 받기 실패: 액세스가 거부되었습니다. (os error 5)').retry, false);
  assert.match(explainStartError('a.jar 받기 실패: 받은 파일의 지문(sha1)이 맞지 않아요').reason, /깨져/);
  assert.match(explainStartError('a.jar 받기 실패: 연결 실패: dns error').reason, /인터넷/);
  assert.match(explainStartError('a.jar 받기 실패: HTTP 503').reason, /불안정/);
  assert.equal(explainStartError('a.jar 받기 실패: 알 수 없음').retry, true);
  assert.match(explainStartError('로그인이 만료됐어요').reason, /로그인/);
});

test('기술 문구를 쉬운 말로 바꾸고 앞 문장과 번호는 남긴다', () => {
  assert.equal(friendlyError('저장하지 못했어요: 액세스가 거부되었습니다. (os error 5)'), '저장하지 못했어요: 이 파일이나 폴더를 바꿀 권한이 없어요. 다른 프로그램이 쓰고 있거나 백신이 막았을 수 있어요 (오류 5)');
  assert.equal(friendlyError('연결 실패: dns error: failed to lookup'), '인터넷에 연결하지 못했어요. 연결을 확인해 주세요');
  assert.match(friendlyError('목록을 못 읽었어요: HTTP 429'), /요청이 너무 많아요.*\(429\)/);
  assert.equal(friendlyError('이상한 것 (os error 9999)'), '이상한 것 (os error 9999)');
  assert.equal(friendlyError('이름을 입력해 주세요.'), '이름을 입력해 주세요.');
  assert.deepEqual(friendlyResult({ ok: true, list: [1] }), { ok: true, list: [1] });
  assert.equal(friendlyResult(null), null);
});
