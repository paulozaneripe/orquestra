import { expect, test } from './app';

test('a primeira abertura pede a configuração inicial antes do chat', async ({ orquestra: { page } }) => {
  await expect(page.getByTestId('setup-stepper')).toBeVisible();
  // A primeira etapa é o nome de quem usa o app; o chat só libera no fim.
  await expect(page.getByTestId('setup-user-name')).toBeVisible();
  await expect(page.getByTestId('composer-input')).toHaveCount(0);
  // O idioma pode ser escolhido antes do passo 1, no mesmo seletor das Configurações.
  await expect(page.getByTestId('language-select')).toBeVisible();
});
