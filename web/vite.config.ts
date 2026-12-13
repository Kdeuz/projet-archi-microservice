import { defineConfig } from 'vite';

// En développement, `/api/identity` part vers la pile `compose` (Caddy, port 8080).
export default defineConfig({
  server: { proxy: { '/api': 'http://localhost:8080' } },
});
