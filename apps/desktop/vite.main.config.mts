// Bundles the Electron main process into a single CommonJS file.
import { builtinModules } from 'node:module';
import { defineConfig } from 'vite';

const external = ['electron', ...builtinModules, ...builtinModules.map((m) => `node:${m}`)];

export default defineConfig({
  build: {
    outDir: 'dist/main',
    emptyOutDir: true,
    target: 'node24',
    minify: false,
    sourcemap: true,
    lib: { entry: 'src/main/main.ts', formats: ['cjs'], fileName: () => 'main.cjs' },
    rolldownOptions: { external },
  },
});
