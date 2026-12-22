import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { expect, invokeCore, launchOrquestra, skipSetup, test } from './app';

interface SavedQueue {
  id: string;
  name: string;
  agentIds: string[];
  recovery?: string;
  maxUnattendedReturns?: number;
}

test('o editor da fila padrão separa equipe, paradas e "Quando der errado"; só a equipe é travada', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await page.getByRole('button', { name: 'Editar fila Padrão' }).click();
  const editor = page.getByTestId('queue-editor');

  // Equipe: travada, com a contagem de agentes na aba e sem alça nem remover.
  await expect(page.getByTestId('queue-tab-team')).toContainText('5');
  // O cadeado ao lado do nome explica a trava no balão.
  await page.getByTestId('queue-locked').hover();
  await expect(page.getByRole('tooltip')).toContainText('A equipe e a ordem da fila padrão são fixas');
  await expect(editor.getByRole('button', { name: /^Mover / })).toHaveCount(0);
  await expect(page.getByTestId('queue-add-agent')).toHaveCount(0);

  // Paradas: o plano no Planejador, o resultado de quem aceita essa parada e a publicação no fim.
  await page.getByTestId('queue-tab-stops').click();
  await expect(page.getByTestId('queue-plan-approval')).toContainText('Planejador · Aprovação do plano');
  for (const agentId of ['developer', 'tester', 'reviewer'])
    await expect(page.getByTestId(`queue-result-approval-${agentId}`)).toHaveAttribute('data-value', 'never');
  await expect(page.getByTestId('queue-result-approval-planner')).toHaveCount(0);
  await expect(page.getByTestId('queue-publication')).toHaveAttribute('data-value', 'onClick');
  // A frase cita quem vem depois; no último antes do Publicador, a execução termina.
  await expect(page.getByTestId('queue-result-approval-developer')).toContainText('Segue direto para Testador, mesmo com dúvidas');
  await expect(page.getByTestId('queue-result-approval-reviewer')).toContainText('Termina a execução, mesmo com dúvidas');

  // Quando der errado: só quem decide, com o Orquestrador primeiro; a escolha muda mesmo na fila travada e é gravada.
  await page.getByTestId('queue-tab-recovery').click();
  const recovery = page.getByTestId('queue-recovery');
  await expect(recovery).toHaveAttribute('data-value', 'orchestrator');
  const modes = await recovery
    .locator('[data-testid^="queue-recovery-"]')
    .evaluateAll((cards) => cards.map((c) => c.getAttribute('data-testid')));
  expect(modes).toEqual(['queue-recovery-orchestrator', 'queue-recovery-askFirst']);
  await expect(recovery).toContainText('Vale quando um agente reprova ou bloqueia.');
  // A pausa automática só interessa a quem deixa o Orquestrador resolver: perguntando antes, a fila sempre espera.
  const maxReturns = page.getByTestId('queue-unattended-returns');
  const increase = page.getByTestId('queue-unattended-returns-increase');
  const decrease = page.getByTestId('queue-unattended-returns-decrease');
  const trail = page.getByTestId('queue-unattended-trail');
  await expect(maxReturns).toHaveText('3');
  await expect(trail).toHaveText('Refaz123Você decide');
  for (let i = 0; i < 2; i++) await decrease.click();
  await expect(trail).toHaveText('Refaz1Você decide');
  await expect(decrease).toBeDisabled();
  for (let i = 0; i < 9; i++) await increase.click();
  await expect(maxReturns).toHaveText('10');
  await expect(increase).toBeDisabled();
  for (let i = 0; i < 5; i++) await decrease.click();
  await expect(maxReturns).toHaveText('5');
  await page.getByTestId('queue-recovery-askFirst').click();
  await expect(recovery).toHaveAttribute('data-value', 'askFirst');
  await expect(maxReturns).toHaveCount(0);
  await page.getByTestId('queue-editor-submit').click();
  await expect(editor).toHaveCount(0);

  const queues = await invokeCore<SavedQueue[]>(page, 'queues.list');
  const saved = queues.find((q) => q.id === 'default');
  expect([saved?.recovery, saved?.maxUnattendedReturns]).toEqual(['askFirst', 5]);
  await page.getByRole('button', { name: 'Editar fila Padrão' }).click();
  await page.getByTestId('queue-tab-recovery').click();
  await expect(page.getByTestId('queue-recovery')).toHaveAttribute('data-value', 'askFirst');
});

