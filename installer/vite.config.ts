// 설치 프로그램 화면(React) 만들기 설정. 런처 화면(1420)과 겹치지 않게 1430을 쓴다.
// 색·글꼴은 런처의 src/styles를 그대로 가져다 쓰므로, 저장소 맨 위 폴더까지 읽을 수 있게 열어 둔다.
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { resolve } from 'node:path';

const here = import.meta.dirname;

export default defineConfig({
  root: here,
  plugins: [react()],
  clearScreen: false,
  server: { port: 1430, strictPort: true, fs: { allow: [resolve(here, '..')] } },
  build: {
    target: 'chrome120', // 윈도우 WebView2(크롬 기반)
    outDir: resolve(here, 'dist'),
    emptyOutDir: true,
  },
});
