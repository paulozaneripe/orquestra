import type { Page } from '@playwright/test';

import { expect, launchOrquestra, sendMessage, skipSetup, test } from './app';

test('o chat livre responde e a conversa continua lá depois de reabrir o app', async ({ orquestra: { app, page }, dataDir }) => {
  await skipSetup(page);
  await sendMessage(page, 'Olá, Eco: responda este teste');

  // O Eco cita a mensagem na resposta; a conversa entra na barra lateral.
  const messages = page.getByTestId('message-list');
  await expect(messages.locator('blockquote', { hasText: 'Olá, Eco: responda este teste' })).toBeVisible();
  await expect(page.getByTestId('conversation-item')).toHaveCount(1);
  // Fechar no meio da resposta a marca como interrompida: o teste espera ela terminar.
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  const title = (await page.getByTestId('chat-title').textContent()) ?? '';
  expect(title).not.toBe('Sem título');
  await app.close();

  const reopened = await launchOrquestra(dataDir);
  try {
    await skipSetup(reopened.page);
    const conversation = reopened.page.getByTestId('conversation-item');
    await expect(conversation).toHaveCount(1);
    await conversation.getByRole('button', { name: title }).click();
    await expect(reopened.page.getByTestId('chat-title')).toHaveText(title);
    await expect(reopened.page.getByTestId('message-list').locator('blockquote', { hasText: 'responda este teste' })).toBeVisible();
  } finally {
    await reopened.app.close();
  }
});

test('a busca acha a conversa pelo texto e abre ela', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await sendMessage(page, 'Primeira conversa sobre jabuticabas');
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  await page.getByTestId('new-chat').click();
  await sendMessage(page, 'Segunda conversa sobre outra fruta');
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  await expect(page.getByTestId('conversation-item')).toHaveCount(2);

  await page.getByTestId('open-search').click();
  await page.getByTestId('conversation-search-input').fill('jabuticabas');
  const results = page.getByTestId('conversation-search-results').getByRole('button');
  await expect(results).toHaveCount(1);
  await results.click();
  await expect(page.getByTestId('chat-title')).toContainText('jabuticabas');
});

test('o + das filas e o aviso do Criar fila abrem o chat livre com o pedido da fila começado', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  const composer = page.getByTestId('composer-input');
  const prompt = 'Crie uma fila de orquestração para ';

  // Numa conversa de fila, "Descrever no chat livre" volta ao chat livre, com o começo do pedido no campo.
  await page.getByTestId('queue-default').click();
  await page.getByTestId('create-queue').click();
  await page.getByTestId('create-queue-describe').click();
  await expect(composer).toHaveValue(prompt);
  await expect(composer).toBeFocused();
  await expect(page.locator('[data-active]', { has: page.getByTestId('queue-default') })).toHaveCount(0);

  // "Montar fila" abre o editor, que oferece o mesmo caminho; o aviso não aparece ao editar.
  await composer.fill('');
  await page.getByTestId('create-queue').click();
  await page.getByTestId('create-queue-build').click();
  await page.getByTestId('queue-editor-describe-open').click();
  await expect(page.getByTestId('queue-editor')).toHaveCount(0);
  await expect(composer).toHaveValue(prompt);
});

test('acompanhando o chat, o fim fica acima do campo mesmo quando a mensagem cresce sem mensagem nova', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await sendMessage(page, 'Olá, Eco: responda este teste');
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  const list = page.getByTestId('message-list');
  // Como as ferramentas que o agente chama: a última mensagem cresce sem mensagem nova na lista.
  const growLastMessage = () =>
    list.evaluate((el) => {
      const block = document.createElement('div');
      block.style.height = '1500px';
      el.firstElementChild?.lastElementChild?.appendChild(block);
    });
  const distanceToEnd = () => list.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight);

  await growLastMessage();
  await expect.poll(distanceToEnd).toBeLessThan(2);

  // Quem rolou para cima continua onde estava.
  await list.hover();
  await page.mouse.wheel(0, -600);
  await expect(page.getByTestId('follow-latest')).toBeVisible();
  await growLastMessage();
  await expect.poll(distanceToEnd).toBeGreaterThan(1000);
});

test('valores em reais na mesma linha não viram fórmula; fórmula entre $$ continua', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await sendMessage(page, 'Venda 00100045 (R$ 48,52), Venda 00100044 (R$ 48,52) e a área $$\\pi r^2$$');
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  const reply = page.getByTestId('message-list').locator('blockquote').last();
  await expect(reply).toContainText('Venda 00100045 (R$ 48,52), Venda 00100044 (R$ 48,52) e a área');
  await expect(reply.locator('.katex')).toHaveCount(1);
});

/** Escolhe o esforço no menu do modelo do chat, como a pessoa faz. */
async function chooseEffort(page: Page, label: string) {
  await page.getByTestId('model-selector').click();
  await page.getByTestId('effort-selector').getByText(label, { exact: true }).click();
  await page.keyboard.press('Escape');
}

test('a escolha do modelo do chat livre vale para o próximo chat livre, também depois de reabrir o app', async ({
  orquestra: { app, page },
  dataDir,
}) => {
  await skipSetup(page);
  // Sem escolha, o chat livre começa no primeiro modelo pequeno e barato: o Eco, no esforço baixo.
  const effort = page.getByTestId('model-selector-effort');
  await expect(page.getByTestId('model-selector')).toContainText('Eco (local)');
  await expect(effort).toHaveText('Baixo');

  // O Eco tem um modelo só: o esforço escolhido mostra que a escolha foi lembrada.
  await chooseEffort(page, 'Alto');
  await page.getByTestId('new-chat').click();
  await expect(effort).toHaveText('Alto');

  await app.close();
  const reopened = await launchOrquestra(dataDir);
  try {
    await skipSetup(reopened.page);
    await expect(reopened.page.getByTestId('model-selector-effort')).toHaveText('Alto');
  } finally {
    await reopened.app.close();
  }
});