test('numa fila personalizada a equipe muda: tirar o Publicador tira a publicação das paradas', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await invokeCore(page, 'queues.create', {
    name: 'Correções rápidas',
    agentIds: ['planner', 'developer', 'tester', 'reviewer', 'publisher'],
    planApproval: 'always',
    publication: 'onClick',
  });
  await page.reload();
  await skipSetup(page);
  await page.getByRole('button', { name: 'Editar fila Correções rápidas' }).click();

  await expect(page.getByTestId('queue-tab-team')).toContainText('5');
  await page.getByRole('button', { name: 'Remover Publicador da fila' }).click();
  await expect(page.getByTestId('queue-tab-team')).toContainText('4');

  await page.getByTestId('queue-tab-stops').click();
  await expect(page.getByTestId('queue-plan-approval')).toHaveCount(1);
  await expect(page.getByTestId('queue-publication')).toHaveCount(0);
  await page.getByTestId('queue-result-approval-tester-always').click();

  await page.getByTestId('queue-tab-recovery').click();
  await page.getByTestId('queue-recovery-askFirst').click();
  await page.getByTestId('queue-editor-submit').click();
  await expect(page.getByTestId('queue-editor')).toHaveCount(0);

  const queue = (await invokeCore<(SavedQueue & { stepPolicies?: Record<string, string> })[]>(page, 'queues.list')).find(
    (q) => q.name === 'Correções rápidas',
  );
  expect(queue?.agentIds).toEqual(['planner', 'developer', 'tester', 'reviewer']);
  expect(queue?.stepPolicies).toEqual({ tester: 'always' });
  expect(queue?.recovery).toBe('askFirst');
});

test('duplicar a fila padrão abre uma fila nova igual, destravada, que só é criada ao confirmar', async ({ orquestra: { page } }) => {
  await skipSetup(page);
  await page.getByRole('button', { name: 'Editar fila Padrão' }).click();
  // O que mudou no editor (e ainda não foi salvo) vai junto para a cópia.
  await page.getByTestId('queue-tab-recovery').click();
  await page.getByTestId('queue-recovery-askFirst').click();
  await page.getByTestId('queue-tab-team').click();
  await page.getByTestId('queue-duplicate').click();

  const editor = page.getByTestId('queue-editor');
  await expect(page.getByTestId('queue-locked')).toHaveCount(0);
  await expect(page.getByTestId('queue-tab-team')).toContainText('5');
  expect((await invokeCore<SavedQueue[]>(page, 'queues.list')).length).toBe(1);
  await page.getByRole('button', { name: 'Remover Revisor da fila' }).click();
  await page.getByTestId('queue-editor-submit').click();
  await expect(editor).toHaveCount(0);

  const copy = (await invokeCore<SavedQueue[]>(page, 'queues.list')).find((q) => q.name === 'Padrão (cópia)');
  expect(copy?.agentIds).toEqual(['planner', 'developer', 'tester', 'publisher']);
  expect(copy?.recovery).toBe('askFirst');
  expect((await invokeCore<SavedQueue[]>(page, 'queues.list')).find((q) => q.id === 'default')?.recovery).toBe('orchestrator');
});

