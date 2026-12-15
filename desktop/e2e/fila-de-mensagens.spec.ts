import { expect, sendMessage, skipSetup, test } from './app';

const replyQuoting = (page: import('@playwright/test').Page, text: string) =>
  page.getByTestId('message-list').locator('blockquote', { hasText: text });

test('mensagem enviada durante a resposta entra na fila e sai sozinha quando a resposta termina', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await sendMessage(page, 'Primeira pergunta da fila');
  await expect(page.getByLabel('Respondendo')).toBeVisible();
  await sendMessage(page, 'Segunda pergunta, escrita durante a resposta');
  await sendMessage(page, 'Terceira pergunta, também na fila');

  const queued = page.getByTestId('queued-message');
  await expect(queued).toHaveCount(2);
  await expect(queued.first()).toContainText('Segunda pergunta');
  await expect(page.getByTestId('composer-input')).toHaveValue('');

  // Uma por resposta, na ordem; no fim a fila some e as três respostas estão na conversa.
  await expect(replyQuoting(page, 'Terceira pergunta, também na fila')).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('queued-messages')).toHaveCount(0);
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  const quoted = await page.getByTestId('message-list').locator('blockquote').allTextContents();
  expect(quoted.map((text) => text.trim().split(',')[0])).toEqual(['Primeira pergunta da fila', 'Segunda pergunta', 'Terceira pergunta']);
});

test('"Enviar agora" interrompe a resposta e manda a mensagem da fila na hora', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await sendMessage(page, 'Pergunta longa que vai ser interrompida');
  await expect(page.getByLabel('Respondendo')).toBeVisible();
  await sendMessage(page, 'Mensagem urgente');
  await page.getByTestId('queued-send-now').click();

  await expect(replyQuoting(page, 'Mensagem urgente')).toBeVisible();
  await expect(page.getByTestId('queued-messages')).toHaveCount(0);
  await expect(page.getByText('Interrompida', { exact: false }).first()).toBeVisible();
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
});

test('parar a resposta segura a fila; editar devolve o texto ao campo e remover tira da fila', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await sendMessage(page, 'Pergunta que vai ser parada');
  await expect(page.getByLabel('Respondendo')).toBeVisible();
  await sendMessage(page, 'Fica na fila depois de parar');
  await sendMessage(page, 'Esta vai ser removida');
  await page.getByTestId('stop-button').click();

  const list = page.getByTestId('queued-messages');
  await expect(list).toHaveAttribute('data-hold', 'interrupted');
  await expect(list).toContainText('Enviar agora');
  await expect(page.getByTestId('queued-message')).toHaveCount(2);

  await page.getByTestId('queued-remove').last().click();
  await expect(page.getByTestId('queued-message')).toHaveCount(1);
  await page.getByTestId('queued-edit').click();
  await expect(list).toHaveCount(0);
  await expect(page.getByTestId('composer-input')).toHaveValue('Fica na fila depois de parar');
  await expect(replyQuoting(page, 'Fica na fila')).toHaveCount(0);
});
