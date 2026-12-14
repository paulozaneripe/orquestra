import { defineConfig } from '@playwright/test';

/**
 * Testes E2E do app de verdade (Electron + núcleo Rust), com o provedor de demonstração: nada gasta tokens nem toca nas
 * integrações. Antes de rodar: `npm run core:build` (binário em resources/core) e `npm run build`.
 */
export default defineConfig({
  testDir: 'e2e',
  // Cada teste abre o app com a própria pasta de dados; um por vez evita disputar CPU com o núcleo e o Electron.
  workers: 1,
  timeout: 90_000,
  expect: { timeout: 15_000 },
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: { trace: 'retain-on-failure', screenshot: 'only-on-failure' },
});
