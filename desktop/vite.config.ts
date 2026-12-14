import react from '@vitejs/plugin-react';
import { defineConfig, type Plugin } from 'vite';

/** CSP aplicada apenas no build (o dev server do Vite precisa de scripts inline para o HMR). */
const CONTENT_SECURITY_POLICY = [
  "default-src 'self'",
  // WebAssembly do Graphviz e do destaque de sintaxe (só compilação de wasm, não eval de JavaScript).
  "script-src 'self' 'wasm-unsafe-eval'",
  "style-src 'self' 'unsafe-inline'",
  // Imagens que o modelo cita por URL https nas respostas.
  "img-src 'self' data: blob: https:",
  "font-src 'self' data:",
  "connect-src 'self'",
].join('; ');

function contentSecurityPolicy(): Plugin {
  return {
    name: 'orquestra-csp',
    apply: 'build',
    transformIndexHtml: (html) =>
      html.replace('<head>', `<head>\n    <meta http-equiv="Content-Security-Policy" content="${CONTENT_SECURITY_POLICY}" />`),
  };
}

export default defineConfig({
  base: './',
  plugins: [react(), contentSecurityPolicy()],
  server: { port: 5173, strictPort: true },
  build: { outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 1500 },
});
