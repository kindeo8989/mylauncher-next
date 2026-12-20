// 소개 글 속 링크 주소 읽기 시험: `node --test`
import test from 'node:test';
import assert from 'node:assert/strict';
import { linkUrl } from '../src/lib/linkUrl.ts';

const CF = 'https://www.curseforge.com/linkout?remoteUrl=';

test('CurseForge가 감싼 링크를 한 번·두 번 감싼 것 모두 푼다', () => {
  assert.equal(linkUrl(`${CF}https%3A%2F%2Fmodrinth.com%2Fa`)?.href, 'https://modrinth.com/a');
  assert.equal(linkUrl(`${CF}https%253a%252f%252fmodrinth.com%252fa`)?.href, 'https://modrinth.com/a');
  assert.equal(linkUrl('/linkout?remoteUrl=https%253a%252f%252fmodrinth.com')?.href, 'https://modrinth.com/');
});

test('풀 수 없는 글자가 든 링크는 오류 없이 버린다', () => {
  for (const bad of ['%25zz', '%25', '%25E0%25A4%25A', '%zz']) assert.equal(linkUrl(CF + bad), null, bad);
});

test('https가 아니거나 계정·포트가 든 주소는 버린다 (감싼 것도)', () => {
  for (const bad of ['javascript:alert(1)', 'http://a.com', 'https://u@a.com', 'https://a.com:8443']) {
    assert.equal(linkUrl(bad), null, bad);
    assert.equal(linkUrl(CF + encodeURIComponent(bad)), null, bad);
    assert.equal(linkUrl(CF + encodeURIComponent(encodeURIComponent(bad))), null, bad);
  }
});
