// 릴리스 스크립트(make-manifest·make-remote-config)가 "지난 목록/설정"을 이어받을 때 쓰는 확인 모음.
// 올라가 있는 파일을 서명 확인 없이 믿고 진짜 열쇠로 다시 서명하면, 파일을 바꿔 둔 사람의 내용까지 서명해 준다. 그래서
//   1) 지난 파일의 서명을 앱과 같은 규칙으로 먼저 확인하고(앱의 update/manifest.rs verify_prefixed),
//   2) 서명이 맞은 뒤에만 JSON을 읽고, 3) 하나라도 어긋나면 멈춘다. 이 모듈은 비밀키를 다루지 않는다.
// 순수 함수만 있다 (불러와도 아무 일도 안 한다). 시험이 가짜 열쇠·가짜 받기(fetchImpl)를 넣을 수 있게 매개변수로 받는다.
// 공개키는 앱(src-tauri/src/update/mod.rs)·sign-update.mjs와 같아야 한다 (시험이 본다).
import crypto from 'node:crypto';
import fs from 'node:fs';

export const PUBLIC_KEYS = [
  '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAGiJ7GAJ7MeilIcFckK+kBMUaq3QPmbvewWyQ3d4ncHk=\n-----END PUBLIC KEY-----\n',
  '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAilNpPShbqF7WhrSN3ewWAcyi9M/8TRUkuePmOpkI7cY=\n-----END PUBLIC KEY-----\n',
];

export const REPO = 'kindeo8989/mylauncher-releases';
export const SUPABASE_BASE = 'https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases';
export const VERSION_PATTERN = /^\d{1,6}\.\d{1,6}\.\d{1,6}(-[0-9A-Za-z.]{1,30})?$/;
export const MAX_SIG_BYTES = 1024;
export const MAX_ENTRIES = 300;
const FETCH_TIMEOUT_MS = 20000;

// 종류별 규칙. 크기 한도는 앱과 같다 (앱 manifest.rs MAX_MANIFEST_BYTES, config.rs MAX_CONFIG_BYTES).
export const KINDS = {
  manifest: { file: 'latest.json', prefix: 'MyLauncher-Web manifest', maxBytes: 256 * 1024, baseEnv: 'MANIFEST_BASE', newEnv: 'MANIFEST_NEW', label: '업데이트 목록(latest.json)' },
  config: { file: 'config.json', prefix: 'MyLauncher-Web config', maxBytes: 64 * 1024, baseEnv: 'CONFIG_BASE', newEnv: 'CONFIG_NEW', label: '원격 설정(config.json)' },
};

// 앱의 verify_prefixed와 같은 규칙: 글자 모양 확인 → "<머리말>\n<본문 SHA-512 16진수>"에 대한 Ed25519 서명 확인.
// 본문은 받은 그대로의 바이트다 (줄바꿈 하나만 달라도 틀린 것으로 본다).
export function verifyPrefixed(prefix, bodyBytes, sigText, keys = PUBLIC_KEYS) {
  const text = String(sigText).trim();
  if (!/^[A-Za-z0-9+/]{86}==$/.test(text)) return false;
  const sig = Buffer.from(text, 'base64');
  if (sig.length !== 64) return false;
  const msg = Buffer.from(`${prefix}\n${crypto.createHash('sha512').update(bodyBytes).digest('hex')}`, 'utf8');
  return keys.some((pem) => {
    try {
      return crypto.verify(null, msg, crypto.createPublicKey(pem), sig);
    } catch {
      return false;
    }
  });
}

