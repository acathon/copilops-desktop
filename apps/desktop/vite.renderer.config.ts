// Renderer (React UI). Served from app://copilops/ in production, from the Vite
// dev server on 127.0.0.1 in development.
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  root: 'src/renderer',
  base: './',
  plugins: [react()],
  build: {
    outDir: '../../dist/renderer',
    emptyOutDir: true,
    target: 'esnext',
    sourcemap: true,
    // Electron's Chromium supports modulepreload natively; the polyfill would be inline script.
    modulePreload: { polyfill: false },
  },
  css: { modules: { localsConvention: 'camelCaseOnly' } },
  server: { host: '127.0.0.1', port: 5173, strictPort: true },
});
