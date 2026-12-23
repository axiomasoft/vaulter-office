import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import { resolve } from 'node:path';

export default defineConfig({
  root: resolve(__dirname),
  plugins: [vue()],
  resolve: { dedupe: ["vue"] },
  base: './',
  build: {
    outDir: resolve(__dirname, '../../../dist'),
    emptyOutDir: true,
  },
});