// 서명이 이미 맞은 본문을 읽고 모양을 확인한다. seq는 0 이상의 안전한 정수이고, +1도 안전해야 한다.
export function parseSignedBody(kind, bodyBytes) {
  const spec = KINDS[kind];
  if (bodyBytes.length > spec.maxBytes) throw new Error(`${spec.label}가 너무 커요 (${spec.maxBytes}바이트 넘음).`);
  let json;
  try {
    json = JSON.parse(bodyBytes.toString('utf8'));
  } catch {
    throw new Error(`지난 ${spec.file}를 읽지 못했어요 (JSON이 아니에요).`);
  }
  if (!json || typeof json !== 'object' || Array.isArray(json)) throw new Error(`지난 ${spec.file}의 모양이 올바르지 않아요.`);
  if (json.schema !== 1) throw new Error(`지난 ${spec.file}의 형식(schema)이 1이 아니에요.`);
  if (!Number.isSafeInteger(json.seq) || json.seq < 0 || !Number.isSafeInteger(json.seq + 1)) {
    throw new Error(`지난 ${spec.file}의 번호(seq)가 이상해요 (${String(json.seq)}). 올라가 있는 파일이 바뀌었는지 확인하세요.`);
  }
  return json;
}

// 만든 파일이 앱이 받는 한도를 넘으면 쓰지 않는다 (앱이 거부하는 파일을 올리지 않게).
export function assertOutputSize(kind, body) {
  const spec = KINDS[kind];
  if (body.length > spec.maxBytes) throw new Error(`만든 ${spec.file}가 앱이 받는 한도(${spec.maxBytes}바이트)보다 커요 (${body.length}바이트). 올리지 않고 멈췄어요. 항목을 줄이세요.`);
}

// 받기: 404면 null, 그 밖의 오류·너무 큼·시간 초과는 오류. 크기는 받으면서 센다.
async function fetchBytes(url, maxBytes, fetchImpl, label) {
  let res;
  try {
    res = await fetchImpl(url, { signal: AbortSignal.timeout(FETCH_TIMEOUT_MS), redirect: 'follow' });
  } catch (e) {
    throw new Error(`${label}을(를) 받지 못했어요 (${e?.name === 'TimeoutError' ? '시간 초과' : e?.cause?.code || e?.message || '연결 오류'}). 인터넷을 확인하고 다시 하세요.`);
  }
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`${label}을(를) 받지 못했어요 (HTTP ${res.status}). 잠시 뒤 다시 하세요.`);
  const tooBig = () => new Error(`${label}이(가) 너무 커요 (${maxBytes}바이트 넘음).`);
  const declared = Number(res.headers?.get?.('content-length'));
  if (Number.isFinite(declared) && declared > maxBytes) throw tooBig();
  try {
    if (!res.body?.getReader) {
      const buf = Buffer.from(await res.arrayBuffer());
      if (buf.length > maxBytes) throw tooBig();
      return buf;
    }
    const chunks = [];
    let got = 0;
    const reader = res.body.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      got += value.length;
      if (got > maxBytes) {
        await reader.cancel().catch(() => {});
        throw tooBig();
      }
      chunks.push(Buffer.from(value));
    }
    return Buffer.concat(chunks);
  } catch (e) {
    if (e.message.includes('너무 커요')) throw e;
    throw new Error(`${label}을(를) 끝까지 받지 못했어요 (${e?.name === 'TimeoutError' ? '시간 초과' : e?.message || '연결 오류'}).`);
  }
}

// 한 곳에서 (본문, 서명)을 받는다. 본문이 없으면 { missing: true }. 본문은 있는데 서명이 없으면 오류.
async function readSource(spec, src, fetchImpl) {
  const label = src.name;
  if (src.local) {
    let body = null;
    if (fs.existsSync(src.url)) {
      body = fs.readFileSync(src.url);
      if (body.length > spec.maxBytes) throw new Error(`${label}이(가) 너무 커요 (${spec.maxBytes}바이트 넘음).`);
    }
    if (!body) return { missing: true };
    if (!fs.existsSync(`${src.url}.sig`)) throw new Error(`${label}에 서명 파일(${spec.file}.sig)이 없어요. 같은 폴더에 .sig를 두세요. 서명 없는 파일은 이어받지 않아요.`);
    const sig = fs.readFileSync(`${src.url}.sig`);
    if (sig.length > MAX_SIG_BYTES) throw new Error(`${label}의 서명 파일이 너무 커요.`);
    return { body, sig: sig.toString('utf8') };
  }
  const body = await fetchBytes(src.url, spec.maxBytes, fetchImpl, label);
  if (!body) return { missing: true };
  const sig = await fetchBytes(`${src.url}.sig`, MAX_SIG_BYTES, fetchImpl, `${label}의 서명(.sig)`);
  if (!sig) throw new Error(`${label}에 서명 파일(.sig)이 없어요. 올라가 있는 파일이 바뀌었을 수 있어요. 서명 없는 파일은 이어받지 않아요.`);
  return { body, sig: sig.toString('utf8') };
}

