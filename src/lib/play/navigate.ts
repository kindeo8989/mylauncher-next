import type { Found } from '../../pages/find/useFindSearch';
import { showPage } from './playState';

// 화면 이동만 하는 짧은 함수들 (playFlow.ts가 다시 내보낸다). playFlow.ts를 import하지 않는다.

// 모드팩 설치를 시작했다: 인스턴스 화면으로 가서 설치하는 모습을 보여 준다 (InstancesPage·packTaskStore가 mylauncher:pack-started를 받는다)
export interface PackStarted {
  title: string;
  icon: string | null;
}
export function packStarted(title: string, icon: string | null) {
  window.dispatchEvent(new CustomEvent<PackStarted>('mylauncher:pack-started', { detail: { title, icon } }));
  showPage('instances');
}

// 공유 코드로 모드팩을 설치하는 창을 연다 (dialogs/ShareCodeDialog)
// code를 주면 채워서 바로 이름·버전을 확인한다 (홈의 "지금 같이 하는 모드팩" [받기]). 설치는 창에서 [설치]를 눌러야 한다.
// back: 새 인스턴스 창에서 열었으면 [뒤로]를 보인다
export function openShareInstall(code?: string, back = false) {
  if (code) window.dispatchEvent(new CustomEvent('mylauncher:share-install', { detail: { code, server: null, home: true } }));
  else window.dispatchEvent(new CustomEvent('mylauncher:share-install', { detail: back ? { code: '', server: null, home: true, back } : undefined }));
}

// 서버 모드 폴더를 서버 기준으로 되돌리는 창을 연다 (dialogs/RestoreDialog)
export function openRestoreServer() {
  window.dispatchEvent(new Event('mylauncher:restore-server'));
}

// 다른 런처(CurseForge 앱·Modrinth 앱·프리즘)에서 가져오기 창을 연다 (dialogs/ImportDialog)
export function openImportLocal(back = false) {
  window.dispatchEvent(new CustomEvent('mylauncher:import-local', { detail: { back } }));
}

// 모드팩 찾기 화면의 상세를 바로 연다 (인스턴스 개요의 [보기]). FindPage가 mylauncher:find-pack을 받는다.
export function openPackDetail(hit: Found) {
  showPage('find');
  setTimeout(() => window.dispatchEvent(new CustomEvent<Found>('mylauncher:find-pack', { detail: hit })), 0);
}

// 인스턴스 화면으로 돌아간다 (개요의 [보기]로 연 모드팩 상세에서 뒤로 갈 때). 화면은 숨겨져도 남아 있어 보던 인스턴스·칸 그대로다.
export function backToInstances() {
  showPage('instances');
}

// 새 인스턴스: 인스턴스 화면을 열고 새 인스턴스 창(직접 만들기 / 모드팩 찾기 / 파일 불러오기)을 띄워 달라고 알린다.
export type NewInstanceKind = 'create' | 'import' | 'list';
export function openNewInstance(kind: NewInstanceKind) {
  showPage('instances');
  setTimeout(() => window.dispatchEvent(new CustomEvent<NewInstanceKind>('mylauncher:new-instance', { detail: kind })), 0);
}
