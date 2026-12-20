// 릴리스 스크립트가 지난 목록/설정을 이어받기 전에 하는 서명 확인(scripts/lib/signed-base.mjs) 시험.
// 가짜(일회용) 열쇠와 가짜 받기만 쓴다. 진짜 열쇠·진짜 주소는 쓰지 않는다.
import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { PUBLIC_KEYS, verifyPrefixed, loadPrevious, inheritEntries, assertOutputSize, defaultSources, REPO, SUPABASE_BASE } from '../scripts/lib/signed-base.mjs';

const MANIFEST_PREFIX = 'MyLauncher-Web manifest';
const CONFIG_PREFIX = 'MyLauncher-Web config';
const pair = crypto.generateKeyPairSync('ed25519');
const KEYS = [pair.publicKey.export({ type: 'spki', format: 'pem' }) as string];
const otherPair = crypto.generateKeyPairSync('ed25519');

function sign(prefix: string, body: Buffer, key = pair.privateKey) {
  const msg = Buffer.from(`${prefix}\n${crypto.createHash('sha512').update(body).digest('hex')}`, 'utf8');
  return `${crypto.sign(null, msg, key).toString('base64')}\n`;
}
function entry(version: string, channel = 'stable', key = pair.privateKey) {
  const sha512 = crypto.createHash('sha512').update(version).digest('hex');
  const sig = crypto.sign(null, Buffer.from(`MyLauncher-Web update\n${version}\n${sha512}`, 'utf8'), key).toString('base64');
  return { version, channel, date: '2026-01-01', size: 10, sha512, sig, mirrors: [] };
}
const json = (o: unknown) => Buffer.from(`${JSON.stringify(o, null, 2)}\n`, 'utf8');
function manifest(seq: number, versions = [entry('1.0.0')]) {
  return json({ schema: 1, seq, updated: 'x', versions });
}

const GH = `https://github.com/${REPO}/releases/download/update-manifest/latest.json`;
const SB = `${SUPABASE_BASE}/latest.json`;
const GH_C = `https://github.com/${REPO}/releases/download/update-manifest/config.json`;
const SB_C = `${SUPABASE_BASE}/config.json`;

type Files = Record<string, Buffer | number | Error>; // 번호는 HTTP 상태, Error는 연결 오류
function fakeFetch(files: Files) {
  return async (url: string) => {
    const f = files[url];
    if (f === undefined) return new Response('', { status: 404 });
    if (f instanceof Error) throw f;
    if (typeof f === 'number') return new Response('', { status: f });
    return new Response(f, { status: 200 });
  };
}
function put(files: Files, url: string, body: Buffer, prefix: string, key = pair.privateKey) {
  files[url] = body;
  files[`${url}.sig`] = Buffer.from(sign(prefix, body, key));
}
async function load(kind: 'manifest' | 'config', files: Files, env: Record<string, string> = {}) {
  const warns: string[] = [];
  const logs: string[] = [];
  const run = () => loadPrevious(kind, { env, fetchImpl: fakeFetch(files) as never, keys: KEYS, log: (m: string) => logs.push(m), warn: (m: string) => warns.push(m) });
  return { run, warns, logs };
}

test('정상: 서명이 맞으면 번호와 내용을 이어받는다', async () => {
  const files: Files = {};
  put(files, GH, manifest(7), MANIFEST_PREFIX);
  put(files, SB, manifest(7), MANIFEST_PREFIX);
  const t = await load('manifest', files);
  const r = await t.run();
  assert.equal(r.seq, 7);
  assert.equal(t.warns.length, 0);
});

test('한 바이트만 바뀌어도 멈춘다', async () => {
  const files: Files = {};
  put(files, GH, manifest(7), MANIFEST_PREFIX);
  const bad = Buffer.from(files[GH] as Buffer);
  bad[bad.length - 3] ^= 1;
  files[GH] = bad;
  await assert.rejects((await load('manifest', files)).run(), /서명이 맞지 않아요/);
});

test('줄바꿈(CRLF)만 바뀌어도 서명이 깨진다', async () => {
  const files: Files = {};
  put(files, GH, manifest(7), MANIFEST_PREFIX);
  files[GH] = Buffer.from((files[GH] as Buffer).toString('utf8').replace(/\n/g, '\r\n'));
  await assert.rejects((await load('manifest', files)).run(), /서명이 맞지 않아요/);
});

