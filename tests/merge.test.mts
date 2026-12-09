import test from 'node:test';
import assert from 'node:assert/strict';
import { maybeAnimated, mergeHits, mergeVersions, sameProject, totalDownloads, versionCore } from '../src/pages/find/merge.ts';

const hit = (provider: string, id: string, title: string, author: string, downloads = 0, description = '') => ({ provider, id, title, author, downloads, description, icon: null }) as never;

test('이름과 만든 사람이 같으면 같은 것 (대소문자·기호·뒤 숫자 무시)', () => {
  assert.equal(sameProject(hit('modrinth', 'a', 'Prominence™ II: Hasturian Era', 'ElocinDev'), hit('curseforge', '1', 'Prominence II Hasturian Era', 'elocindev')), true);
  assert.equal(sameProject(hit('modrinth', 'a', 'Sodium', 'jellysquid3'), hit('curseforge', '1', 'Sodium', 'JellySquid')), true);
});
test('만든 사람이 달라도 설명이 똑같으면 같은 것', () => {
  const d = '85+ New mobs with stylistic quality above the default game.';
  assert.equal(sameProject(hit('modrinth', 'a', "Alex's Mobs", 'AlexModGuy', 0, d), hit('curseforge', '1', "Alex's Mobs", 'sbom_xela', 0, d)), true);
});
test('이름만 같고 만든 사람·설명이 다르면 다른 것, 같은 사이트끼리도 다른 것', () => {
  assert.equal(sameProject(hit('modrinth', 'a', 'Create', 'simibubi', 0, 'x'), hit('curseforge', '1', 'Create', 'someone', 0, 'y')), false);
  assert.equal(sameProject(hit('modrinth', 'a', 'Create', 'simibubi'), hit('modrinth', 'b', 'Create', 'simibubi')), false);
  assert.equal(sameProject(hit('ftb', 'a', 'Create', 'simibubi'), hit('curseforge', 'b', 'Create', 'simibubi')), false);
});
test('합치면 Modrinth가 남고 CurseForge는 alt, 자리는 처음 나온 곳', () => {
  const list = mergeHits([hit('curseforge', '1', 'Create', 'simibubi', 100), hit('modrinth', 'x', 'JEI', 'mezz', 5)], [hit('modrinth', 'c', 'Create', 'simibubi', 30)]);
  assert.equal(list.length, 2);
  assert.equal(list[0].provider, 'modrinth');
  assert.equal(list[0].id, 'c');
  assert.deepEqual(list[0].alt, { provider: 'curseforge', id: '1', downloads: 100 });
  assert.equal(totalDownloads(list[0]), 130);
});
test('합칠 때 다른 쪽만 움직이는 그림이면 그 그림을 쓴다', () => {
  const withIcon = (h: object, icon: string | null) => ({ ...h, icon }) as never;
  const mr = withIcon(hit('modrinth', 'a', 'Prominence II', 'ElocinDev'), 'https://cdn.modrinth.com/data/a/icon.webp');
  const cf = withIcon(hit('curseforge', '1', 'Prominence II', 'ElocinDev'), 'https://media.forgecdn.net/avatars/1969/863/639217114177376898.webp');
  assert.equal(mergeHits([], [mr, cf])[0].icon, 'https://media.forgecdn.net/avatars/1969/863/639217114177376898.webp');
  const cfThumb = withIcon(hit('curseforge', '1', 'Prominence II', 'ElocinDev'), 'https://media.forgecdn.net/avatars/thumbnails/1/2/256/256/x.png');
  assert.equal(mergeHits([], [mr, cfThumb])[0].icon, 'https://cdn.modrinth.com/data/a/icon.webp');
  const mrGif = withIcon(hit('modrinth', 'a', 'Prominence II', 'ElocinDev'), 'https://cdn.modrinth.com/data/a/icon.gif');
  assert.equal(mergeHits([], [cf, mrGif])[0].icon, 'https://cdn.modrinth.com/data/a/icon.gif');
  assert.equal(maybeAnimated('https://media.forgecdn.net/avatars/thumbnails/1/2/256/256/x.webp'), false);
});
test('이어 받은 쪽에 이미 합친 것이 또 와도 두 번 넣지 않는다', () => {
  const once = mergeHits([], [hit('modrinth', 'c', 'Create', 'simibubi'), hit('curseforge', '1', 'Create', 'simibubi')]);
  const again = mergeHits(once, [hit('curseforge', '1', 'Create', 'simibubi'), hit('modrinth', 'c', 'Create', 'simibubi')]);
  assert.equal(again.length, 1);
});

