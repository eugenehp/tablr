import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// `npm run dev` serves the UI on the LAN too and forwards API calls to
// `tablr serve` (default port 8080).
export default defineConfig({
  // Relative URLs: the same build runs at a server's root or under a sub-path
  // (GitHub Pages).
  base: './',
  plugins: [svelte()],
  server: {
    host: '0.0.0.0',
    proxy: { '/api': 'http://localhost:8080' },
  },
});