test('다른 머리말의 서명(설정 서명을 목록에 씀)은 거부', async () => {
  const files: Files = {};
  put(files, GH, manifest(7), CONFIG_PREFIX);
  await assert.rejects((await load('manifest', files)).run(), /서명이 맞지 않아요/);
});

test('다른 열쇠로 한 서명은 거부', async () => {
  const files: Files = {};
  put(files, GH, manifest(7), MANIFEST_PREFIX, otherPair.privateKey);
  await assert.rejects((await load('manifest', files)).run(), /서명이 맞지 않아요/);
});

test('서명 파일이 없으면 멈춘다', async () => {
  const files: Files = {};
  put(files, GH, manifest(7), MANIFEST_PREFIX);
  delete files[`${GH}.sig`];
  await assert.rejects((await load('manifest', files)).run(), /서명 파일/);
});

test('서명 글자 모양이 틀리면(길이·문자) 거부', () => {
  const body = manifest(1);
  const good = sign(MANIFEST_PREFIX, body).trim();
  assert.equal(verifyPrefixed(MANIFEST_PREFIX, body, good, KEYS), true);
  assert.equal(verifyPrefixed(MANIFEST_PREFIX, body, good.slice(0, 80), KEYS), false);
  assert.equal(verifyPrefixed(MANIFEST_PREFIX, body, `${good}\n${good}`, KEYS), false);
});

test('404: NEW 없이는 멈추고, NEW=1이면 새로 시작', async () => {
  const none = await load('manifest', {});
  await assert.rejects(none.run(), /MANIFEST_NEW=1/);
  const t = await load('manifest', {}, { MANIFEST_NEW: '1' });
  assert.deepEqual(await t.run(), { fresh: true });
  await assert.rejects((await load('config', {})).run(), /CONFIG_NEW=1/);
  assert.deepEqual(await (await load('config', {}, { CONFIG_NEW: '1' })).run(), { fresh: true });
});

test('404인데 예비에 서명 맞는 파일이 있으면: NEW 없이도 NEW=1이어도 멈춘다', async () => {
  const files: Files = {};
  put(files, SB, manifest(9), MANIFEST_PREFIX);
  await assert.rejects((await load('manifest', files)).run(), /번호 9/);
  await assert.rejects((await load('manifest', files, { MANIFEST_NEW: '1' })).run(), /새로 시작하면 그 기록이 사라지므로/);
});

test('주 주소가 나쁘고 예비가 좋으면 멈춘다 (예비로 넘어가지 않음)', async () => {
  const files: Files = {};
  put(files, GH, manifest(5), MANIFEST_PREFIX, otherPair.privateKey);
  put(files, SB, manifest(5), MANIFEST_PREFIX);
  await assert.rejects((await load('manifest', files)).run(), /서명이 맞지 않아요/);
});

test('주 주소 연결 오류·HTTP 오류는 멈춘다', async () => {
  const files: Files = { [GH]: new Error('연결 끊김') };
  put(files, SB, manifest(5), MANIFEST_PREFIX);
  await assert.rejects((await load('manifest', files)).run(), /받지 못했어요/);
  files[GH] = 503;
  await assert.rejects((await load('manifest', files)).run(), /HTTP 503/);
});

test('예비의 번호가 더 크면 예비를 쓰고 알린다', async () => {
  const files: Files = {};
  put(files, GH, manifest(5), MANIFEST_PREFIX);
  put(files, SB, manifest(8), MANIFEST_PREFIX);
  const t = await load('manifest', files);
  const r = await t.run();
  assert.equal(r.seq, 8);
  assert.ok(t.warns.some((w) => w.includes('번호(8)')));
});

test('예비가 나쁘거나 없거나 안 닿으면 경고만 하고 주 주소를 쓴다', async () => {
  for (const sb of ['bad', 'missing', 'net', 'nosig'] as const) {
    const files: Files = {};
    put(files, GH, manifest(5), MANIFEST_PREFIX);
    if (sb === 'bad') put(files, SB, manifest(99), MANIFEST_PREFIX, otherPair.privateKey);
    if (sb === 'net') files[SB] = new Error('안 닿음');
    if (sb === 'nosig') files[SB] = manifest(99);
    const t = await load('manifest', files);
    const r = await t.run();
    assert.equal(r.seq, 5, sb);
    assert.equal(t.warns.length, 1, sb);
  }
});

