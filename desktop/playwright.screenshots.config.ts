import { defineConfig } from '@playwright/test';

/**
 * Gera as imagens do README (docs/screenshots) com o app de verdade e o provedor de demonstração, numa pasta de dados
 * própria. Fora da CI: `npm run screenshots` depois de `npm run core:build` e `npm run build`. A imagem da aprovação de
 * ferramenta usa o Claude Haiku de verdade, com esforço baixo (a CLI do Claude Code precisa estar logada).
 */
export default defineConfig({
  testDir: 'screenshots',
  workers: 1,
  timeout: 360_000,
  expect: { timeout: 30_000 },
  reporter: 'list',
});