// 받은 것의 서명을 확인하고 읽는다. 틀리면 오류.
async function loadVerified(kind, src, fetchImpl, keys) {
  const spec = KINDS[kind];
  const raw = await readSource(spec, src, fetchImpl);
  if (raw.missing) return { missing: true };
  if (!verifyPrefixed(spec.prefix, raw.body, raw.sig, keys)) {
    throw new Error(`${src.name}의 서명이 맞지 않아요. 올라가 있는 ${spec.file}가 바뀌었을 수 있어요.`);
  }
  return { json: parseSignedBody(kind, raw.body) };
}

// 받을 곳 정하기. 기본: GitHub(주) + Supabase(예비). 환경 변수 *_BASE가 있으면 그 한 곳만 쓴다.
export function defaultSources(kind, env = process.env) {
  const spec = KINDS[kind];
  const override = env[spec.baseEnv];
  if (override) {
    if (/^http:/i.test(override)) throw new Error(`${spec.baseEnv}에 http:// 주소는 쓸 수 없어요 (https만).`);
    const local = !/^https:/i.test(override);
    return [{ name: `${spec.baseEnv}로 지정한 ${spec.file}`, url: override, local, primary: true }];
  }
  return [
    { name: `GitHub의 ${spec.file}`, url: `https://github.com/${REPO}/releases/download/update-manifest/${spec.file}`, local: false, primary: true },
    { name: `Supabase의 ${spec.file}`, url: `${SUPABASE_BASE}/${spec.file}`, local: false, primary: false },
  ];
}

// 지난 파일 불러오기. 돌려주는 값: { json, seq, from } 또는 { fresh: true } (NEW 환경 변수로 허락했고 어디에도 없을 때만).
// 규칙: 주 주소에 문제가 있으면 멈춤, 예비 주소는 경고만, 둘 중 번호가 큰 쪽을 씀.
export async function loadPrevious(kind, { env = process.env, fetchImpl = fetch, keys = PUBLIC_KEYS, log = console.log, warn = console.warn } = {}) {
  const spec = KINDS[kind];
  const sources = defaultSources(kind, env);
  const allowNew = env[spec.newEnv] === '1';
  const found = [];
  let primaryMissing = false;
  for (const src of sources) {
    if (src.primary) {
      // 주 주소: 받기·서명·모양 어느 것이든 틀리면 그대로 오류(멈춤)
      const r = await loadVerified(kind, src, fetchImpl, keys);
      if (r.missing) primaryMissing = true;
      else found.push({ src, json: r.json });
    } else {
      // 예비 주소: 없거나 틀리면 경고하고 무시
      try {
        const r = await loadVerified(kind, src, fetchImpl, keys);
        if (r.missing) warn(`경고: ${src.name}이(가) 없어요. 예비 주소는 무시하고 계속해요.`);
        else found.push({ src, json: r.json });
      } catch (e) {
        warn(`경고: ${e.message} 예비 주소는 무시하고 계속해요.`);
      }
    }
  }
  if (primaryMissing) {
    const alt = found[0];
    if (!allowNew) {
      throw new Error(`${sources[0].name}이(가) 없어요 (404). 처음 만드는 게 맞다면 ${spec.newEnv}=1을 붙여 다시 하세요. 아니라면 GitHub 고정 릴리스 update-manifest를 확인하세요. 모르고 새로 시작하면 지난 기록이 사라져요.` + (alt ? ` (참고: ${alt.src.name}에는 서명이 맞는 번호 ${alt.json.seq}짜리가 있어요.)` : ''));
    }
    if (alt) throw new Error(`${spec.newEnv}=1을 붙였지만 ${alt.src.name}에 서명이 맞는 지난 파일(번호 ${alt.json.seq})이 있어요. 새로 시작하면 그 기록이 사라지므로 멈췄어요. ${spec.newEnv}를 빼고 하세요.`);
    log(`지난 ${spec.file}가 없어서 새로 시작해요 (${spec.newEnv}=1로 허락함).`);
    return { fresh: true };
  }
  if (!found.length) throw new Error(`지난 ${spec.file}를 찾지 못했어요.`);
  let best = found[0];
  for (const f of found) if (f.json.seq > best.json.seq) best = f;
  if (best !== found[0]) warn(`알림: ${best.src.name}의 번호(${best.json.seq})가 ${found[0].src.name}의 번호(${found[0].json.seq})보다 커서 그쪽을 이어받아요. (주 주소가 예전 파일로 되돌려졌을 수 있어요. 확인해 보세요.)`);
  log(`지난 ${spec.file} 서명 확인 완료: ${best.src.name}, 번호 ${best.json.seq}.`);
  return { json: best.json, seq: best.json.seq, from: best.src.name };
}

