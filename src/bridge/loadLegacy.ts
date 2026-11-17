// 기존 런처의 화면 동작 코드(src/legacy)를 불러온다. React가 화면(모양)을 다 그린 뒤에 한 번만 부른다.
let started: Promise<unknown> | null = null;

export function loadLegacyScripts(): Promise<unknown> {
  started ??= import('../legacy/index');
  return started;
}
