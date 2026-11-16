// 기존 런처의 화면 동작 코드(src/legacy)를 불러온다. React가 화면(모양)을 다 그린 뒤에 한 번만 부른다.
// import.meta.glob을 쓰는 이유: 옛 코드는 느슨한 검사 설정(tsconfig.legacy.json)으로 따로 검사하므로, 일반 import로 이으면 엄격한 검사(tsconfig.json)에 딸려 들어온다.
const entry = import.meta.glob('../legacy/index.ts');

let started: Promise<unknown> | null = null;

export function loadLegacyScripts(): Promise<unknown> {
  started ??= Object.values(entry)[0]();
  return started;
}
