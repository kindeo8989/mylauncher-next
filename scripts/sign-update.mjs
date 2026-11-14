// Tauri판 런처 설치 파일에 서명해서 dist/MyLauncher-Next-Tauri-Setup.exe와 .sig를 만든다. 릴리스할 때 둘 다 올린다.
// 실행: node scripts/sign-update.mjs <비밀키 .pem 경로> [버전]
// 서명 방식은 기존 Electron 런처와 같다: "MyLauncher-Next update\n<버전>\n<설치 파일 SHA-512>"를 Ed25519로 서명.
// 비밀키는 읽어서 서명하는 데만 쓰고 화면에 보여 주지 않는다. 서명 뒤에는 앱 안의 공개키(src-tauri/src/update/mod.rs와 같은 값)로 바로 확인한다.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const PUBLIC_KEYS = [
  '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAGiJ7GAJ7MeilIcFckK+kBMUaq3QPmbvewWyQ3d4ncHk=\n-----END PUBLIC KEY-----\n',
  '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAilNpPShbqF7WhrSN3ewWAcyi9M/8TRUkuePmOpkI7cY=\n-----END PUBLIC KEY-----\n',
];
const INSTALLER_NAME = 'MyLauncher-Next-Tauri-Setup.exe';
const VERSION_PATTERN = /^\d{1,6}\.\d{1,6}\.\d{1,6}(-[0-9A-Za-z.]{1,30})?$/;

const projectDir = path.resolve(import.meta.dirname, '..');
const keyFile = process.argv[2];
if (!keyFile) {
  console.error('사용법: node scripts/sign-update.mjs <비밀키 .pem 경로> [버전]');
  process.exit(1);
}
const conf = JSON.parse(fs.readFileSync(path.join(projectDir, 'src-tauri', 'tauri.conf.json'), 'utf8'));
const version = process.argv[3] || conf.version;
if (!VERSION_PATTERN.test(version)) {
  console.error(`버전 모양이 올바르지 않아요: ${version}`);
  process.exit(1);
}
const built = path.join(projectDir, 'src-tauri', 'target', 'release', 'bundle', 'nsis', `${conf.productName}_${version}_x64-setup.exe`);
if (!fs.existsSync(built)) {
  console.error(`설치 파일이 없어요. 먼저 npm run tauri build를 실행하세요: ${built}`);
  process.exit(1);
}
const distDir = path.join(projectDir, 'dist-release');
fs.mkdirSync(distDir, { recursive: true });
const installer = path.join(distDir, INSTALLER_NAME);
fs.copyFileSync(built, installer);

const sha512Hex = crypto.createHash('sha512').update(fs.readFileSync(installer)).digest('hex');
const message = Buffer.from(`MyLauncher-Next update\n${version}\n${sha512Hex}`, 'utf8');
const signature = crypto.sign(null, message, crypto.createPrivateKey(fs.readFileSync(path.resolve(keyFile))));
const ok = PUBLIC_KEYS.some((pem) => crypto.verify(null, message, crypto.createPublicKey(pem), signature));
if (!ok) {
  console.error('이 비밀키는 앱 안의 공개키와 짝이 아니에요. 다른 열쇠를 고른 것 같아요.');
  process.exit(1);
}
fs.writeFileSync(`${installer}.sig`, `${signature.toString('base64')}\n`);
console.log(`서명 완료: ${installer}.sig (버전 ${version})`);

// 아직 Electron판을 쓰는 사람을 위한 파일: Electron판 런처의 자동 업데이트는 같은 릴리스의
// MyLauncher-Next-Setup.exe, MyLauncher-Next-Setup.exe.sig, latest.yml을 찾는다. 같은 설치 파일을 그 이름으로도 올리면
// Electron판이 이 설치 파일을 받아 실행하고, 설치 파일이 옛 Electron판을 알아서 정리한다 (installer-hooks.nsh).
// 서명하는 글은 "버전 + 파일 지문"뿐이라 같은 .sig를 그 이름으로도 쓸 수 있다.
const OLD_NAME = 'MyLauncher-Next-Setup.exe';
fs.copyFileSync(installer, path.join(distDir, OLD_NAME));
fs.copyFileSync(`${installer}.sig`, path.join(distDir, `${OLD_NAME}.sig`));
const sha512Base64 = Buffer.from(sha512Hex, 'hex').toString('base64');
const size = fs.statSync(installer).size;
const latestYml = [
  `version: ${version}`,
  'files:',
  `  - url: ${OLD_NAME}`,
  `    sha512: ${sha512Base64}`,
  `    size: ${size}`,
  `path: ${OLD_NAME}`,
  `sha512: ${sha512Base64}`,
  `releaseDate: '${new Date().toISOString()}'`,
  '',
].join('\n');
fs.writeFileSync(path.join(distDir, 'latest.yml'), latestYml);

console.log('릴리스(태그 v버전)에 아래 파일을 모두 올리세요 (changelog.json도 함께).');
console.log(`  Tauri판 런처용:    ${INSTALLER_NAME}, ${INSTALLER_NAME}.sig`);
console.log(`  Electron판 런처용: ${OLD_NAME}, ${OLD_NAME}.sig, latest.yml`);
