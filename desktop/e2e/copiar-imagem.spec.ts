import { expect, sendMessage, skipSetup, test } from './app';

/** PNG de 2x2 pixels vermelhos. */
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==', 'base64');

test('o botão direito sobre uma imagem copia a imagem, no campo de mensagem e na mensagem enviada', async ({
  orquestra: { app, page },
}) => {
  await skipSetup(page);
  const clipboardHasImage = () => app.evaluate(({ clipboard }) => !clipboard.readImage().isEmpty());
  const copyFrom = async (image: ReturnType<typeof page.locator>) => {
    await app.evaluate(({ clipboard }) => clipboard.clear());
    await image.click({ button: 'right' });
    await page.getByTestId('copy-image').click();
    await expect.poll(clipboardHasImage).toBe(true);
    await expect(page.getByTestId('image-context-menu')).toBeHidden();
  };

  await page.getByTestId('attachment-input').setInputFiles({ name: 'pontos.png', mimeType: 'image/png', buffer: PNG });
  const chip = page.getByTestId('attachment-chip');
  await expect(chip).toHaveAttribute('data-status', 'ready');
  await copyFrom(chip.locator('img'));

  await sendMessage(page, 'veja a imagem');
  await copyFrom(page.getByTestId('message-attachments').locator('img').first());

  // Fora de uma imagem, o menu do app não abre.
  await page.getByTestId('composer-input').click({ button: 'right' });
  await expect(page.getByTestId('image-context-menu')).toBeHidden();
});

test('a prévia da imagem não tem moldura nem X: um clique nela fecha, com o cursor de zoom out', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await page.getByTestId('attachment-input').setInputFiles({ name: 'pontos.png', mimeType: 'image/png', buffer: PNG });
  await expect(page.getByTestId('attachment-chip')).toHaveAttribute('data-status', 'ready');

  await page.getByTestId('attachment-preview').click();
  const image = page.getByTestId('image-preview-image');
  await expect(image).toBeVisible();
  await expect(page.locator('.mantine-Modal-close')).toHaveCount(0);
  await expect(image).toHaveCSS('cursor', 'zoom-out');
  await image.click();
  await expect(image).toBeHidden();

  // Fora da imagem, o mesmo cursor, e o clique também fecha.
  await page.getByTestId('attachment-preview').click();
  await expect(image).toBeVisible();
  const cursorOutside = await page.evaluate(() => getComputedStyle(document.elementFromPoint(20, window.innerHeight - 20)!).cursor);
  expect(cursorOutside).toBe('zoom-out');
  await page.mouse.click(20, (page.viewportSize()?.height ?? 600) - 20);
  await expect(image).toBeHidden();
});
