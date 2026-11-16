// 옛 화면 코드(src/legacy/*.ts)가 전역에서 쓰는 것들의 타입. tsconfig.legacy.json이 이 파일과 함께 src/legacy/*.ts를 검사한다.
interface Window {
  launcher: typeof import('./bridge/launcher').launcher;
  // public/theme.js가 만든다
  launcherTheme: { get(): string; set(value: string): void; [key: string]: unknown };
  launcherPalette: { get(): string; set(value: string): void };
  launcherMotion: { getReduced(): boolean; setReduced(value: boolean): void; [key: string]: unknown };
}

// 화면 요소를 CSS 선택자로 찾으면 HTMLElement로 본다 (옛 코드는 dataset·hidden·click 등을 바로 쓴다). 더 구체적인 요소(select, input 등)는 해당 줄에서 JSDoc으로 알려 준다.
interface ParentNode {
  querySelector(selectors: string): HTMLElement | null;
  querySelectorAll(selectors: string): NodeListOf<HTMLElement>;
}
