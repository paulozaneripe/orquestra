import type { Page } from '@playwright/test';

import { DEMO_MODEL, expect, invokeCore, sendMessage, skipSetup, test, useDemoForAgents } from './app';

/** Situação da execução na coluna da fila (`RunStatus`). */
const queueRail = (page: Page) => page.getByTestId('queue-rail');

test.beforeEach(async ({ orquestra: { page } }) => {
  await useDemoForAgents(page);
  await page.getByTestId('queue-default').click();
});

test('a fila Padrão para no plano, segue com a aprovação e aparece concluída no painel', async ({ orquestra: { page } }) => {
  await sendMessage(page, 'Crie uma função que valide CPF, com testes');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');

  await page.getByTestId('approve-plan').click();
  const publisher = page.getByTestId('queue-rail-agent-publisher');
  await page.locator('[data-testid="queue-rail-agent-publisher"][data-state="active"]').waitFor({ timeout: 30_000 });
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 60_000 });
  await expect(publisher).toHaveAttribute('data-state', 'succeeded');
  await expect(page.getByText(/Não há repositório vinculado a esta tarefa/)).toBeVisible();
  await expect(page.getByTestId('project-offer')).toHaveCount(0);
  const title = (await page.getByTestId('chat-title').textContent()) ?? '';

  // Acompanhar execuções: a conversa concluída, contada no filtro, abre pela linha.
  await page.getByTestId('open-run-overview').click();
  const row = page.getByTestId('run-overview-row');
  await expect(row).toHaveCount(1);
  await expect(row).toHaveAttribute('data-activity', 'done');
  await expect(row.locator('[aria-label^="Publicador:"]')).toHaveAttribute('data-state', 'succeeded');
  await expect(row.getByTestId('run-overview-status')).toHaveText('Aprovada');
  await expect(page.getByTestId('run-overview-filter-done')).toContainText('1');
  await page.getByTestId('run-overview-filter-stopped').click();
  await expect(row).toHaveCount(0);
  await page.getByTestId('run-overview-filter-all').click();

  await row.click();
  await expect(page.getByTestId('run-overview')).toHaveCount(0);
  await expect(page.getByTestId('chat-title')).toHaveText(title);
  await expect(publisher).toHaveAttribute('data-state', 'succeeded');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved');

  // Na mesma conversa, só o pedido explícito volta a chamar o Publicador.
  await sendMessage(page, '@Publicador crie o repositório privado exemplo');
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Publicador' })).toHaveCount(2);
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('repetir os testes com volta preserva o Publicador concluído, seguir a fila o deixa pendente', async ({ orquestra: { page } }) => {
  await sendMessage(page, 'Crie uma função que valide CPF, com testes');
  await page.getByTestId('approve-plan').click();
  const rail = queueRail(page);
  const publisher = page.getByTestId('queue-rail-agent-publisher');
  const tester = page.getByTestId('queue-rail-agent-tester');
  await expect(rail).toHaveAttribute('data-status', 'approved', { timeout: 30_000 });
  await expect(publisher).toHaveAttribute('data-state', 'succeeded');

  // Fixamos a decisão do roteador para testar os dois destinos da mesma mensagem.
  const { items } = await invokeCore<{ items: { id: string }[] }>(page, 'conversations.list');
  const repeatTests = (afterRecipient: 'returnToPrevious' | 'followQueue') =>
    invokeCore(page, 'chat.send', {
      ...DEMO_MODEL,
      conversationId: items[0].id,
      queueId: null,
      content: 'rode os testes novamente',
      attachmentIds: [],
      permissionMode: 'ask',
      resumeAgentId: 'tester',
      afterRecipient,
    });
  await repeatTests('returnToPrevious');
  await expect(tester).toHaveAttribute('data-state', 'active');
  await expect(publisher).toHaveAttribute('data-state', 'succeeded');
  await expect(rail).toHaveAttribute('data-status', 'approved');
  await expect(publisher).toHaveAttribute('data-state', 'succeeded');
  await expect(page.getByText(/Não há repositório vinculado a esta tarefa/)).toHaveCount(1);

  await repeatTests('followQueue');
  await expect(tester).toHaveAttribute('data-state', 'active');
  await expect(publisher).toHaveAttribute('data-state', 'pending');
  await expect(rail).toHaveAttribute('data-status', 'approved', { timeout: 30_000 });
  await expect(publisher).toHaveAttribute('data-state', 'succeeded');
  await expect(page.getByText(/Não há repositório vinculado a esta tarefa/)).toHaveCount(2);
});

