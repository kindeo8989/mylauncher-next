import test from 'node:test';
import assert from 'node:assert/strict';
import { isDiscordHost, isDiscordWidget } from '../src/lib/discordWidget.ts';

test('디스코드 위젯 사진은 통과', () => {
  assert.ok(isDiscordWidget(new URL('https://discordapp.com/api/guilds/1209918081070006394/widget.png?style=banner2')));
  assert.ok(isDiscordWidget(new URL('https://discord.com/api/guilds/1209918081070006394/widget.png')));
});

test('디스코드의 다른 주소·비슷한 서버는 거부', () => {
  for (const bad of [
    'https://discord.com/api/guilds/1209918081070006394/widget.json',
    'https://discord.com/api/guilds/abc/widget.png',
    'https://discord.com/api/webhooks/123456/abc',
    'https://cdn.discordapp.com/attachments/1/2/a.png',
    'https://discord.com.evil.com/api/guilds/1209918081070006394/widget.png',
  ]) assert.equal(isDiscordWidget(new URL(bad)), false, bad);
  assert.equal(isDiscordHost('cdn.discordapp.com'), false);
});
