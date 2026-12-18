import type { Page } from '@playwright/test';

import { expect, sendMessage, skipSetup, test } from './app';

/** Ocorrências destacadas agora (todas e a atual). */
function highlightSizes(page: Page) {
  return page.evaluate(() => [CSS.highlights.get('orquestra-find')?.size ?? 0, CSS.highlights.get('orquestra-find-current')?.size ?? 0]);
}

test('Ctrl+F acha no chat o que foi dito lá atrás, sem ligar para maiúsculas e acentos', async ({ orquestra: { page } }) => {
  test.setTimeout(180_000);
  await skipSetup(page);
  await sendMessage(page, 'Lá no começo falamos de AÇAÍ com granola');
  await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  // Mais de uma página de mensagens (40): a primeira só volta à tela quando o histórico carrega.
  for (let index = 1; index <= 21; index++) {
    await sendMessage(page, `Mensagem de enchimento número ${index}`);
    await expect(page.getByLabel('Respondendo')).toHaveCount(0);
  }
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('conversation-item').first().click();
  await expect(page.getByTestId('older-messages')).toBeAttached();

  await page.keyboard.press('Control+F');
  const input = page.getByTestId('find-input');
  await expect(input).toBeFocused();
  await input.fill('acai');
  // A mensagem e a citação dela na resposta do Eco, depois de o histórico carregar.
  await expect(page.getByTestId('find-count')).toHaveText(/^1\/[2-9]$/);
  await expect(page.getByTestId('older-messages')).toHaveCount(0);
  expect(await highlightSizes(page)).toEqual([expect.any(Number), 1]);
  const [total] = await highlightSizes(page);
  expect(total).toBeGreaterThanOrEqual(2);

  await input.press('Enter');
  await expect(page.getByTestId('find-count')).toHaveText(new RegExp(`^2/${total}$`));
  await input.press('Shift+Enter');
  await expect(page.getByTestId('find-count')).toHaveText(new RegExp(`^1/${total}$`));

  await input.fill('palavra que não existe');
  await expect(page.getByTestId('find-count')).toHaveText('0/0');

  await input.press('Escape');
  await expect(page.getByTestId('find-bar')).toHaveCount(0);
  expect(await highlightSizes(page)).toEqual([0, 0]);
});

test('Ctrl+F acha no editor do AGENTS.md e o Esc fecha só a busca', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await page.getByTestId('open-settings').click();
  await page.getByTestId('settings-tab-providers').click();
  await page.getByTestId('providers-subtab-agents-md').click();
  await page.getByTestId('agents-md-global-open').click();
  const editor = page.getByTestId('agents-md-editor-modal').locator('xpath=ancestor::*[@role="dialog"]').locator('textarea');
  await editor.fill(
    [
      '# Regras',
      '',
      'Use sempre a função calcularTotal.',
      ...Array.from({ length: 80 }, (_, i) => `linha ${i}`),
      'Por último, calcularTotal de novo.',
    ].join('\n'),
  );

  // Como no Chrome, a busca começa pelo que está na tela: o editor volta ao topo antes.
  await editor.evaluate((textarea) => (textarea.scrollTop = 0));
  await page.keyboard.press('Control+F');
  await expect(page.getByTestId('find-input')).toBeFocused();
  await page.getByTestId('find-input').fill('calcularTOTAL');
  await expect(page.getByTestId('find-count')).toHaveText('1/2');
  await page.getByTestId('find-input').press('Enter');
  await expect(page.getByTestId('find-count')).toHaveText('2/2');
  // A segunda fica no fim do texto: o editor rolou até ela.
  expect(await editor.evaluate((textarea) => textarea.scrollTop)).toBeGreaterThan(0);

  await page.getByTestId('find-input').press('Escape');
  await expect(page.getByTestId('find-bar')).toHaveCount(0);
  await expect(editor).toBeVisible();
});