test('번호가 너무 크거나 정수가 아니면 멈춘다 (서명이 맞아도)', async () => {
  for (const seq of [Number.MAX_SAFE_INTEGER, 1e300, 1.5, -1, '7', null]) {
    const files: Files = {};
    put(files, GH, json({ schema: 1, seq, versions: [] }), MANIFEST_PREFIX);
    await assert.rejects((await load('manifest', files)).run(), /번호\(seq\)/, String(seq));
  }
  const files: Files = {};
  put(files, GH, json({ schema: 2, seq: 1, versions: [] }), MANIFEST_PREFIX);
  await assert.rejects((await load('manifest', files)).run(), /schema/);
});

test('크기 한도: 설정 64KiB, 목록 256KiB를 넘으면 멈춘다', async () => {
  const files: Files = {};
  put(files, GH_C, json({ schema: 1, seq: 1, pad: 'x'.repeat(70 * 1024) }), CONFIG_PREFIX);
  await assert.rejects((await load('config', files)).run(), /너무 커요/);
  const big: Files = {};
  put(big, GH, json({ schema: 1, seq: 1, pad: 'x'.repeat(300 * 1024) }), MANIFEST_PREFIX);
  await assert.rejects((await load('manifest', big)).run(), /너무 커요/);
  assert.throws(() => assertOutputSize('config', Buffer.alloc(64 * 1024 + 1)), /한도/);
  assert.doesNotThrow(() => assertOutputSize('config', Buffer.alloc(64 * 1024)));
});

test('설정도 같은 규칙으로 읽는다', async () => {
  const files: Files = {};
  put(files, GH_C, json({ schema: 1, seq: 3 }), CONFIG_PREFIX);
  put(files, SB_C, json({ schema: 1, seq: 4 }), CONFIG_PREFIX);
  const r = await (await load('config', files)).run();
  assert.equal(r.seq, 4);
  const wrong: Files = {};
  put(wrong, GH_C, json({ schema: 1, seq: 3 }), MANIFEST_PREFIX);
  await assert.rejects((await load('config', wrong)).run(), /서명이 맞지 않아요/);
});

test('끼워 넣은 항목(설치 파일 서명이 틀림)은 멈추고 버전 이름을 알려 준다', () => {
  const evil = { ...entry('9.9.9'), sig: entry('1.2.3').sig };
  assert.throws(() => inheritEntries([entry('1.0.0'), evil], { keys: KEYS }), /9\.9\.9.*서명이 맞지 않아요/);
  const swapped = { ...entry('1.0.0'), sha512: 'a'.repeat(128) };
  assert.throws(() => inheritEntries([swapped], { keys: KEYS }), /1\.0\.0/);
});

test('시험판 서명을 정식으로 속인 항목은 멈춘다', () => {
  const beta = entry('2.0.0-beta.1', 'stable');
  assert.throws(() => inheritEntries([beta], { keys: KEYS }), /2\.0\.0-beta\.1.*정식/);
  // 시험판 채널에 숫자만 있는 버전은 실제 옛 항목에 있어서(1.0.10) 허용한다
  assert.equal(inheritEntries([entry('2.0.0', 'test')], { keys: KEYS }).length, 1);
  assert.throws(() => inheritEntries([entry('2.0.0', 'nightly')], { keys: KEYS }), /채널/);
  assert.throws(() => inheritEntries([{ ...entry('1.0.0'), version: '../1' }], { keys: KEYS }), /버전 모양/);
});

test('MANIFEST_REMOVE로 나쁜 항목을 먼저 빼면 통과하고, 같은 버전 교체도 건너뛴다', () => {
  const evil = { ...entry('9.9.9'), sig: entry('1.2.3').sig };
  const list = [entry('2.0.0-beta.1', 'test'), evil, entry('1.0.0')];
  assert.throws(() => inheritEntries(list, { keys: KEYS }), /9\.9\.9/);
  const kept = inheritEntries(list, { keys: KEYS, remove: new Set(['9.9.9']) });
  assert.deepEqual(kept.map((v: { version: string }) => v.version), ['2.0.0-beta.1', '1.0.0']);
  const kept2 = inheritEntries(list, { keys: KEYS, replace: '9.9.9' });
  assert.equal(kept2.length, 2);
  assert.throws(() => inheritEntries('x' as never, { keys: KEYS }), /목록 모양/);
});

