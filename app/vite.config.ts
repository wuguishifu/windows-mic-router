import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// Tauri loads this from devUrl in dev and from frontendDist in builds (src-tauri/tauri.conf.json).
export default defineConfig({
  plugins: [react()],
  // Rust errors would otherwise be cleared off the terminal by Vite.
  clearScreen: false,
  // WebView2 is Chromium, kept current by Windows.
  build: { target: 'chrome120' },
  server: { port: 4213, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
});
