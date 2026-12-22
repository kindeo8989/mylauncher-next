// 관리 페이지(admin/news-admin.html)의 공유 코드·링크 읽기가 런처(src-tauri/src/packs/share.rs)와 맞는지 본다.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const html = readFileSync(new URL('../admin/news-admin.html', import.meta.url), 'utf8');
const part = html.match(/\/\/ PACK-CODE-BEGIN[^\n]*\n([\s\S]*?)\/\/ PACK-CODE-END/)![1];
const { encodePack, decodePack, modrinthLink } = new Function(`${part}; return { encodePack, decodePack, modrinthLink };`)();

// share.rs의 admin_page_code_vectors와 같은 값
const VECTORS: [string, string, string, string][] = [
  ['M', '1KVo5zza', 'TZx5yt37', 'ML1-JV6DC-S2WN4-2XU6T-BPRKF-U6BVP-F2DGN-7W'],
  ['C', '1229700', '9272906', 'ML1-IN6DC-MRSHE-3TAMD-4HEZD-OMRZG-A3EW'],
];

test('코드 만들기·읽기가 런처와 같다', () => {
  for (const [letter, project, version, code] of VECTORS) {
    assert.equal(encodePack(letter, project, version), code);
    assert.deepEqual(decodePack(code), { letter, project, version });
    assert.deepEqual(decodePack(`  ${code.toLowerCase().replaceAll('-', '')}\n`), { letter, project, version });
  }
});

test('틀린 코드는 받지 않는다', () => {
  const good = VECTORS[0][3];
  for (const bad of ['', 'ML1-', 'ML1-AAAAA-BBBBB', good.slice(0, -1), good.replace('JV6', 'JV7'), 'ML1-0189!!', 'x'.repeat(500)]) assert.equal(decodePack(bad), null, bad);
  assert.equal(encodePack('X', 'a', 'b'), null);
  assert.equal(encodePack('M', 'a|b', 'c'), null);
});

test('Modrinth 모드팩 링크만 읽는다', () => {
  assert.deepEqual(modrinthLink('https://modrinth.com/modpack/fabulously-optimized/version/16.1.0-alpha.2'), { slug: 'fabulously-optimized', version: '16.1.0-alpha.2' });
  assert.deepEqual(modrinthLink('https://www.modrinth.com/modpack/cobblemon-fabric/versions?g=1.21.1#x'), { slug: 'cobblemon-fabric', version: null });
  for (const bad of ['http://modrinth.com/modpack/a', 'https://modrinth.com.evil.com/modpack/a', 'https://modrinth.com/mod/sodium', 'https://www.curseforge.com/minecraft/modpacks/a', 'modrinth']) assert.equal(modrinthLink(bad), null, bad);
});

test('분류 "모드팩"이 관리 페이지·런처에 모두 있다', () => {
  assert.match(html, /<option>모드팩<\/option>/);
  assert.match(readFileSync(new URL('../src-tauri/src/home/notices.rs', import.meta.url), 'utf8'), /const LABELS[^\n]*"모드팩"/);
});