test('MANIFEST_BASE 로컬 파일: 옆의 .sig가 필수, 없는 파일은 멈춤, http는 거부', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'signedbase-'));
  try {
    const file = path.join(dir, 'latest.json');
    const env = { MANIFEST_BASE: file };
    await assert.rejects((await load('manifest', {}, env)).run(), /MANIFEST_NEW=1/);
    fs.writeFileSync(file, manifest(4));
    await assert.rejects((await load('manifest', {}, env)).run(), /서명 파일/);
    fs.writeFileSync(`${file}.sig`, sign(MANIFEST_PREFIX, manifest(4)));
    assert.equal((await (await load('manifest', {}, env)).run()).seq, 4);
    fs.writeFileSync(`${file}.sig`, sign(MANIFEST_PREFIX, manifest(4), otherPair.privateKey));
    await assert.rejects((await load('manifest', {}, env)).run(), /서명이 맞지 않아요/);
    // 파일이 있으면 NEW=1이어도 새로 시작하지 않는다는 뜻은 아님(없을 때만 쓰임): 있는 파일은 그대로 읽음
    assert.throws(() => defaultSources('manifest', { MANIFEST_BASE: 'http://example.com/latest.json' }), /http/);
    const https = defaultSources('config', { CONFIG_BASE: 'https://example.com/config.json' });
    assert.equal(https.length, 1);
    assert.equal(https[0].local, false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('127.0.0.1 서버로 받기: 정상·변조·시간 초과 없이 끝', async () => {
  const http = await import('node:http');
  const good = manifest(11);
  const srv = http.createServer((req, res) => {
    if (req.url === '/latest.json') res.end(good);
    else if (req.url === '/latest.json.sig') res.end(sign(MANIFEST_PREFIX, good));
    else {
      res.statusCode = 404;
      res.end();
    }
  });
  await new Promise<void>((ok) => srv.listen(0, '127.0.0.1', ok));
  const port = (srv.address() as { port: number }).port;
  try {
    // https만 허용하는 규칙 때문에 기본 경로는 못 쓰므로, 같은 받기 함수를 주소 지정으로 부르기 위해 가짜 fetch가 로컬 서버로 전달
    const forward = (url: string) => fetch(url.replace(`https://github.com/${REPO}/releases/download/update-manifest`, `http://127.0.0.1:${port}`));
    const r = await loadPrevious('manifest', { env: {}, fetchImpl: ((u: string) => (u.startsWith('https://github.com') ? forward(u) : Promise.resolve(new Response('', { status: 404 })))) as never, keys: KEYS, log: () => {}, warn: () => {} });
    assert.equal(r.seq, 11);
  } finally {
    srv.close();
  }
});

test('공개키가 앱(update/mod.rs)·sign-update.mjs와 같다', () => {
  const root = path.resolve(import.meta.dirname, '..');
  const b64 = (pem: string) => pem.replace(/-----[A-Z ]+-----|\s/g, '');
  const mine = PUBLIC_KEYS.map(b64);
  const rs = fs.readFileSync(path.join(root, 'src-tauri/src/update/mod.rs'), 'utf8');
  const block = rs.match(/const UPDATE_PUBLIC_KEYS: \[&str; \d+\] = \[([\s\S]*?)\];/)![1];
  const inRust = [...block.matchAll(/"(MCow[A-Za-z0-9+/=]+)"/g)].map((m) => m[1]);
  assert.deepEqual(mine, inRust);
  const js = fs.readFileSync(path.join(root, 'scripts/sign-update.mjs'), 'utf8');
  const inJs = [...js.matchAll(/BEGIN PUBLIC KEY-----\\n([A-Za-z0-9+/=]+)\\n-----END/g)].map((m) => m[1]);
  assert.deepEqual(mine, inJs);
});
