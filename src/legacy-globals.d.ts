// 옛 화면 코드(public/legacy/*.js)가 전역에서 쓰는 것들의 타입. tsconfig.legacy.json이 이 파일과 함께 옛 JS를 검사한다.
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

// whatsnew.js와 version.js는 시험에서 CommonJS로도 읽히도록 module.exports가 있어서, 검사기는 이 파일들을 모듈로 보고 전역 함수로 인정하지 않는다.
// 그래서 다른 옛 파일이 전역으로 부르는 함수의 모양을 여기에 적어 둔다 (파일의 실제 함수와 같아야 한다).
declare function normalizeVersion(value: unknown): string;
declare function decideWhatsNew(args: { lastSeen: unknown; current: string; result: any }): { action: string; [key: string]: any };
declare function cleanWhatsNewNotes(notes: unknown, version: string, max?: number): string[];
declare function parseVersionText(text: unknown): string | null;
declare function compareVersions(a: unknown, b: unknown): number;
