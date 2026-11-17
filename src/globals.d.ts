// 전역(window)에서 쓰는 것들의 타입.
interface Window {
  launcher: typeof import('./bridge/launcher').launcher;
  // public/theme.js가 만든다
  launcherTheme: { get(): string; set(value: string): void; [key: string]: unknown };
  launcherPalette: { get(): string; set(value: string): void };
  launcherMotion: { getReduced(): boolean; setReduced(value: boolean): void; [key: string]: unknown };
}
