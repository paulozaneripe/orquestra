import { expect, test } from './app';

test('a primeira abertura pede a configuração inicial antes do chat', async ({ orquestra: { page } }) => {
  await expect(page.getByTestId('setup-stepper')).toBeVisible();
  // A primeira etapa é o nome de quem usa o app; o chat só libera no fim.
  await expect(page.getByTestId('setup-user-name')).toBeVisible();
  await expect(page.getByTestId('composer-input')).toHaveCount(0);
  // O idioma pode ser escolhido antes do passo 1, no mesmo seletor das Configurações.
  await expect(page.getByTestId('language-select')).toBeVisible();

  // O tema também, sem o atalho para as Configurações (que ainda não abrem).
  await page.getByTestId('theme-menu').click();
  await expect(page.getByTestId('theme-menu-appearance')).toHaveCount(0);
  const themeId = await page.locator('[data-testid^="theme-option-"]:not([aria-pressed="true"])').first().getAttribute('data-testid');
  const theme = page.getByTestId(themeId ?? '');
  await theme.click();
  await expect(theme).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');

  // E a procura de atualização: fora do app instalado ela não existe, e o botão fica desligado.
  await expect(page.getByTestId('setup-update-check')).toBeDisabled();
  await expect(page.getByTestId('setup-update-check')).toHaveAttribute('data-state', 'disabled');
  // Da mesma altura do seletor de idioma, ao lado dele.
  const updateBox = await page.getByTestId('setup-update-check').boundingBox();
  const languageBox = await page.getByTestId('language-select').boundingBox();
  expect(updateBox?.height).toBe(languageBox?.height);
});
