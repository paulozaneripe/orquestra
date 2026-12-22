import { _electron as electron, expect, test as base, type ElectronApplication, type Page } from '@playwright/test';
import path from 'node:path';

const DESKTOP_DIR = path.resolve(__dirname, '..');

/** Modelo do provedor de demonstração (Eco), que só existe com a pasta de dados de teste. */
export const DEMO_MODEL = { providerId: 'demo', model: 'demo-echo', effort: 'medium' } as const;

export interface OrquestraApp {
  app: ElectronApplication;
  page: Page;
}

/**
 * Abre o app com a pasta de dados dada (vazia = primeira vez, como quem acabou de instalar). O Windows "fala" português,
 * salvo se `systemLocale` disser outro idioma.
 */
export async function launchOrquestra(dataDir: string, systemLocale?: string): Promise<OrquestraApp> {
  const env: Record<string, string> = { ...(process.env as Record<string, string>), ORQUESTRA_E2E_DATA_DIR: dataDir };
  if (systemLocale) env.ORQUESTRA_SYSTEM_LOCALE = systemLocale;
  else delete env.ORQUESTRA_SYSTEM_LOCALE;
  const app = await electron.launch({ args: [DESKTOP_DIR], cwd: DESKTOP_DIR, env });
  const page = await app.firstWindow();
  await page.waitForLoadState('domcontentloaded');
  return { app, page };
}

/** Chama um método do núcleo pelo mesmo canal da tela. */
export function invokeCore<T = unknown>(page: Page, method: string, params?: unknown): Promise<T> {
  return page.evaluate(
    ([method, params]) =>
      (window as unknown as { orquestra: { invoke: (m: string, p?: unknown) => Promise<unknown> } }).orquestra.invoke(method, params),
    [method, params] as const,
  ) as Promise<T>;
}

/**
 * Libera o app sem a configuração inicial (Git, GitLab, YouTrack e LLM reais não existem no teste). O aviso só é ouvido
 * depois que a tela lê o modo de teste, então ele se repete até o chat aparecer.
 */
export async function skipSetup(page: Page): Promise<void> {
  await expect
    .poll(async () => {
      await page.evaluate(() => window.dispatchEvent(new CustomEvent('orquestra:setup-preview', { detail: 'skip' })));
      return page.getByTestId('composer-input').isVisible();
    })
    .toBe(true);
}

/** Todos os agentes da fila Padrão no Eco, pelo LLM global; a tela é recarregada para ler os agentes de novo. */
export async function useDemoForAgents(page: Page): Promise<void> {
  await invokeCore(page, 'agents.setGlobalModel', { model: DEMO_MODEL });
  for (const id of ['planner', 'developer', 'tester', 'reviewer'])
    await invokeCore(page, 'agents.configureBuiltIn', { id, modelSource: 'global', models: [], extraInstructions: '' });
  await page.reload();
  await skipSetup(page);
}

/**
 * Escreve no campo de mensagem e envia. Num pedido novo de fila, o "Para:" em Automático vai antes para a fila inteira; com a
 * resposta em andamento, a mensagem só entra na fila de mensagens e o "Para:" fica como está.
 */
export async function sendMessage(page: Page, text: string): Promise<void> {
  await page.getByTestId('composer-input').fill(text);
  const target = page.getByTestId('message-target');
  const isAnswering = (await page.getByTestId('stop-button').count()) > 0;
  if (!isAnswering && (await target.count()) > 0 && /Automático|Automatic/.test((await target.textContent()) ?? '')) {
    await target.click();
    await page.getByTestId('request-scope-whole').click();
  }
  await page.getByTestId('send-button').click();
}

/** Escreve no campo de mensagem e envia para quem o "Para:" já mostra (ex.: Automático). */
export async function sendAsIs(page: Page, text: string): Promise<void> {
  await page.getByTestId('composer-input').fill(text);
  await page.getByTestId('send-button').click();
}

/** App aberto a cada teste, com a pasta de dados do próprio teste (o Playwright limpa as pastas de saída). */
export const test = base.extend<{ orquestra: OrquestraApp; dataDir: string }>({
  dataDir: async ({}, use, testInfo) => use(testInfo.outputPath('user-data')),
  orquestra: async ({ dataDir }, use) => {
    const opened = await launchOrquestra(dataDir);
    await use(opened);
    await opened.app.close();
  },
});

export { expect };
