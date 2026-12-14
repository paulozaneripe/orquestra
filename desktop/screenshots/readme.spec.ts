import path from 'node:path';

import type { Locator, Page } from '@playwright/test';

import { expect, invokeCore, launchOrquestra, sendMessage, skipSetup, test, useDemoForAgents } from '../e2e/app';

const OUTPUT_DIR = path.resolve(__dirname, '..', '..', 'docs', 'screenshots');
const REPO_DIR = path.resolve(__dirname, '..', '..');

/** Janela inteira, como quem usa o app vê. */
const shotWindow = (page: Page, name: string) => page.screenshot({ path: path.join(OUTPUT_DIR, `${name}.png`) });
/** Só os elementos (modal, menu e o botão que o abriu), no menor retângulo que cobre todos, com uma margem em volta. */
async function shotElements(page: Page, elements: Locator[], name: string, margin = 0): Promise<void> {
  const boxes = await Promise.all(elements.map((element) => element.boundingBox()));
  if (boxes.some((box) => !box)) throw new Error(`sem caixa para ${name}`);
  const left = Math.min(...boxes.map((box) => box!.x));
  const top = Math.min(...boxes.map((box) => box!.y));
  const right = Math.max(...boxes.map((box) => box!.x + box!.width));
  const bottom = Math.max(...boxes.map((box) => box!.y + box!.height));
  const viewport = page.viewportSize() ?? { width: 1360, height: 860 };
  const x = Math.max(0, left - margin);
  const y = Math.max(0, top - margin);
  const clip = {
    x,
    y,
    width: Math.min(viewport.width - x, right - left + margin * 2),
    height: Math.min(viewport.height - y, bottom - top + margin * 2),
  };
  await page.screenshot({ path: path.join(OUTPUT_DIR, `${name}.png`), clip });
}

/** Só um elemento (modal, menu), com uma margem em volta. */
const shotElement = (page: Page, element: Locator, name: string, margin = 0) => shotElements(page, [element], name, margin);

const queueRail = (page: Page) => page.getByTestId('queue-rail');
const modal = (page: Page) => page.locator('.mantine-Modal-content').last();
const scrollChatToEnd = (page: Page) =>
  page.getByTestId('message-list').evaluate((list) => {
    list.scrollTop = list.scrollHeight;
  });

/** Rola só a lista de mensagens (nunca a janela) até o primeiro `selector` com o texto, um pouco abaixo do topo. */
const scrollChatTo = (page: Page, selector: string, text: string) =>
  page.getByTestId('message-list').evaluate(
    (list, [selector, text]) => {
      const target = [...list.querySelectorAll(selector)].find((element) => element.textContent?.includes(text));
      if (target) list.scrollTop += target.getBoundingClientRect().top - list.getBoundingClientRect().top - 24;
    },
    [selector, text] as const,
  );

/** Chat novo na fila Padrão com o pedido; espera a fila chegar a `status`. */
async function startQueueRun(page: Page, request: string, status: string): Promise<void> {
  await page.getByTestId('queue-default').click();
  await sendMessage(page, request);
  await expect(queueRail(page)).toHaveAttribute('data-status', status);
}

