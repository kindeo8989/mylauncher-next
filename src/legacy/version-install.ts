import { $ } from './common';
import type { Json } from './types';
import { closeDialog } from '../lib/ui';
import { settingsMeta, currentSettings, saveSettings } from './settings';
import { compareVersions } from './version';

// 설정 > 업데이트 > "버전 골라서 설치": 릴리스 목록을 보여 주고, 고른 버전을 받아 설치한다 (받기·서명 확인은 메인 프로세스가 한다).
const versionList = $('version-list');
const versionStatus = $('versions-status');
const versionDialog = $('version-dialog');
let launcherVersions: Json = null; // 불러온 목록 [{ version, date, prerelease }]
let versionBusy = false; // 받는 중이면 다른 버튼을 막는다
let pendingVersion: { version: string; lower: boolean } | null = null;

const currentLauncherVersion = () => (settingsMeta ? settingsMeta.info.launcherVersion : '');

function drawVersions() {
  versionList.replaceChildren();
  if (!launcherVersions) return;
  const current = currentLauncherVersion();
  for (const item of launcherVersions) {
    const row = document.createElement('div');
    row.className = 'version-row';
    const name = document.createElement('strong');
    name.textContent = `v${item.version}`;
    const kind = document.createElement('span');
    kind.className = `chip ${item.prerelease ? 'warn' : 'accent'}`;
    kind.textContent = item.prerelease ? '테스트' : '릴리즈';
    const date = document.createElement('span');
    date.className = 'versions version-date';
    date.textContent = item.date;
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'outline-button version-install';
    button.dataset.version = item.version;
    const isCurrent = item.version === current;
    button.textContent = isCurrent ? '설치됨' : '설치';
    button.disabled = isCurrent || versionBusy;
    row.append(name, kind, date, button);
    versionList.append(row);
  }
}

async function loadVersions() {
  versionStatus.textContent = '목록을 불러오는 중…';
  $('versions-load').disabled = true;
  try {
    const result = await window.launcher.listLauncherVersions();
    if (!result.ok) throw new Error(result.error);
    launcherVersions = result.versions;
    versionStatus.textContent = launcherVersions.length ? '' : '설치할 수 있는 버전이 없어요.';
    versionStatus.classList.remove('error');
  } catch (error) {
    launcherVersions = null;
    // 서버에 아직 아무 버전도 없으면(404) 오류가 아니라 "아직 없음"이다. 상태 코드 숫자는 쉬운 말에서 뺀다 (로그에는 남는다)
    const message = String((error as Error).message || '').replace(/\s*\(\d{3}\)\s*$/, '');
    versionStatus.textContent = /아직 올라오지 않았/.test(message)
      ? '아직 올라온 버전이 없어요. 나중에 [새로고침]을 눌러 보세요.'
      : `목록을 불러오지 못했어요. ${message} [새로고침]으로 다시 해 볼 수 있어요.`;
    versionStatus.classList.add('error');
  }
  $('versions-load').disabled = false;
  drawVersions();
}
$('versions-load').addEventListener('click', loadVersions);
// 업데이트 탭을 처음 열 때 한 번 자동으로 불러온다
document.querySelector<HTMLElement>('.settings-tab[data-tab="update"]')?.addEventListener('click', () => {
  if (!launcherVersions && !versionBusy) loadVersions();
});

// "설치" 버튼: 확인 창을 먼저 띄운다 (낮은 버전이면 주의 글을 붙인다)
versionList.addEventListener('click', (event: MouseEvent) => {
  const button = (event.target as HTMLElement).closest<HTMLButtonElement>('.version-install');
  if (!button || button.disabled || versionBusy) return;
  const version = button.dataset.version ?? '';
  const lower = compareVersions(version, currentLauncherVersion()) < 0;
  pendingVersion = { version, lower };
  $('version-dialog-title').textContent = `v${version}을 설치할까요?`;
  $('version-dialog-desc').textContent = '설치 파일을 받아서 서명을 확인한 뒤 설치하고, 런처가 다시 켜져요. 게임을 하는 중에는 설치할 수 없어요.';
  $('version-dialog-warn').hidden = !lower;
  $('version-dialog-warn').textContent =
    '지금보다 낮은 버전이에요. 설정이나 모드 파일이 맞지 않을 수 있어요. 자동 업데이트는 꺼 둘게요 (설정 → 업데이트에서 다시 켤 수 있어요).';
  versionDialog.showModal();
});
$('version-dialog-cancel').addEventListener('click', () => closeDialog(versionDialog));

$('version-dialog-ok').addEventListener('click', async () => {
  const { version, lower } = pendingVersion!;
  await closeDialog(versionDialog);
  versionBusy = true;
  $('versions-load').disabled = true;
  drawVersions();
  versionStatus.textContent = `v${version} 받는 중… 0%`;
  const previousAutoCheck = currentSettings ? currentSettings.autoCheckUpdate : true;
  // 낮은 버전으로 내릴 때는 설치 전에 자동 업데이트를 끈다 (설치하면 런처가 바로 꺼지므로 먼저 저장한다)
  if (lower && previousAutoCheck) await saveSettings({ autoCheckUpdate: false });
  const result = await window.launcher.installLauncherVersion(version).catch((error) => ({ ok: false, error: String(error.message || error) }));
  if (result.ok) {
    versionStatus.textContent = `v${version}을 설치하러 런처를 닫아요…`;
    return; // 곧 런처가 꺼지고 설치 프로그램이 이어 간다
  }
  if (lower && previousAutoCheck) await saveSettings({ autoCheckUpdate: true }); // 설치하지 못했으니 되돌린다
  versionBusy = false;
  $('versions-load').disabled = false;
  versionStatus.textContent = `설치하지 못했어요. ${result.error || ''}`.trim();
  drawVersions();
});

window.launcher.onVersionProgress(({ version, phase, percent }) => {
  versionStatus.textContent = phase === 'verify' ? `v${version} 서명 확인 중…` : `v${version} 받는 중… ${percent}%`;
});
