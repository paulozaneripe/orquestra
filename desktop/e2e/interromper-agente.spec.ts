import type { Page } from '@playwright/test';

import { expect, sendMessage, test, useDemoForAgents } from './app';

const queueRail = (page: Page) => page.getByTestId('queue-rail');
const agentReplies = (page: Page) => page.getByTestId('message-agent');

/** Pedido aprovado, com o Desenvolvedor respondendo. */
async function developerWorking(page: Page) {
  await useDemoForAgents(page);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, 'Crie uma função que valide CPF, com testes');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');
  await page.getByTestId('approve-plan').click();
  await expect(agentReplies(page).last()).toContainText('Desenvolvedor');
  // O modelo do agente vem com o ícone do LLM, como no chat livre.
  await expect(agentReplies(page).last().getByTestId('message-agent-model').getByRole('img', { name: 'demo' })).toBeVisible();
  await expect(page.getByTestId('stop-button')).toBeVisible();
}

test('"Enviar agora" manda a mensagem ao agente interrompido, sem voltar ao início da fila', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await developerWorking(page);
  await sendMessage(page, 'Use regex na validação');
  const repliesBefore = await agentReplies(page).count();
  await page.getByTestId('queued-send-now').click();

  await expect(page.getByTestId('queued-messages')).toHaveCount(0);
  await expect(agentReplies(page).nth(repliesBefore)).toContainText('Desenvolvedor');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 60_000 });
});

test('parar pelo botão deixa a próxima mensagem com o agente interrompido', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await developerWorking(page);
  await page.getByTestId('stop-button').click();
  await expect(page.getByTestId('stop-button')).toHaveCount(0);
  await expect(page.getByTestId('composer-input')).toHaveAttribute('placeholder', /^Escreva para Desenvolvedor/);

  const repliesBefore = await agentReplies(page).count();
  await sendMessage(page, 'Continue de onde parou');
  await expect(agentReplies(page).nth(repliesBefore)).toContainText('Desenvolvedor');
});

test('"Enviar agora como novo pedido" interrompe e recomeça a fila do início', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await developerWorking(page);
  await sendMessage(page, 'Na verdade, valide CNPJ');
  const repliesBefore = await agentReplies(page).count();
  await page.getByTestId('queued-send-options').click();
  await page.getByTestId('queued-send-new-request').click();

  await expect(page.getByTestId('queued-messages')).toHaveCount(0);
  await expect(agentReplies(page).nth(repliesBefore)).toContainText('Planejador');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');
});

test('com um agente interrompido, "@" chama outro e a fila volta a onde estava', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await developerWorking(page);
  await page.getByTestId('stop-button').click();
  await expect(page.getByTestId('stop-button')).toHaveCount(0);
  await sendMessage(page, '@Planejador detalhe o plano');
  await expect(agentReplies(page).last()).toContainText('Planejador');
  await expect(page.getByTestId('user-message').last().getByTestId('message-routing')).toHaveCount(0);
  await expect(queueRail(page)).toHaveAttribute('data-status', 'cancelled');
});
