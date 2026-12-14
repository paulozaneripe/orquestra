import type { Page } from '@playwright/test';

import { expect, sendMessage, test, useDemoForAgents } from './app';

/** Situação da execução na coluna da fila (`RunStatus`). */
const queueRail = (page: Page) => page.getByTestId('queue-rail');

test.beforeEach(async ({ orquestra: { page } }) => {
  await useDemoForAgents(page);
  await page.getByTestId('queue-default').click();
});

test('a fila Padrão para no plano, segue com a aprovação e aparece concluída no painel', async ({ orquestra: { page } }) => {
  await sendMessage(page, 'Crie uma função que valide CPF, com testes');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');

  await page.getByTestId('approve-plan').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 60_000 });
  const title = (await page.getByTestId('chat-title').textContent()) ?? '';

  // Acompanhar execuções: a conversa concluída, contada no filtro, abre pela linha.
  await page.getByTestId('open-run-overview').click();
  const row = page.getByTestId('run-overview-row');
  await expect(row).toHaveCount(1);
  await expect(row).toHaveAttribute('data-activity', 'done');
  await expect(row.getByTestId('run-overview-status')).toHaveText('Aprovada');
  await expect(page.getByTestId('run-overview-filter-done')).toContainText('1');
  await page.getByTestId('run-overview-filter-stopped').click();
  await expect(row).toHaveCount(0);
  await page.getByTestId('run-overview-filter-all').click();

  await row.click();
  await expect(page.getByTestId('run-overview')).toHaveCount(0);
  await expect(page.getByTestId('chat-title')).toHaveText(title);
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved');
});

test('a reprovação volta ao Desenvolvedor até o limite e a conversa fica entre as paradas', async ({ orquestra: { page } }) => {
  test.setTimeout(180_000);
  // O Eco reprova sempre que o pedido diz isso.
  await sendMessage(page, 'Crie a validação de CPF e reprove sempre');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');
  await page.getByTestId('approve-plan').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'rejected', { timeout: 150_000 });
  await expect(page.getByTestId('queue-rail-round')).toBeVisible();

  await page.getByTestId('open-run-overview').click();
  await page.getByTestId('run-overview-filter-stopped').click();
  const row = page.getByTestId('run-overview-row');
  await expect(row).toHaveCount(1);
  await expect(row).toHaveAttribute('data-activity', 'stopped');
  await expect(row).toContainText('volta 2/2');
});
