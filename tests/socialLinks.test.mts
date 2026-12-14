import test from 'node:test';
import assert from 'node:assert/strict';
import { socialLinks } from '../src/lib/socialLinks.ts';

const kinds = (urls: string[]) => socialLinks(urls).map((s) => s.kind);

test('알려진 소셜 사이트를 종류별로 알아본다', () => {
  assert.deepEqual(
    kinds([
      'https://bsky.app/profile/cobblemon.gg',
      'https://www.twitch.tv/somebody',
      'https://www.patreon.com/someone',
      'https://discord.gg/cobblemongg',
    ]),
    ['discord', 'patreon', 'twitch', 'bluesky'], // 정해진 차례
  );
  assert.deepEqual(kinds(['https://discord.com/invite/abc123', 'https://twitter.com/foo', 'https://ko-fi.com/foo', 'https://www.reddit.com/r/cobblemon/']), ['discord', 'kofi', 'x', 'reddit']);
});

test('종류마다 처음 나온 하나만', () => {
  const r = socialLinks(['https://discord.gg/first', 'https://discord.gg/second']);
  assert.equal(r.length, 1);
  assert.equal(r[0].url, 'https://discord.gg/first');
});

test('유튜브는 채널만, 영상 주소는 거부', () => {
  assert.deepEqual(kinds(['https://www.youtube.com/watch?v=abcdefghijk', 'https://youtu.be/abcdefghijk']), []);
  assert.deepEqual(kinds(['https://www.youtube.com/@cobblemon']), ['youtube']);
});

test('가짜·위험한 주소는 거부', () => {
  for (const bad of [
    'https://discord.com.evil.com/invite/abc123',
    'https://evil.com/discord.gg/abc123',
    'http://discord.gg/abc123',
    'https://user@discord.gg/abc123',
    'https://discord.gg:8443/abc123',
    'https://discord.com/api/webhooks/1/2',
    'javascript:alert(1)',
    'file:///C:/x',
    'not a url',
    'https://www.patreon.com/',
    'https://curseforge.com/minecraft/modpacks/a',
  ]) assert.deepEqual(kinds([bad]), [], bad);
});
