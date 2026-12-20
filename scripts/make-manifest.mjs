// 서명된 업데이트 목록(latest.json)과 그 서명(latest.json.sig)을 만든다.
// 실행: node scripts/make-manifest.mjs <비밀키 .pem 경로> <버전> [stable|test]
//   - 먼저 npm run sign-update 로 dist-release의 설치 파일과 .sig를 만들어 둔다.
//   - 채널을 안 쓰면 test(시험판)다. 정식으로 낼 때만 stable을 명시한다 (자동 업데이트는 stable만 받는다).
// 지난 목록은 고정 릴리스(update-manifest)의 latest.json을 받아 이번 버전을 넣고(같은 버전이면 바꿈) 번호(seq)를 1 올린다.
//   받은 지난 목록은 **서명을 먼저 확인**한다 (scripts/lib/signed-base.mjs). 서명이 없거나 틀리면, 주 주소(GitHub)를 못 받으면 멈춘다.
//   받을 곳: GitHub(주) + Supabase(예비). 예비가 없거나 틀리면 경고만 하고, 예비의 번호가 더 크면 그쪽을 이어받는다.
//   이어받는 항목마다 설치 파일 서명·버전 모양·채널도 확인한다. 나쁜 항목이 있으면 멈추고, MANIFEST_REMOVE=버전 으로 빼면 된다(빼기가 먼저 적용됨).
//   지난 목록이 404면 멈춘다. 처음 만들 때만 MANIFEST_NEW=1을 붙인다 (어디에든 서명이 맞는 지난 목록이 있으면 그래도 멈춘다).
//   MANIFEST_BASE(로컬 파일 경로 또는 https 주소, http 불가)로 한 곳만 지정할 수 있다. 옆에 .sig가 꼭 있어야 한다.
//   MANIFEST_EXTRA_MIRRORS=주소1,주소2 는 새 항목의 설치 파일 받을 곳을 더 넣는다 (앱의 허용 주소 목록에 있는 곳만 쓰인다).
//   확인은 모두 비밀키를 읽기 전에 끝나고, 실패하면 파일을 쓰지 않는다. 만든 파일이 앱의 크기 한도(256KiB)를 넘어도 멈춘다.
// 서명하는 글: "MyLauncher-Web manifest\n<latest.json의 SHA-512(16진수)>" (설치 파일 서명과 머리말이 다르다).
// 비밀키는 서명하는 데만 쓰고 화면에 보여 주지 않는다. 서명 뒤에는 앱 안의 공개키로 바로 확인한다.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

import { PUBLIC_KEYS, REPO, VERSION_PATTERN, MAX_ENTRIES, assertOutputSize, inheritEntries, loadPrevious, SUPABASE_BASE } from './lib/signed-base.mjs';
const INSTALLER_NAME = 'MyLauncher-Web-Tauri-Setup.exe';

const [keyFile, version, channel = 'test'] = process.argv.slice(2);
if (!keyFile || !version) {
  console.error('사용법: node scripts/make-manifest.mjs <비밀키 .pem 경로> <버전> [stable|test]');
  process.exit(1);
}
if (!VERSION_PATTERN.test(version)) throw new Error(`버전 모양이 올바르지 않아요: ${version}`);
if (!['stable', 'test'].includes(channel)) throw new Error('채널은 stable 또는 test만 쓸 수 있어요.');

if (channel === 'stable' && version.includes('-')) throw new Error(`정식(stable)은 숫자만 써야 해요: ${version}`);
if (channel === 'test' && !/-beta\.\d+$/.test(version)) throw new Error(`시험판(test)은 버전 끝에 -beta.N이 필요해요: ${version}`);

const projectDir = path.resolve(import.meta.dirname, '..');
const distDir = path.join(projectDir, 'dist-release');
const installer = path.join(distDir, INSTALLER_NAME);
if (!fs.existsSync(installer) || !fs.existsSync(`${installer}.sig`)) throw new Error('dist-release에 설치 파일과 .sig가 없어요. 먼저 npm run sign-update를 실행하세요.');