test('o pedido direto ao Publicador fica no chat sem abrir formulário', async ({ orquestra: { page } }) => {
  await sendMessage(page, '@Publicador crie um repositório privado chamado exemplo');
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Publicador' })).toHaveCount(1);
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Planejador' })).toHaveCount(0);
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('a reprovação volta ao Desenvolvedor até a fila esperar você e, encerrada, a conversa fica entre as paradas', async ({
  orquestra: { page },
}) => {
  test.setTimeout(180_000);
  // O Eco reprova sempre que o pedido diz isso.
  await sendMessage(page, 'Crie a validação de CPF e reprove sempre');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');
  await page.getByTestId('approve-plan').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 150_000 });
  await page.getByTestId('recovery-end').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'rejected');
  await expect(page.getByTestId('queue-rail-round')).toBeVisible();

  await page.getByTestId('open-run-overview').click();
  await page.getByTestId('run-overview-filter-stopped').click();
  const row = page.getByTestId('run-overview-row');
  await expect(row).toHaveCount(1);
  await expect(row).toHaveAttribute('data-activity', 'stopped');
  await expect(row).toContainText('volta 3');
});

test('mensagem na fila de mensagens espera a aprovação do plano e sai quando a execução termina', async ({ orquestra: { page } }) => {
  await sendMessage(page, 'Crie uma função que valide CPF, com testes');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'running');
  await sendMessage(page, 'Depois, documente a função no README');
  const queued = page.getByTestId('queued-messages');
  await expect(page.getByTestId('queued-message')).toHaveCount(1);

  // Parada no plano: a mensagem não vira a resposta ao plano.
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');
  await expect(queued).toHaveAttribute('data-hold', 'decision');
  await page.getByTestId('approve-plan').click();

  // Execução aprovada: a mensagem sai sozinha logo depois do veredito e começa outra execução, que para no plano dela.
  await expect(queued).toHaveCount(0, { timeout: 60_000 });
  const list = page.getByTestId('message-list');
  await expect(list.getByText('Depois, documente a função no README')).toBeVisible();
  await expect(list.getByText('Implementação aprovada pelo painel')).toBeVisible();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingPlanApproval');
});

test('parado num bloqueio, chamar o Publicador com @ resolve e o Desenvolvedor retoma', async ({ orquestra: { page } }) => {
  test.setTimeout(150_000);
  // Perguntando antes, o primeiro bloqueio espera você; encerrado, a execução fica bloqueada.
  await invokeCore(page, 'agents.configureBuiltIn', { id: 'publisher', modelSource: 'global', models: [], extraInstructions: '' });
  const queues = await invokeCore<{ id: string; name: string }[]>(page, 'queues.create', {
    name: 'Sem quem resolva',
    agentIds: ['developer', 'tester', 'reviewer', 'publisher'],
    recovery: 'askFirst',
  });
  const queue = queues.find((candidate) => candidate.name === 'Sem quem resolva')!;
  await page.reload();
  await skipSetup(page);
  await page.getByTestId(`queue-${queue.id}`).click();
  await sendMessage(page, 'Crie a função e simule um bloqueio');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 60_000 });
  await page.getByTestId('recovery-end').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'blocked');

  // O @ oferece o Publicador, que não atende pedidos novos mas pode destravar este.
  await page.getByTestId('composer-input').fill('@Pub');
  await page.getByTestId('agent-mention-publisher').click();
  await page.getByTestId('composer-input').pressSequentially('publique a dependência para gerar o snapshot');
  await page.getByTestId('send-button').click();
  await expect(page.getByTestId('message-routing').last()).toHaveText('Escolha automática: Publicador · resolve o bloqueio');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 60_000 });
  await expect(page.getByText('Publicador').first()).toBeVisible();
});
