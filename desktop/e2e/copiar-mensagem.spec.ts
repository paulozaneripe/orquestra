import { expect, sendMessage, skipSetup, test } from './app';

/** PNG de 2x2 pixels vermelhos. */
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==', 'base64');

test('copiar a própria mensagem leva os anexos, que voltam como anexos ao colar no campo de mensagem', async ({
  orquestra: { app, page },
}) => {
  await skipSetup(page);
  await page.getByTestId('attachment-input').setInputFiles([
    { name: 'pontos.png', mimeType: 'image/png', buffer: PNG },
    { name: 'notas.txt', mimeType: 'text/plain', buffer: Buffer.from('linha um\nlinha dois') },
  ]);
  await expect(page.getByTestId('attachment-chip')).toHaveCount(2);
  for (const chip of await page.getByTestId('attachment-chip').all()) await expect(chip).toHaveAttribute('data-status', 'ready');
  await sendMessage(page, 'olhe os dois anexos');

  const userMessage = page.getByTestId('user-message').last();
  await userMessage.hover();
  await userMessage.getByTestId('copy-message').click();
  await expect.poll(() => app.evaluate(({ clipboard }) => clipboard.readText())).toBe('olhe os dois anexos');
  expect(await app.evaluate(({ clipboard }) => clipboard.readImage().isEmpty())).toBe(false);

  const input = page.getByTestId('composer-input');
  await input.click();
  await page.keyboard.press('Control+V');
  await expect(input).toHaveValue('olhe os dois anexos');
  const chips = page.getByTestId('composer-attachments').getByTestId('attachment-chip');
  await expect(chips).toHaveCount(2);
  await expect(chips.filter({ hasText: 'pontos.png' })).toHaveAttribute('data-status', 'ready');
  await expect(chips.filter({ hasText: 'notas.txt' })).toHaveAttribute('data-status', 'ready');
});
