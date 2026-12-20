// 화면 부품 시험용 준비: node에 가짜 브라우저(jsdom)를 붙인다. 이 폴더의 시험에서만 쓴다.
import { JSDOM } from 'jsdom';

const dom = new JSDOM('<!doctype html><html><body></body></html>', { url: 'http://localhost/', pretendToBeVisual: true });
const w = dom.window;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['window', 'document', 'navigator', 'HTMLElement', 'HTMLInputElement', 'Node', 'Event', 'MouseEvent', 'KeyboardEvent', 'MutationObserver', 'getComputedStyle', 'requestAnimationFrame', 'cancelAnimationFrame']) {
  Object.defineProperty(g, k, { value: (w as unknown as Record<string, unknown>)[k], configurable: true, writable: true });
}
// jsdom에 없는 matchMedia (움직임 줄이기 확인용)
(w as unknown as Record<string, unknown>).matchMedia ??= () => ({ matches: false, addEventListener() {}, removeEventListener() {} });
g.IS_REACT_ACT_ENVIRONMENT = true;
