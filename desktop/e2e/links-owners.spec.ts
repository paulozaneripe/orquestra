import { mkdirSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import path from 'node:path';
import { test, expect, launchOrquestra, sendMessage, skipSetup } from './app';

test('GitLab pendente e GitHub com o nome retornado pela API', async ({ dataDir }, info) => {
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(
    path.join(dataDir, 'setup.json'),
    JSON.stringify({
      user: null,
      git: null,
      integrations: [{ kind: 'github', username: '@pat-example', baseUrl: 'https://github.com', verifiedAt: '2026-01-01T00:00:00Z' }],
    }),
  );
  const { app, page } = await launchOrquestra(dataDir);
  try {
    const gh = page.getByTestId('integration-github');
    const gl = page.getByTestId('integration-gitlab');
    await expect
      .poll(async () => {
        await page.evaluate(() => window.dispatchEvent(new CustomEvent('orquestra:setup-preview', { detail: 'integrations' })));
        return gh.isVisible();
      })
      .toBe(true);
    await expect(gh.getByText('@pat-example', { exact: true })).toBeVisible();
    await expect(gh.getByText('P', { exact: true })).toBeVisible();
    await expect(gh.getByTestId('integration-github-count')).toHaveText('1');
    await expect(gl.getByTestId('integration-gitlab-count')).toHaveText('0');
    await expect(gl.locator('input')).toHaveCount(0);
    await gl.screenshot({ path: info.outputPath('pendente.png') });
    await gh.screenshot({ path: info.outputPath('pessoal.png') });
    await gl.getByText('Adicionar token').click();
    await expect(gl.locator('input[type=password]')).toBeVisible();
    await gl.getByText('Cancelar').click();
    await expect(gl.locator('input')).toHaveCount(0);
    const swap = gh.getByTestId('integration-github-change');
    await expect(swap).toHaveCSS('border-top-style', 'solid');
    await expect(swap).toHaveCSS('color', 'rgb(255, 255, 255)');
    await expect(swap).toHaveCSS('border-top-color', 'rgb(255, 255, 255)');
    await page.evaluate(() => {
      const settings = JSON.parse(localStorage.getItem('orquestra.settings') ?? '{"state":{},"version":0}');
      settings.state.themeId = 'light';
      localStorage.setItem('orquestra.settings', JSON.stringify(settings));
    });
    await page.reload();
    await expect
      .poll(async () => {
        await page.evaluate(() => window.dispatchEvent(new CustomEvent('orquestra:setup-preview', { detail: 'integrations' })));
        return gh.isVisible();
      })
      .toBe(true);
    await expect(swap).toHaveCSS('color', 'rgb(17, 17, 17)');
    await expect(swap).toHaveCSS('border-top-color', 'rgb(17, 17, 17)');
    await gh.screenshot({ path: info.outputPath('pessoal-claro.png') });
  } finally {
    await app.close();
  }
});

test('tokens por proprietário', async ({ dataDir }, info) => {
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(
    path.join(dataDir, 'setup.json'),
    JSON.stringify({
      user: null,
      git: null,
      integrations: [
        { kind: 'gitlab', username: 'pat-example', baseUrl: 'https://gitlab.com', verifiedAt: '2026-01-01T00:00:00Z' },
        { kind: 'github', username: 'pat-example', baseUrl: 'https://github.com', verifiedAt: '2026-01-01T00:00:00Z' },
      ],
      githubOwners: ['Acme-Labs', 'DemoOrg', 'sample-team'],
    }),
  );
  const { app, page } = await launchOrquestra(dataDir);
  try {
    const card = page.getByTestId('integration-github');
    await expect
      .poll(async () => {
        await page.evaluate(() => window.dispatchEvent(new CustomEvent('orquestra:setup-preview', { detail: 'integrations' })));
        return card.isVisible();
      })
      .toBe(true);
    await expect(card.getByText('Acme-Labs', { exact: true })).toBeVisible();
    await expect(card.getByTestId('integration-github-count')).toHaveText('4');
    await expect(card.getByTestId('integration-github-remove')).toHaveCount(0);
    const lab = page.getByTestId('integration-gitlab');
    await expect(lab.getByText('@pat-example', { exact: true })).toBeVisible();
    await expect(lab.getByTestId('integration-gitlab-count')).toHaveText('1');
    await lab.screenshot({ path: info.outputPath('gitlab.png') });
    await lab.getByTestId('integration-gitlab-remove').click();
    await expect(lab.getByText('Confirmar remoção')).toBeVisible();
    await lab.getByText('Cancelar').click();
    await card.getByRole('button', { name: 'Remover · Acme-Labs' }).click();
    await expect(card.getByText('Confirmar remoção')).toBeVisible();
    await card.getByText('Cancelar').click();
    await card.screenshot({ path: info.outputPath('owners.png') });
    await card.getByText('Adicionar token').click();
    await expect(card.getByPlaceholder('Acme-Labs')).toBeVisible();
    await card.getByText('Cancelar', { exact: true }).click();
    await card.getByTestId('integration-github-owner-Acme-Labs-change').click();
    await expect(card.getByPlaceholder('Acme-Labs')).toBeDisabled();
    await card.getByText('Cancelar', { exact: true }).click();

    // Simula a validação sem consultar o cofre ou os servidores do usuário.
    const setup = await page.evaluate(() => window.orquestra!.invoke('setup.status'));
    await app.evaluate(({ ipcMain }, status) => {
      ipcMain.removeHandler('core:invoke');
      ipcMain.handle('core:invoke', (_, method, params) => {
        if (method === 'setup.githubOwnerToken' && params.action === 'test') {
          if (params.owner === 'DemoOrg') throw new Error('Token recusado');
          return status;
        }
        if (method !== 'setup.testIntegration') throw new Error(method);
        const ok = params.kind === 'github';
        return { setup: status, ok, message: ok ? 'Conexão OK com o GitHub.' : 'Token recusado pelo GitLab.' };
      });
    }, setup);
    for (const kind of ['github', 'gitlab']) {
      await page.getByTestId(`integration-${kind}-test`).click();
      const alert = page.getByTestId(`integration-${kind}-check`);
      await expect(alert).toContainText(kind === 'github' ? 'Conexão OK' : 'Token recusado');
      const blocks = await page.getByTestId(`${kind}-owners`).boundingBox();
      const result = await alert.boundingBox();
      expect(result!.y - blocks!.y - blocks!.height).toBeGreaterThanOrEqual(8);
      await page.getByTestId(`integration-${kind}`).screenshot({ path: info.outputPath(kind + '-check.png') });
    }
    const check = card.getByTestId('integration-github-check');
    await card.getByTestId('integration-github-owner-Acme-Labs-test').click();
    await expect(check).toContainText('Acme-Labs');
    await expect(card.getByRole('alert')).toHaveCount(1);
    await expect(check.locator('svg.tabler-icon-circle-check')).toBeVisible();
    await card.screenshot({ path: info.outputPath('owner-check.png') });
    await card.getByTestId('integration-github-owner-DemoOrg-test').click();
    await expect(check).toContainText('Token recusado');
    await expect(card.getByRole('alert')).toHaveCount(1);
    await card.getByTestId('integration-github-test').click();
    await expect(check).toContainText('Conexão OK');
    await expect(card.getByRole('alert')).toHaveCount(1);
    await expect(check.locator('svg.tabler-icon-circle-check')).toBeVisible();
  } finally {
    await app.close();
  }
});

test('cartão e menu de links', async ({ orquestra: { app, page } }, info) => {
  await skipSetup(page);

  await sendMessage(page, 'Veja [Fine-grained personal access tokens](https://github.com/settings/personal-access-tokens)');
  const link = page.locator('a[href="https://github.com/settings/personal-access-tokens"]').first();
  await expect(link).toBeVisible({ timeout: 12000 });
  await expect(page.getByText(/Use o botão de parar/)).toBeVisible();
  await link.hover();
  const preview = page.getByTestId('link-preview');
  await expect(preview).toContainText('github.com');
  await page.waitForTimeout(250);
  await preview.screenshot({ path: info.outputPath('preview.png') });
  await link.click({ button: 'right' });
  const menu = page.getByTestId('link-menu');
  await expect(menu).toBeVisible();
  await expect(menu.getByRole('menuitem')).toHaveText(['Abrir no navegador padrão', 'Copiar link', 'Salvar link como…']);
  await expect(menu.locator('a')).toHaveAttribute('target', '_blank');
  await page.waitForTimeout(250);
  await menu.screenshot({ path: info.outputPath('menu.png') });
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  const server = createServer((_, res) => res.end('OK'));
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  try {
    const addr = server.address();
    if (!addr || typeof addr === 'string') throw new Error();
    const url = 'http://127.0.0.1:' + addr.port;
    const download = app.evaluate(
      ({ session }) =>
        new Promise<string>((resolve) =>
          session.defaultSession.once('will-download', (event, item) => {
            const target = item.getURL();
            event.preventDefault();
            resolve(target);
          }),
        ),
    );
    await page.evaluate((u) => window.orquestra!.linkAction('save', u), url + '/sample.txt');
    expect(await download).toBe(url + '/sample.txt');
  } finally {
    server.close();
  }
});