test('a fase de um agente personalizado confere a ordem, e o aviso fica na linha do agente fora do lugar', async ({
  orquestra: { page },
}) => {
  await skipSetup(page);
  // O "Dev backend" nasce pelo editor de agente, escolhendo a fase; o "Testador backend" vem pronto.
  const appearance = { glyph: 'flask', color: '#E8590C' };
  await invokeCore(page, 'agents.create', { name: 'Testador backend', systemPrompt: 'Teste o backend.', appearance, phase: 'validation' });
  await page.reload();
  await skipSetup(page);
  await page.getByRole('button', { name: 'Editar fila Padrão' }).click();
  await page.getByTestId('queue-duplicate').click();
  await page.getByRole('button', { name: 'Criar agente' }).click();
  const agentEditor = page.getByTestId('agent-editor');
  await agentEditor.getByLabel('Nome').fill('Dev backend');
  await agentEditor.getByRole('textbox', { name: /^Instruções/ }).fill('Implemente o backend.');
  await page.getByTestId('agent-phase').click();
  await page.getByRole('option', { name: /Desenvolvimento/ }).click();
  await agentEditor.getByRole('button', { name: 'Criar agente' }).click();
  await expect(agentEditor).toHaveCount(0);

  const agents = await invokeCore<{ id: string; name: string; phase?: string }[]>(page, 'agents.list');
  const dev = agents.find((a) => a.name === 'Dev backend');
  const tester = agents.find((a) => a.name === 'Testador backend');
  expect(dev?.phase).toBe('development');

  // O Testador backend antes do Dev backend: a linha do Dev avisa e salvar fica bloqueado.
  const order = ['planner', tester!.id, dev!.id, 'publisher'];
  const problem = await invokeCore<{ agentId: string; message: string }>(page, 'queues.validateOrder', { agentIds: order });
  expect(problem).toEqual({ agentId: dev!.id, message: 'Dev backend precisa vir antes de Testador backend.' });
  const fine = await invokeCore(page, 'queues.validateOrder', { agentIds: ['planner', dev!.id, tester!.id, 'publisher'] });
  expect(fine).toBeNull();

  await page.getByTestId('queue-add-agent').click();
  await page.getByRole('option', { name: 'Testador backend' }).click();
  await page.getByTestId('queue-add-agent').click();
  await page.getByRole('option', { name: 'Dev backend' }).click();
  // Quem tem fase entra no lugar dela: sem aviso. Levar o Dev backend para depois do Testador backend acusa a linha dele.
  const devRow = page.getByTestId(`queue-agent-${dev!.id}`);
  await expect(devRow).not.toHaveAttribute('data-problem', 'true');
  await page.getByRole('button', { name: /^Mover Dev backend/ }).focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(devRow).toHaveAttribute('data-problem', 'true');
  await expect(devRow.getByTestId('queue-agent-problem')).toContainText('Dev backend precisa vir antes de Testador.');
  await expect(page.getByTestId('queue-editor-submit')).toBeDisabled();
});

test('a publicação só fala do comentário na tarefa com o YouTrack conectado', async ({ dataDir }) => {
  // Mesmo app, primeiro sem o YouTrack e depois com a conexão gravada na pasta de dados do teste (nada é chamado de verdade).
  const publicationText = async () => {
    const { app, page } = await launchOrquestra(dataDir);
    try {
      await skipSetup(page);
      await page.getByRole('button', { name: 'Editar fila Padrão' }).click();
      await page.getByTestId('queue-tab-stops').click();
      const publication = page.getByTestId('queue-publication');
      await expect(publication).toContainText('Espera o seu clique antes de publicar');
      await publication.getByRole('radio', { name: 'Aprovar cada passo' }).click();
      await expect(publication).toHaveAttribute('data-value', 'approveEachStep');
      return await publication.innerText();
    } finally {
      await app.close();
    }
  };

  expect(await publicationText()).toContain('O MR só sai depois do seu OK');

  const connection = { kind: 'youtrack', baseUrl: 'https://youtrack.example.com', username: 'teste', verifiedAt: '2026-01-01T00:00:00Z' };
  writeFileSync(path.join(dataDir, 'setup.json'), JSON.stringify({ user: null, git: null, integrations: [connection] }));
  expect(await publicationText()).toContain('O MR e o comentário só saem depois do seu OK');
});
