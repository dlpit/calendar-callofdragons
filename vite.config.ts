import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { resolve } from 'node:path';

const root = import.meta.dirname;

export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  resolve: { alias: { $lib: resolve(root, 'src/lib') } },
  // Tauri cần cổng cố định và không bị Vite xóa màn hình log của Rust
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**', '**/target/**'] },
  },
  build: {
    // WebView2 là Chromium evergreen, WKWebView từ Safari 16: không cần polyfill
    target: 'es2022',
    // Mỗi cửa sổ một entry: widget chỉ tải code của widget
    rollupOptions: {
      input: { widget: resolve(root, 'widget.html'), main: resolve(root, 'main.html') },
    },
  },
});
