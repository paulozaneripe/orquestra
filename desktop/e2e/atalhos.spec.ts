import { expect, skipSetup, test, useDemoForAgents } from './app';

test('atalhos de teclado abrem a lista de atalhos, a busca e o painel de execuções', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  // Com LLM nos agentes, o campo da fila Padrão fica liberado (e pode receber o foco).
  await useDemoForAgents(page);
  // Valem até com o foco no campo de mensagem.
  await page.getByTestId('composer-input').focus();

  await page.keyboard.press('Control+/');
  const shortcuts = page.getByRole('dialog', { name: 'Atalhos de teclado' });
  await expect(shortcuts).toBeVisible();
  await expect(shortcuts).toContainText('Acompanhar execuções');
  await page.keyboard.press('Escape');
  await expect(shortcuts).toBeHidden();

  // Pelo botão das Configurações, a lista abre por cima delas (o clique falharia com ela coberta).
  await page.getByTestId('open-settings').click();
  await page.getByTestId('open-shortcuts').click();
  await shortcuts.getByRole('button').click();
  await expect(shortcuts).toBeHidden();
  const settings = page.getByRole('dialog', { name: 'Configurações' });
  await expect(settings).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(settings).toBeHidden();

  await page.keyboard.press('Control+Shift+E');
  await expect(page.getByTestId('run-overview')).toBeVisible();

  // Ctrl+1: chat novo na primeira fila (a Padrão), já com o foco no campo de mensagem.
  await page.keyboard.press('Control+1');
  await expect(page.getByTestId('run-overview')).toBeHidden();
  await expect(page.getByTestId('composer-input')).toBeFocused();

  await page.keyboard.press('Control+K');
  await expect(page.getByRole('dialog')).toBeVisible();
});
