// 서명된 원격 설정(config.json, config.json.sig)을 만든다. 서버 주소와 모드 설명을 런처 업데이트 없이 바꾸는 파일이다.
// 실행: node scripts/make-remote-config.mjs <비밀키 .pem 경로>
//   원본: remote-config/config.source.json (서버 주소·모드 설명을 여기서 고친다). 결과: dist-release/config.json, config.json.sig
// 번호(seq)는 지금 올라가 있는 설정의 번호 + 1이다 (런처는 더 작은 번호를 거부한다).
//   CONFIG_BASE 환경 변수(로컬 파일 경로 또는 https 주소)로 바꿀 수 있다. 주소가 404면(처음 만들 때) 번호 1에서 시작한다.
// 서명하는 글: "MyLauncher-Web config\n<config.json의 SHA-512(16진수)>" (설치 파일·업데이트 목록 서명과 머리말이 다르다).
// 비밀키는 서명하는 데만 쓰고 화면에 보여 주지 않는다. 서명 뒤에는 앱 안의 공개키로 바로 확인한다.
// 올리는 곳(둘 다): GitHub 고정 릴리스 update-manifest, Supabase 버킷 releases.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const PUBLIC_KEYS = [
  '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAGiJ7GAJ7MeilIcFckK+kBMUaq3QPmbvewWyQ3d4ncHk=\n-----END PUBLIC KEY-----\n',
  '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAilNpPShbqF7WhrSN3ewWAcyi9M/8TRUkuePmOpkI7cY=\n-----END PUBLIC KEY-----\n',
];
const REPO = 'kindeo8989/mylauncher-releases';
const BASE_URL = process.env.CONFIG_BASE || `https://github.com/${REPO}/releases/download/update-manifest/config.json`;

const keyFile = process.argv[2];
if (!keyFile) {
  console.error('사용법: node scripts/make-remote-config.mjs <비밀키 .pem 경로>');
  process.exit(1);
}
const projectDir = path.resolve(import.meta.dirname, '..');
const source = JSON.parse(fs.readFileSync(path.join(projectDir, 'remote-config', 'config.source.json'), 'utf8'));

// 올리기 전에 앱과 같은 규칙으로 미리 검사한다 (앱이 몰래 무시하는 항목이 없게)
const hostRe = /^[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?(\.[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?)+$/;
if (source.server) {
  if (!hostRe.test(String(source.server.host)) || !Number.isInteger(source.server.port) || source.server.port < 1 || source.server.port > 65535) throw new Error('server.host/port가 올바르지 않아요.');
}
const ids = new Set();
for (const m of source.mods || []) {
  if (!/^[a-z0-9][a-z0-9_-]{0,60}$/.test(String(m.id))) throw new Error(`모드 id가 올바르지 않아요: ${m.id}`);
  if (ids.has(m.id)) throw new Error(`모드 id가 겹쳐요: ${m.id}`);
  ids.add(m.id);
  if (!m.name || String(m.name).length > 60) throw new Error(`모드 이름이 비었거나 너무 길어요: ${m.id}`);
  if (m.desc && String(m.desc).length > 200) throw new Error(`모드 설명이 너무 길어요(200자): ${m.id}`);
}
if ((source.mods || []).length > 100) throw new Error('모드는 100개까지예요.');

if (source.curseforgeCdn !== undefined && typeof source.curseforgeCdn !== 'boolean') throw new Error('curseforgeCdn은 true나 false여야 해요.');

// 집 서버(홈 서버 컨트롤의 런처 배포): 컨트롤 앱 "런처 배포" 탭의 목록 주소·공개키·인증서 지문을 그대로 넣는다. 없으면 GitHub 목록만 쓴다.
// 앱(update/config.rs parse_home_server)과 같은 규칙. 하나라도 틀리면 앱이 몰래 무시하므로 여기서 멈춘다.
if (source.homeServer !== undefined) {
  const h = source.homeServer;
  let u;
  try {
    u = new URL(String(h.url));
  } catch {
    throw new Error('homeServer.url이 주소 모양이 아니에요.');
  }
  if (u.protocol !== 'https:' || u.pathname !== '/manifest.json' || u.search || u.hash || u.username || u.password || !hostRe.test(u.hostname)) {
    throw new Error('homeServer.url은 https://집주소:포트/manifest.json 모양이어야 해요.');
  }
  if (!/^MCowBQYDK2VwAyEA[A-Za-z0-9+/]{43}=$/.test(String(h.publicKey))) throw new Error('homeServer.publicKey가 올바르지 않아요 (컨트롤 앱에서 복사한 값).');
  if (!/^[0-9a-f]{64}$/.test(String(h.certSha256))) throw new Error('homeServer.certSha256이 올바르지 않아요 (64자, 소문자 16진수).');
}

let baseSeq = 0;
if (/^https:/.test(BASE_URL)) {
  const res = await fetch(BASE_URL);
  if (res.status === 404) console.log('지난 설정이 없어서 번호 1에서 시작해요 (처음이면 정상).');
  else if (!res.ok) throw new Error(`지난 config.json을 받지 못했어요 (${res.status}). 번호를 이어 갈 수 없어서 멈췄어요.`);
  else baseSeq = (await res.json()).seq || 0;
} else if (fs.existsSync(BASE_URL)) {
  baseSeq = JSON.parse(fs.readFileSync(BASE_URL, 'utf8')).seq || 0;
}

const config = { schema: 1, seq: baseSeq + 1, server: source.server, mods: source.mods || [], curseforgeCdn: source.curseforgeCdn !== false };
if (source.homeServer) config.homeServer = { url: source.homeServer.url, publicKey: source.homeServer.publicKey, certSha256: source.homeServer.certSha256 };
const body = Buffer.from(`${JSON.stringify(config, null, 2)}\n`, 'utf8');
const message = Buffer.from(`MyLauncher-Web config\n${crypto.createHash('sha512').update(body).digest('hex')}`, 'utf8');
const signature = crypto.sign(null, message, crypto.createPrivateKey(fs.readFileSync(path.resolve(keyFile))));
if (!PUBLIC_KEYS.some((pem) => crypto.verify(null, message, crypto.createPublicKey(pem), signature))) {
  throw new Error('이 비밀키는 앱 안의 공개키와 짝이 아니에요. 다른 열쇠를 고른 것 같아요.');
}
const distDir = path.join(projectDir, 'dist-release');
fs.mkdirSync(distDir, { recursive: true });
fs.writeFileSync(path.join(distDir, 'config.json'), body);
fs.writeFileSync(path.join(distDir, 'config.json.sig'), `${signature.toString('base64')}\n`);
console.log(`config.json 만듦: 번호 ${config.seq}, 서버 ${config.server?.host}:${config.server?.port}, 모드 설명 ${config.mods.length}개. 막힌 파일 CDN 받기 ${config.curseforgeCdn ? '켜짐' : '꺼짐'}. 서명 확인 완료.`);
if (config.homeServer) console.log(`집 서버 모드 목록: ${config.homeServer.url} (없거나 닿지 않으면 GitHub 목록)`);
console.log(`GitHub에 올리기: gh release upload update-manifest dist-release/config.json dist-release/config.json.sig --clobber -R ${REPO}`);
console.log('Supabase 버킷 releases에도 올리세요: config.json, config.json.sig');
