import test from 'node:test';
import assert from 'node:assert/strict';
import { cleanSplashImage } from '../src/lib/settings/launchLook.ts';

test('시작 화면 그림: 우리 홈 배경 통로 주소만', () => {
  assert.equal(cleanSplashImage('http://mlbg.localhost/abc.webp'), 'http://mlbg.localhost/abc.webp');
  for (const v of ['https://evil.example/a.png', 'http://mlbg.localhost.evil.com/a', 'javascript:alert(1)', 'data:image/png;base64,AAAA', 'http://mlbg.localhost/', 'http://mlbg.localhost/a b', null, 5, 'http://mlbg.localhost/' + 'a'.repeat(600)]) assert.equal(cleanSplashImage(v), null);
});