// 이어받을 항목 걸러내기(업데이트 목록 전용).
// 순서: ① 빼기(MANIFEST_REMOVE)·같은 버전 교체 대상을 먼저 빼고 ② 남은 항목을 하나씩 확인. 나쁜 항목이 있으면 그 버전 이름과 함께 오류.
// 이유: 서명이 맞는 목록 안에도 예전에 몰래 끼어든 항목이 있을 수 있다. 확인 항목은 설치 파일 서명, 버전 모양, 채널.
export function inheritEntries(versions, { replace, remove = new Set(), keys = PUBLIC_KEYS } = {}) {
  if (!Array.isArray(versions)) throw new Error('지난 목록의 versions가 목록 모양이 아니에요.');
  const kept = versions.filter((v) => !(v && (v.version === replace || remove.has(v.version))));
  if (kept.length > MAX_ENTRIES) throw new Error(`지난 목록의 항목이 ${MAX_ENTRIES}개를 넘어요.`);
  const fix = '고치려면 MANIFEST_REMOVE=버전 으로 그 항목을 빼고 다시 하세요.';
  for (const v of kept) {
    const name = v && typeof v.version === 'string' ? v.version : String(v?.version);
    if (!v || typeof v !== 'object' || typeof v.version !== 'string' || !VERSION_PATTERN.test(v.version)) throw new Error(`지난 목록에 버전 모양이 이상한 항목이 있어요: ${name}. ${fix}`);
    if (v.channel !== 'stable' && v.channel !== 'test') throw new Error(`지난 목록의 ${name} 항목 채널이 이상해요 (${String(v.channel)}). ${fix}`);
    if (v.channel === 'stable' && v.version.includes('-')) throw new Error(`지난 목록의 ${name} 항목이 정식(stable)인데 시험판 버전 모양이에요. ${fix}`);
    if (typeof v.sha512 !== 'string' || !/^[0-9a-f]{128}$/.test(v.sha512)) throw new Error(`지난 목록의 ${name} 항목 지문(sha512)이 이상해요. ${fix}`);
    if (typeof v.sig !== 'string' || !/^[A-Za-z0-9+/]{86}==$/.test(v.sig.trim())) throw new Error(`지난 목록의 ${name} 항목 서명 모양이 이상해요. ${fix}`);
    const msg = Buffer.from(`MyLauncher-Web update\n${v.version}\n${v.sha512}`, 'utf8');
    const sig = Buffer.from(v.sig.trim(), 'base64');
    const ok = keys.some((pem) => {
      try {
        return crypto.verify(null, msg, crypto.createPublicKey(pem), sig);
      } catch {
        return false;
      }
    });
    if (!ok) throw new Error(`지난 목록의 ${name} 항목 설치 파일 서명이 맞지 않아요. 몰래 바뀐 항목일 수 있어요. ${fix}`);
  }
  return kept;
}
