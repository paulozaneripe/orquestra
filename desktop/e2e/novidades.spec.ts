import { expect, skipSetup, test } from './app';

test('a primeira abertura não mostra novidades, e o histórico abre pelas Configurações', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  const appVersion = await page.evaluate(() =>
    (window as unknown as { orquestra: { getAppInfo: () => Promise<{ appVersion: string }> } }).orquestra
      .getAppInfo()
      .then((info) => info.appVersion),
  );
  // Quem acabou de instalar passa pela configuração inicial: a versão fica marcada como vista, sem janela.
  await expect
    .poll(() => page.evaluate(() => JSON.parse(localStorage.getItem('orquestra.settings') ?? '{}').state?.lastSeenVersion))
    .toBe(appVersion);
  await expect(page.getByRole('dialog')).toBeHidden();

  await page.getByTestId('open-settings').click();
  await page.getByTestId('settings-tab-about').click();
  await page.getByTestId('open-whats-new').click();
  const modal = page.getByRole('dialog', { name: 'Novidades do Orquestra' });
  await expect(modal).toBeVisible();
  const versions = modal.getByTestId('whats-new-version');
  await expect(versions.first()).toHaveAttribute('data-version', /^\d+\.\d+\.\d+$/);
  await expect(modal.getByTestId('whats-new-fixes').first()).toContainText('Correções');
  await expect(modal.getByText('Novas funcionalidades').first()).toBeVisible();
  await modal.getByTestId('whats-new-close').click();
  await expect(modal).toBeHidden();
});
