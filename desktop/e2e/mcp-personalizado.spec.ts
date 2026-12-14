import path from 'node:path';

import { expect, skipSetup, test } from './app';

/** Servidor MCP de teste (stdio, em Node): listar_notas é leitura, gravar_nota é ação. */
const NOTES_SERVER = path.resolve(__dirname, 'fixtures', 'mcp-notas.mjs');

test('um servidor MCP personalizado entra pelo JSON colado, conecta e tem o acesso das ferramentas ajustável', async ({
  orquestra: { page },
}) => {
  await skipSetup(page);
  await page.getByTestId('open-settings').click();
  await page.getByTestId('settings-tab-mcp').click();
  await expect(page.getByTestId('custom-mcp-servers')).toContainText('Nenhum servidor personalizado ainda.');

  // Sem segredos: as variáveis iriam para o cofre do Windows de verdade.
  await page.getByTestId('mcp-server-add').click();
  const editor = page.getByRole('dialog', { name: 'Adicionar servidor MCP' });
  await expect(editor.getByTestId('mcp-server-submit')).toBeDisabled();
  await editor.getByTestId('mcp-import-toggle').click();
  const config = { mcpServers: { Notas: { command: 'node', args: [NOTES_SERVER] } } };
  await editor.getByTestId('mcp-import-text').fill(JSON.stringify(config, null, 2));
  await editor.getByRole('button', { name: 'Ler' }).click();
  await expect(editor.getByTestId('mcp-server-name')).toHaveValue('Notas');
  await expect(editor.getByTestId('mcp-server-command')).toHaveValue('node');
  await expect(editor.getByTestId('mcp-server-args')).toHaveValue(NOTES_SERVER);
  await editor.getByTestId('mcp-server-submit').click();
  await expect(editor).toBeHidden();

  const card = page.getByTestId('mcp-server-notas');
  await expect(card.getByTestId('mcp-server-status')).toHaveText('Conectado · 2 ferramentas');
  await expect(card).toContainText('2 ferramentas · 1 ação');

  // O servidor marca listar_notas como leitura; gravar_nota vira leitura por escolha do usuário.
  await card.getByTestId('mcp-server-tools-toggle').click();
  await expect(card.getByTestId('mcp-tool-listar_notas').getByRole('radio', { name: 'Leitura' })).toBeChecked();
  const write = card.getByTestId('mcp-tool-gravar_nota');
  await expect(write.getByRole('radio', { name: 'Ação' })).toBeChecked();
  await write.getByText('Leitura').click();
  await expect(write).toContainText('Escolha sua; o servidor marca como Ação.');
  await expect(card).toContainText('2 ferramentas · 0 ações');

  // O campo do Switch fica escondido sob o trilho: o clique vai pelo rótulo dele.
  await card.getByRole('switch', { name: 'Ligar ou desligar Notas' }).locator('xpath=..').click();
  await expect(card.getByTestId('mcp-server-status')).toHaveText('Desligado');

  await card.getByTestId('mcp-server-edit').click();
  const edit = page.getByRole('dialog', { name: 'Editar Notas' });
  await edit.getByTestId('mcp-server-remove').click();
  await edit.getByTestId('mcp-server-remove').click();
  await expect(edit).toBeHidden();
  await expect(page.getByTestId('custom-mcp-servers')).toContainText('Nenhum servidor personalizado ainda.');
  await expect(page.getByRole('dialog', { name: 'Configurações' })).toBeVisible();
});
