import { expect, sendMessage, skipSetup, test } from './app';

/** PNG de 2x2 pixels vermelhos. */
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==', 'base64');

test('todos os anexos são quadrados e usam o mesmo botão de remoção', async ({ orquestra: { page } }, info) => {
  await skipSetup(page);
  const draft = page.getByTestId('composer-input');
  await draft.fill('Confira as imagens');
  await page
    .getByTestId('attachment-input')
    .setInputFiles([
      ...['antes.png', 'depois.png'].map((name) => ({ name, mimeType: 'image/png', buffer: PNG })),
      { name: 'Cifras Melódicas Gospel para violão.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.7\n...') },
      { name: 'notas.txt', mimeType: 'text/plain', buffer: Buffer.from('oi') },
    ]);
  const chips = page.getByTestId('attachment-chip');
  await expect(chips).toHaveCount(4);
  const first = chips.first();
  const style = (chip: typeof first) =>
    chip.getByTestId('attachment-remove').evaluate((el) => {
      const css = getComputedStyle(el);
      return [css.width, css.height, css.top, css.right, css.backgroundColor, css.color];
    });
  await page.mouse.move(0, 0);
  const normal = await style(first);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  for (const chip of await chips.all()) {
    await expect(chip).toHaveAttribute('data-status', 'ready');
    await expect(chip).toHaveCSS('width', '122px');
    await expect(chip).toHaveCSS('height', '122px');
    const button = chip.getByTestId('attachment-remove');
    await expect(button).toHaveCSS('opacity', '1');
    expect(await style(chip)).toEqual(normal);
    await button.hover();
    await expect
      .poll(() =>
        button.evaluate((el) => {
          const color = getComputedStyle(el);
          const probe = document.createElement('span');
          probe.style.color = el.closest('[data-mantine-color-scheme="dark"]')
            ? 'color-mix(in srgb, var(--o-text-dimmed) 75%, var(--o-text))'
            : 'var(--o-text)';
          el.appendChild(probe);
          const matches = color.backgroundColor === getComputedStyle(probe).color;
          probe.remove();
          return matches;
        }),
      )
      .toBe(true);
    await expect(button).toHaveCSS('transform', 'matrix(1.08, 0, 0, 1.08, 0, 0)');
    expect((await style(chip))[5]).toBe(normal[5]);
  }
  await page.getByTestId('composer-attachments').screenshot({ path: info.outputPath('anexos.png') });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(chips.last().getByTestId('attachment-remove')).toHaveCSS('transform', 'none');
  await expect(first.locator('img')).toHaveCSS('object-fit', 'cover');
  await expect(first.getByTestId('attachment-remove')).toHaveCSS('opacity', '1');
  await first.getByTestId('attachment-remove').click();
  await expect(chips).toHaveCount(3);
  await expect(chips.first().getByTestId('attachment-preview')).toHaveAccessibleName(/depois.png/);
  await expect(chips.last().getByText('notas.txt')).toBeVisible();
  await expect(draft).toHaveValue('Confira as imagens');
});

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