test('imagens do README', async ({}, testInfo) => {
  const { app, page } = await launchOrquestra(testInfo.outputPath('user-data'));
  try {
    // Configuração inicial: a primeira etapa, com o nome digitado.
    await expect(page.getByTestId('setup-user-name')).toBeVisible();
    await page.getByTestId('setup-user-name').fill('Ana Souza');
    await page.waitForTimeout(400);
    await shotWindow(page, 'configuracao-inicial');
    await invokeCore(page, 'setup.saveUserProfile', { name: 'Ana Souza', avatarColor: '#8250DF' });
    await useDemoForAgents(page);

    // Fila Padrão: plano esperando, Desenvolvedor atuando com o painel aberto e o veredito com o botão Publicar.
    await startQueueRun(page, 'Ajuste o rodapé da tela de pagamentos para telas pequenas', 'awaitingPlanApproval');
    await page.waitForTimeout(600);
    await shotWindow(page, 'plano-aguardando-aprovacao');
    await page.getByTestId('approve-plan').click();
    await expect(page.getByTestId('queue-rail-agent-developer')).toHaveAttribute('data-state', 'active');
    await page.getByTestId('queue-rail-expand').click();
    await page.waitForTimeout(500);
    await shotWindow(page, 'fila-em-andamento');
    await page.getByTestId('queue-rail-expand').click();
    await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
    await scrollChatToEnd(page);
    await page.waitForTimeout(600);
    await shotWindow(page, 'veredito-do-painel');

    // Bloqueio do Desenvolvedor esperando a resposta.
    await startQueueRun(page, 'Crie a validação de CPF no cadastro e simule um bloqueio', 'awaitingPlanApproval');
    await page.getByTestId('approve-plan').click();
    await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingBlockerAnswer', { timeout: 90_000 });
    await scrollChatToEnd(page);
    await page.waitForTimeout(600);
    await shotWindow(page, 'bloqueio-aguardando');

    // Mais conversas para o painel: reprovada, com falha e um plano esperando.
    await startQueueRun(page, 'Revise o cálculo de juros do boleto e reprove sempre', 'awaitingPlanApproval');
    await page.getByTestId('approve-plan').click();
    await expect(queueRail(page)).toHaveAttribute('data-status', 'rejected', { timeout: 150_000 });
    await startQueueRun(page, 'Migre o relatório de vendas e simule uma falha', 'awaitingPlanApproval');
    await page.getByTestId('approve-plan').click();
    await expect(queueRail(page)).toHaveAttribute('data-status', 'failed', { timeout: 90_000 });
    await startQueueRun(page, 'Documente a API de clientes no README do serviço', 'awaitingPlanApproval');
    await page.getByTestId('open-run-overview').click();
    await expect(page.getByTestId('run-overview-row')).toHaveCount(5);
    await page.waitForTimeout(600);
    await shotWindow(page, 'acompanhar-execucoes');

    // Chat livre: a amostra de formatos e uma mensagem com anexos.
    await page.getByTestId('new-chat').click();
    await sendMessage(page, 'Mostre os formatos que o chat desenha');
    await expect(page.getByTestId('question-card')).toBeVisible();
    await expect(page.getByLabel('Respondendo')).toHaveCount(0);
    await page.waitForTimeout(1500);
    await scrollChatTo(page, 'h2', 'Fluxograma');
    await page.waitForTimeout(600);
    await shotWindow(page, 'formatos-do-chat');

    await page.getByTestId('new-chat').click();
    await page
      .getByTestId('attachment-input')
      .setInputFiles([
        path.join(REPO_DIR, 'docs', 'analise-orquestra.pdf'),
        path.join(REPO_DIR, 'desktop', 'build', 'icon.png'),
        path.join(REPO_DIR, 'desktop', 'src', 'utils', 'dates.ts'),
      ]);
    await expect(page.getByTestId('attachment-chip')).toHaveCount(3);
    await sendMessage(page, 'Resuma o que tem em cada anexo');
    await expect(page.getByLabel('Respondendo')).toHaveCount(0);
    await page.getByTestId('message-list').evaluate((list) => {
      list.scrollTop = 0;
    });
    await page.waitForTimeout(800);
    await shotWindow(page, 'anexos');

    // Seletor de modelo e esforço (chat livre) e o menu de tema do cabeçalho.
    await page.getByTestId('model-selector').click();
    const modelMenu = page.locator('.mantine-Popover-dropdown').filter({ has: page.getByTestId('model-cascade') });
    await expect(modelMenu).toBeVisible();
    await page.waitForTimeout(400);
    await shotElement(page, modelMenu, 'seletor-de-modelo');
    await page.keyboard.press('Escape');
    await page.getByTestId('theme-menu').click();
    await expect(page.getByTestId('theme-menu-panel')).toBeVisible();
    await page.waitForTimeout(400);
    await shotElement(page, page.getByTestId('theme-menu-panel'), 'temas');
    await page.keyboard.press('Escape');

    // Troca rápida de idioma no cabeçalho (com a bandeira) e a lista de atalhos de teclado.
    await page.getByTestId('language-menu').click();
    await expect(page.getByTestId('language-menu-panel')).toBeVisible();
    await page.waitForTimeout(400);
    await shotElements(page, [page.getByTestId('language-menu'), page.getByTestId('language-menu-panel')], 'idioma', 8);
    await page.keyboard.press('Escape');
    await page.keyboard.press('Control+/');
    const shortcuts = page.getByRole('dialog', { name: 'Atalhos de teclado' });
    await expect(shortcuts).toBeVisible();
    await page.waitForTimeout(400);
    await shotElement(page, shortcuts, 'atalhos-de-teclado');
    await page.keyboard.press('Escape');

    // LLMs de verdade nos agentes, só para as imagens das Configurações (nenhuma fila roda depois disso): Claude Sonnet
    // como LLM global e, no Revisor, juízes extras de Claude Opus e GPT, para haver debate.
    const providers = await invokeCore<{ id: string; models: { id: string }[] }[]>(page, 'providers.list');
    const modelsOf = (providerId: string) =>
      providers.find((provider) => provider.id === providerId)?.models.map((model) => model.id) ?? [];
    const pick = (providerId: string, part: string) => modelsOf(providerId).find((id) => id.includes(part)) ?? modelsOf(providerId)[0];
    await invokeCore(page, 'agents.setGlobalModel', {
      model: { providerId: 'anthropic', model: pick('anthropic', 'sonnet'), effort: 'medium' },
    });
    await invokeCore(page, 'agents.configureBuiltIn', {
      id: 'reviewer',
      modelSource: 'global',
      models: [
        { providerId: 'anthropic', model: pick('anthropic', 'opus'), effort: 'high' },
        { providerId: 'openai', model: modelsOf('openai')[0], effort: 'medium' },
      ],
      extraInstructions: '',
    });
    await page.reload();
    await skipSetup(page);

    // Configurações: provedores, LLM global, instruções adicionais, juízes do Revisor e o editor de fila.
    await page.getByTestId('open-settings').click();
    await page.getByTestId('settings-tab-providers').click();
    await page.waitForTimeout(800);
    await shotElement(page, modal(page), 'provedores');
    await page.getByTestId('settings-tab-agents').click();
    await page.waitForTimeout(1000);
    await shotElement(page, modal(page), 'llm-global');
    await page.locator('[data-testid="agent-row-planner"] button').last().click();
    await page.getByTestId('agent-extra-instructions').fill('Escreva os planos em tópicos curtos e cite os arquivos afetados.');
    await page.waitForTimeout(400);
    await shotElement(page, modal(page), 'instrucoes-adicionais');
    await modal(page).locator('.mantine-Modal-close').click();
    await page.waitForTimeout(500);
    await page.locator('[data-testid="agent-row-reviewer"] button').last().click();
    await page.waitForTimeout(800);
    await shotElement(page, modal(page), 'painel-de-juizes');
    await modal(page).locator('.mantine-Modal-close').click();
    await page.waitForTimeout(500);
    await modal(page).locator('.mantine-Modal-close').click();
    await page.waitForTimeout(500);
    await page.getByTestId('create-queue').click();
    await expect(page.getByTestId('queue-editor')).toBeVisible();
    await page.waitForTimeout(800);
    await shotElement(page, modal(page), 'criar-fila');
    await page.keyboard.press('Escape');

    // Aprovação de ferramenta com o Claude Haiku de verdade (esforço baixo): o comando que só consulta roda direto e a
    // criação do arquivo espera a aprovação, que é negada depois da imagem.
    const receipt = await invokeCore<{ conversationId: string }>(page, 'chat.send', {
      queueId: null,
      providerId: 'anthropic',
      model: 'claude-haiku-5-5',
      content: 'Rode `git --version` e depois crie o arquivo notas.txt na pasta atual com o texto "lembrar de revisar o rodapé".',
      attachmentIds: [],
      effort: 'low',
      permissionMode: 'ask',
    });
    await page.reload();
    await skipSetup(page);
    await page.getByTestId('conversation-item').first().getByRole('button').first().click();
    // O git --version (comando) é aprovado; a imagem é a da criação do arquivo, com o diff.
    await expect(page.getByTestId('tool-approval')).toBeVisible({ timeout: 180_000 });
    if (await page.getByTestId('tool-approval').filter({ hasText: 'git --version' }).count()) {
      await page.getByTestId('tool-approve').click();
      await expect(page.getByTestId('tool-approval').filter({ hasText: 'notas.txt' })).toBeVisible({ timeout: 180_000 });
    }
    await scrollChatToEnd(page);
    await page.waitForTimeout(800);
    await shotWindow(page, 'aprovacao-de-ferramenta');
    await page.getByTestId('tool-deny').click();
    await invokeCore(page, 'chat.cancel', { conversationId: receipt.conversationId });
  } finally {
    await app.close();
  }
});
