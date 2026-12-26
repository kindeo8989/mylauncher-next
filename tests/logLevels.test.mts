// 로그·충돌 보고서의 줄이 경고·오류인지 (src/lib/logLevels.ts)
import test from 'node:test';
import assert from 'node:assert/strict';
import { levels } from '../src/lib/logLevels.ts';

test('충돌 보고서: [ERROR] 표시가 없어도 오류 이름으로 시작하는 줄과 그 아래 줄은 오류', () => {
  const l = ['---- Minecraft Crash Report ----', 'Description: Rendering screen', '', 'java.lang.NullPointerException: x is null', '\tat a.b.C.d(C.java:1)', '\t... 12 more', 'Caused by: java.io.IOException: y', '\tat e.f(G.java:2)', '', 'A detailed walkthrough of the error:'];
  assert.deepEqual(levels(l), ['', '', '', 'error', 'error', 'error', 'error', 'error', '', '']);
});

test('게임 로그: 표시를 따르고, 경고 뒤의 오류 이름 줄은 경고 그대로', () => {
  const l = ['[12:00:00] [main/INFO]: Error count 0', '[12:00:01] [main/WARN]: 느려요', 'java.lang.Exception: z', '\tat a.b(C.java:1)', '[12:00:02] [main/ERROR]: 깨짐', '[12:00:03] [main/INFO]: 됐어요', 'Errors: 0'];
  assert.deepEqual(levels(l), ['', 'warn', 'warn', 'warn', 'error', '', '']);
});
