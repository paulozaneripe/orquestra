import { expect, launchOrquestra, skipSetup, test } from './app';

test('com o Windows em inglês o app abre em inglês e a escolha de idioma fica gravada', async ({ dataDir }) => {
  const english = await launchOrquestra(dataDir, 'en-US');
  await skipSetup(english.page);
  const runOverview = english.page.getByTestId('open-run-overview');
  await expect(runOverview).toHaveText('Track runs');
  // A fila Padrão vem do núcleo, também no idioma do app.
  await expect(english.page.getByTestId('queue-default')).toContainText('Default');

  // Configurações > Geral > Idioma: Português (Brasil). A tela recarrega no idioma novo.
  await english.page.getByTestId('open-settings').click();
  await english.page.getByTestId('language-select').click();
  await english.page.getByRole('option', { name: 'Português (Brasil)' }).click();
  await skipSetup(english.page);
  await expect(english.page.getByTestId('open-run-overview')).toHaveText('Acompanhar execuções');
  await expect(english.page.getByTestId('queue-default')).toContainText('Padrão');
  await english.app.close();

  // Reaberto com o Windows ainda em inglês, a escolha vale.
  const reopened = await launchOrquestra(dataDir, 'en-US');
  await skipSetup(reopened.page);
  await expect(reopened.page.getByTestId('open-run-overview')).toHaveText('Acompanhar execuções');

  // Troca rápida pelo cabeçalho: seguir o Windows (em inglês) volta ao inglês.
  await reopened.page.getByTestId('language-menu').click();
  await reopened.page.getByRole('menuitem', { name: 'Seguir o Windows (English)' }).click();
  await skipSetup(reopened.page);
  await expect(reopened.page.getByTestId('open-run-overview')).toHaveText('Track runs');
  await reopened.app.close();
});