const v = (id: string, number: string, mc: string[], loaders: string[], date: string, sha1: string | null = null, type = 'release') => ({ id, name: number, number, mc, loaders, date, type, sha1 });

test('버전 번호 알맹이: 마인크래프트 버전과 앞 글자는 뺀다', () => {
  assert.equal(versionCore(v('a', 'mc26.3-0.9.4-fabric', ['26.3'], [], '')), '0.9.4');
  assert.equal(versionCore(v('a', 'Sodium 0.9.4 for Fabric 26.3', ['26.3'], [], '')), '0.9.4');
  assert.equal(versionCore(v('a', 'Sodium 0.9.4-beta.3 for Fabric 26.3', ['26.3'], [], '')), '0.9.4-beta-3');
  assert.equal(versionCore(v('a', 'mc26.3-0.9.4-beta.3-neoforge', ['26.3'], [], '')), '0.9.4-beta-3');
  assert.equal(versionCore(v('a', 'Create 6.0.10 for mc1.21.1', ['1.21.1'], [], '')), '6.0.10');
  assert.equal(versionCore(v('a', '6.0.10+mc1.21.1', ['1.21.1'], [], '')), '6.0.10');
  assert.equal(versionCore(v('a', 'Prominence™ II Hasturian Era v4.1.11', ['1.20.1'], [], '')), '4.1.11');
  assert.equal(versionCore(v('a', '15', ['1.20.1'], [], '')), '');
});
test('지문이 같으면 한 줄, 번호가 같아도 로더가 다르면 따로', () => {
  const rows = mergeVersions({
    modrinth: [v('m1', 'mc26.3-0.9.4-fabric', ['26.3'], ['fabric'], '2026-12-07', 'aa'), v('m2', 'mc26.3-0.9.4-neoforge', ['26.3'], ['neoforge'], '2026-12-07', 'bb')],
    curseforge: [v('c1', 'Sodium 0.9.4 for NeoForge 26.3', ['26.3'], ['neoforge'], '2026-12-07', 'BB'), v('c2', 'Sodium 0.9.4 for Fabric 26.3', ['26.3'], ['fabric'], '2026-12-07', 'zz')],
  });
  assert.equal(rows.length, 2);
  assert.equal(rows.find((r) => r.modrinth?.id === 'm2')?.curseforge?.id, 'c1'); // 지문
  assert.equal(rows.find((r) => r.modrinth?.id === 'm1')?.curseforge?.id, 'c2'); // 번호·로더
});
test('모드팩: 번호가 같고 날이 가까우면 한 줄, 한쪽에만 있는 것은 그쪽만', () => {
  const rows = mergeVersions({
    modrinth: [v('m1', 'v4.1.11', ['1.20.1'], ['fabric'], '2026-12-04')],
    curseforge: [v('c1', 'Prominence™ II Hasturian Era v4.1.11', ['1.20.1'], ['fabric'], '2026-12-03'), v('c0', 'Prominence™ II Hasturian Era v3.9.2', ['1.19.2'], ['fabric'], '2024-01-01')],
  });
  assert.deepEqual(
    rows.map((r) => [r.modrinth?.id, r.curseforge?.id]),
    [
      ['m1', 'c1'],
      [undefined, 'c0'],
    ],
  );
});
test('번호가 같아도 올린 날이 한참 다르면 합치지 않는다', () => {
  const rows = mergeVersions({ modrinth: [v('m1', '1.0.0', ['1.20.1'], [], '2026-01-01')], curseforge: [v('c1', 'Mod 1.0.0', ['1.20.1'], [], '2025-01-01')] });
  assert.equal(rows.length, 2);
});
