// 화면(React) 만들기 설정. Tauri가 개발 중에는 이 서버(1420)를, 배포 때는 dist 폴더를 연다.
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { resolve } from 'node:path';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    target: 'chrome120', // 윈도우 WebView2(크롬 기반)
    outDir: 'dist',
    rollupOptions: {
      // 메인 화면과, 켤 때 업데이트를 확인하는 작은 시작 창
      input: { main: resolve(import.meta.dirname, 'index.html'), splash: resolve(import.meta.dirname, 'splash.html') },
    },
  },
});
