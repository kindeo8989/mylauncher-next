import test from 'node:test';
import assert from 'node:assert/strict';
import { afterText, duration, lanes, newTrack, reasonOf, splitWait, stoppedLanes, timeLine, trackLog } from '../src/lib/instances/installTrack.ts';
import { onlyGameFailed } from '../src/lib/instances/packResult.ts';

const started = trackLog(trackLog(newTrack(0), '모드팩: 별빛 왕국 · 마인크래프트 1.20.1 · fabric 0.16.10 · 파일 171개'), ' [게임] 단계: 게임 파일 받는 중');

test('기록 줄에서 파일 수와 게임 단계를 읽고, 다른 줄은 그대로 둔다', () => {
  assert.equal(started.files, 171);
  assert.equal(started.gameStage, '게임 파일 받는 중');
  assert.equal(trackLog(started, '단계: 모드팩 받는 중'), started); // 모드팩 쪽 단계는 게임 단계가 아니다
});

test('둘을 같이 받을 때만 막대 두 개, 차례로 하거나 모르면 없다', () => {
  assert.deepEqual(lanes('모드팩 42% · 게임 28%', started).map((l) => [l.name, l.sub, l.percent]), [['모드팩', '파일 171개', 42], ['게임', '지금 게임 파일 받는 중', 28]]);
  assert.deepEqual(lanes('3.4MB/s · 약 2분 남음', started), []);
  assert.deepEqual(lanes('', started), []);
  assert.deepEqual(lanes('복사 10% · 게임 100%', newTrack(0)).map((l) => [l.name, l.sub]), [['파일 복사', ''], ['게임', '다 받았어요']]);
  // 모드가 하나도 없는 모드팩: 0%에 머무는 막대를 보이지 않는다
  assert.deepEqual(lanes('모드팩 0% · 게임 28%', { ...started, files: 0 }).map((l) => l.key), ['game']);
});

test('인터넷을 기다리는 동안에도 막대 두 개는 그대로 있다', () => {
  const detail = '인터넷 연결을 기다리는 중 · 모드팩 42% · 게임 28%';
  assert.deepEqual(lanes(detail, started), lanes('모드팩 42% · 게임 28%', started));
  assert.equal(lanes(detail, started).length, 2);
  assert.deepEqual(splitWait(detail), { waiting: true, rest: '모드팩 42% · 게임 28%' });
  assert.deepEqual(splitWait('인터넷 연결을 기다리는 중'), { waiting: true, rest: '' });
  assert.deepEqual(splitWait('3.4MB/s'), { waiting: false, rest: '3.4MB/s' });
});

test('멈춘 막대: 못 받은 파일 수를 적고, 다 받은 쪽은 멈췄다고 하지 않는다', () => {
  const at = (d: string) => lanes(d, started);
  assert.deepEqual(stoppedLanes(at('모드팩 42% · 게임 28%'), '파일 2개를 받지 못했어요 (a.jar)').map((l) => [l.sub, l.bad]), [['파일 2개를 못 받았어요', true], ['같이 멈췄어요', false]]);
  assert.deepEqual(stoppedLanes(at('모드팩 42% · 게임 100%'), '디스크 공간이 모자라요').map((l) => l.sub), ['멈췄어요', '다 받았어요']);
});

test('시간: 받은 것이 없으면 "받은 지"를 적지 않고, 모드 로더를 까는 동안에도 멈춘 것처럼 보이지 않는다', () => {
  const both = lanes('모드팩 42% · 게임 28%', started);
  assert.equal(timeLine(started, 72_000, '모드팩과 게임 받는 중', both), '시작한 지 1분 12초');
  assert.equal(timeLine({ ...started, lastAt: 70_000 }, 72_000, '모드팩과 게임 받는 중', both), '시작한 지 1분 12초 · 마지막으로 받은 지 2초');
  // 받는 중에 오래 조용하면 그 시간이 그대로 늘어난다
  assert.equal(timeLine({ ...started, lastAt: 12_000 }, 72_000, '모드팩과 게임 받는 중', both), '시작한 지 1분 12초 · 마지막으로 받은 지 1분');
  const loader = { ...started, gameStage: '모드 로더 설치 중', lastAt: 10_000 };
  assert.equal(timeLine(loader, 72_000, '모드팩과 게임 받는 중', lanes('모드팩 100% · 게임 75%', loader)), '시작한 지 1분 12초');
  assert.equal(timeLine({ ...started, lastAt: 10_000 }, 72_000, '모드팩 설정 파일을 푸는 중', []), '시작한 지 1분 12초');
  assert.deepEqual([0, 59_999, 60_000, 3_600_000, 3_660_000].map(duration), ['0초', '59초', '1분', '1시간', '1시간 1분']);
});

test('실패 글: 새로 설치와 업데이트가 다르고, 되돌렸다는 말은 한 번만', () => {
  assert.match(afterText('removed', false), /모드는 새로 받고, 게임 파일은 받아 둔 것/);
  assert.match(afterText('restored', true), /되돌려 놓았어요.*월드는 그대로/);
  assert.match(afterText('partial', true), /일부만 바뀌었을 수/);
  assert.match(afterText('none', true), /바꾸지 않았어요/);
  assert.match(afterText('none', false), /만든 것이 없어요/);
  assert.equal(reasonOf('마지막 오류: 연결이 끊겼어요 (업데이트 전 상태로 되돌려 놓았어요.)'), '마지막 오류: 연결이 끊겼어요');
  assert.equal(reasonOf('파일 1개를 받지 못했어요 (a b.jar). 마지막 오류: a b.jar 받기 실패: 연결 실패: client error (Connect)'), '파일 1개를 받지 못했어요 (a b.jar). 마지막 오류: 연결 실패');
});

test('게임 파일만 못 받은 것만 [다시 시도]로 이어받는다 (취소·가져오기 여러 개는 아니다)', () => {
  assert.equal(onlyGameFailed('모드팩은 넣었어요. 게임 파일은 받지 못했어요. 플레이를 누르면 이어서 받아요. (연결)'), true);
  assert.equal(onlyGameFailed('모드팩은 업데이트했어요. 게임 파일은 받지 못했어요. 플레이를 누르면 이어서 받아요. (연결)'), true);
  assert.equal(onlyGameFailed('모드팩은 넣었어요. 게임 파일 받기는 취소했어요. 플레이를 누르면 이어서 받아요.'), true);
  assert.equal(onlyGameFailed('파일은 가져왔어요. 게임 파일 받기는 취소했어요. 플레이를 누르면 이어서 받아요.'), true);
  assert.equal(onlyGameFailed('둘째: 파일은 가져왔어요. 게임 파일은 받지 못했어요.'), false);
  assert.equal(onlyGameFailed(null), false);
});
