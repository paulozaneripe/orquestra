import type { Page } from '@playwright/test';

import { expect, invokeCore, sendMessage, skipSetup, test, useDemoForAgents } from './app';

/** Situação da execução na coluna da fila (`RunStatus`). */
const queueRail = (page: Page) => page.getByTestId('queue-rail');
/** As respostas de um agente na conversa. */
const repliesOf = (page: Page, name: string) => page.getByTestId('message-agent').filter({ hasText: name });

test.beforeEach(async ({ orquestra: { page } }) => {
  await useDemoForAgents(page);
  // O plano segue sozinho: o teste é sobre quem atende o pedido.
  await invokeCore(page, 'queues.setFlow', { id: 'default', planApproval: 'never', publication: 'onClick' });
  await page.reload();
  await skipSetup(page);
});

/** A linha da escolha na última mensagem do usuário. */
const lastRouting = (page: Page) => page.getByTestId('message-routing').last();

test('"@" garante quem atende e o texto decide o que vem depois: só ele ou dele em diante', async ({ orquestra: { page } }) => {
  test.setTimeout(180_000);
  await page.getByTestId('queue-default').click();
  await expect(page.getByTestId('message-target')).toHaveCount(0);

  // O texto não diz o que vem depois: só o Testador (o Planejador vai antes, porque ainda não há onde trabalhar).
  await sendMessage(page, '@Testador confira a validação de CPF');
  await expect(lastRouting(page)).toHaveText('Escolha automática: Testador · só ele');
  await expect(page.getByTestId('user-message').locator('[data-mention="tester"]')).toHaveText('@Testador');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Testador')).toHaveCount(1);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
  await expect(repliesOf(page, 'Revisor')).toHaveCount(0);
  // A coluna mostra a fila inteira: quem não atua neste pedido fica de fora.
  for (const agentId of ['developer', 'reviewer', 'publisher'])
    await expect(page.getByTestId(`queue-rail-agent-${agentId}`)).toHaveAttribute('data-state', 'outside');
  await expect(page.getByTestId('queue-rail-agent-tester')).toHaveAttribute('data-state', 'succeeded');

  // O texto pede para seguir: o Desenvolvedor e os seguintes, sem publicar.
  await sendMessage(page, '@Desenvolvedor corrija a validação e siga a fila');
  await expect(lastRouting(page)).toHaveText('Escolha automática: Desenvolvedor · segue a fila');
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(1, { timeout: 90_000 });
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Testador')).toHaveCount(2);
  await expect(repliesOf(page, 'Revisor').first()).toBeVisible();
  await expect(repliesOf(page, 'Publicador')).toHaveCount(0);
});

test('Se a escolha falha, o agente chamado com "@" atende mesmo assim', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, '@Planejador falhe a escolha');
  await expect(lastRouting(page)).toHaveText('Escolha automática: Planejador · só ele');
  await expect(repliesOf(page, 'Planejador')).toHaveCount(1, { timeout: 90_000 });
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
});

test('"@" sugere os agentes que podem atender: escolher um põe o nome no texto', async ({ orquestra: { page } }) => {
  await page.getByTestId('queue-default').click();
  const input = page.getByTestId('composer-input');
  const mentions = page.getByTestId('agent-mentions');
  await input.fill('@Re');
  await expect(mentions).toContainText('Revisor');
  // Sem nada publicado nem pronto para publicar, o Publicador não atende: fica fora da lista.
  await input.fill('@P');
  await expect(mentions).toContainText('Planejador');
  await expect(mentions).not.toContainText('Publicador');
  await page.keyboard.press('Escape');
  await expect(mentions).toHaveCount(0);

  await input.fill('Por favor, @Tes');
  await expect(mentions).toContainText('Testador');
  await page.keyboard.press('Enter');
  await expect(input).toHaveValue('Por favor, @Testador ');
  // O nome fica na cor de link no campo, na mesma posição do texto digitado; um nome que não é de agente, não.
  const mirror = page.getByTestId('composer-mentions');
  await expect(mirror).toHaveText('Por favor, @Testador ');
  await expect(mirror.locator('[data-mention="tester"]')).toHaveText('@Testador');
  await input.fill('@Ninguém faça isso');
  await expect(mirror).toHaveCount(0);

  // Com o campo rolando, o texto desenhado ocupa a mesma altura do campo: as linhas quebram nos mesmos lugares.
  await input.fill(`@Testador ${'confira as palavrascompridas da validação de CPF; '.repeat(40)}\nfim\n`);
  const heights = await input.evaluate((field: HTMLTextAreaElement) => {
    const drawn = document.querySelector('[data-testid="composer-mentions"]') as HTMLElement;
    return {
      typed: field.scrollHeight,
      drawn: drawn.offsetHeight,
      offset: [field.scrollTop - field.clientTop, new DOMMatrix(getComputedStyle(drawn).transform).m42],
    };
  });
  // A última linha vazia só existe no campo.
  expect(Math.abs(heights.typed - heights.drawn)).toBeLessThanOrEqual(26);
  expect(heights.offset[1]).toBeCloseTo(-heights.offset[0], 0);
});
