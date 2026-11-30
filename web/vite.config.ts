import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

export default defineConfig({
  // どこに置いても動くよう相対パスで出力
  base: './',
  plugins: [svelte()],
  server: { fs: { allow: ['..'] } },
});