const data = fs.readFileSync(installer);
const sha512 = crypto.createHash('sha512').update(data).digest('hex');
const sig = fs.readFileSync(`${installer}.sig`, 'utf8').trim();
// 설치 파일 서명이 이 버전·이 파일과 맞는지 먼저 확인한다 (목록에 틀린 서명이 들어가지 않게)
const installerMessage = Buffer.from(`MyLauncher-Web update\n${version}\n${sha512}`, 'utf8');
if (!PUBLIC_KEYS.some((pem) => crypto.verify(null, installerMessage, crypto.createPublicKey(pem), Buffer.from(sig, 'base64')))) {
  throw new Error('dist-release의 .sig가 이 버전·이 설치 파일과 맞지 않아요. npm run sign-update를 같은 버전으로 다시 실행하세요.');
}

// 지난 목록: 서명 확인을 통과한 것만 이어받는다 (비밀키는 아직 읽지 않았다)
const prev = await loadPrevious('manifest');
// MANIFEST_REMOVE=2.0.0,… 로 지난 목록에서 뺄 버전을 적을 수 있다 (잘못 올린 시험판을 거둘 때). 항목 확인보다 먼저 적용된다.
const remove = new Set((process.env.MANIFEST_REMOVE || '').split(',').map((s) => s.trim()).filter(Boolean));
const inherited = prev.fresh ? [] : inheritEntries(prev.json.versions || [], { replace: version, remove });
const baseSeq = prev.fresh ? 0 : prev.seq;
// Supabase 예비 주소는 한 파일 이름에 덮어쓰는 방식이라 정식만 쓴다 (시험판 파일이 정식 예비 주소를 덮어쓰지 않게).
const mirrors = [`https://github.com/${REPO}/releases/download/v${version}/${INSTALLER_NAME}`, ...(channel === 'stable' ? [`${SUPABASE_BASE}/${INSTALLER_NAME}`] : []), ...(process.env.MANIFEST_EXTRA_MIRRORS || '').split(',').map((s) => s.trim()).filter(Boolean)];
const entry = { version, channel, date: new Date().toISOString().slice(0, 10), size: data.length, sha512, sig, mirrors };
const versions = [entry, ...inherited].slice(0, MAX_ENTRIES);
if (remove.size) console.log(`목록에서 뺀 버전: ${[...remove].join(', ')}`);
const manifest = { schema: 1, seq: baseSeq + 1, updated: new Date().toISOString(), versions };
const body = Buffer.from(`${JSON.stringify(manifest, null, 2)}\n`, 'utf8');

assertOutputSize('manifest', body);
const message = Buffer.from(`MyLauncher-Web manifest\n${crypto.createHash('sha512').update(body).digest('hex')}`, 'utf8');
const signature = crypto.sign(null, message, crypto.createPrivateKey(fs.readFileSync(path.resolve(keyFile))));
if (!PUBLIC_KEYS.some((pem) => crypto.verify(null, message, crypto.createPublicKey(pem), signature))) {
  throw new Error('이 비밀키는 앱 안의 공개키와 짝이 아니에요. 다른 열쇠를 고른 것 같아요.');
}
fs.writeFileSync(path.join(distDir, 'latest.json'), body);
fs.writeFileSync(path.join(distDir, 'latest.json.sig'), `${signature.toString('base64')}\n`);
console.log(`latest.json 만듦: 번호 ${manifest.seq}, 버전 ${versions.length}개, 이번 버전 ${version} (${channel}). 서명 확인 완료.`);
if (channel === 'stable') console.log('Supabase 버킷 releases에도 올리세요 (같은 이름으로 덮어쓰기): ' + [INSTALLER_NAME, 'latest.json', 'latest.json.sig'].join(', '));
else console.log('시험판이라 Supabase에는 설치 파일을 올리지 마세요 (latest.json, latest.json.sig만 올리세요).');
console.log(`고정 릴리스에 올리기: gh release upload update-manifest dist-release/latest.json dist-release/latest.json.sig --clobber -R ${REPO}`);
