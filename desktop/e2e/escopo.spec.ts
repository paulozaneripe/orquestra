import type { Page } from '@playwright/test';

import { expect, invokeCore, sendMessage, skipSetup, test, useDemoForAgents } from './app';

/** Situação da execução na coluna da fila (`RunStatus`). */
const queueRail = (page: Page) => page.getByTestId('queue-rail');
/** As respostas de um agente na conversa. */
const repliesOf = (page: Page, name: string) => page.getByTestId('message-agent').filter({ hasText: name });

test.beforeEach(async ({ orquestra: { page } }) => {
  await useDemoForAgents(page);
  // O plano segue sozinho: o teste é sobre quem atende o pedido.
  await invokeCore(page, 'queues.setFlow', { id: 'default', planApproval: 'never', publication: 'onClick' });
  await page.reload();
  await skipSetup(page);
});

test('chamar cada agente com @ preserva os demais e não atribui a escolha ao Orquestrador', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, 'Crie uma função que valide CPF, com testes');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 40_000 });
  await expect(page.getByTestId('message-routing')).toHaveCount(1);
  const agents = { tester: 'Testador', developer: 'Desenvolvedor', reviewer: 'Revisor', planner: 'Planejador', publisher: 'Publicador' };
  const circle = (id: string) => page.getByTestId('queue-rail-agent-' + id);
  for (const [id, name] of Object.entries(agents)) {
    const count = await page.getByTestId('message-agent').count();
    await sendMessage(page, '@' + name + (id === 'tester' ? ' rode os testes novamente' : ' confira seu resultado'));
    await expect(circle(id)).toHaveAttribute('data-state', 'active');
    for (const other of Object.keys(agents)) {
      if (other !== id) await expect(circle(other)).toHaveAttribute('data-state', 'succeeded');
    }
    await expect(queueRail(page)).toHaveAttribute('data-status', 'approved');
    await expect(page.getByTestId('user-message').last().getByTestId('message-routing')).toHaveCount(0);
    const replies = (await page.getByTestId('message-agent').allTextContents()).slice(count);
    expect(replies.length).toBeGreaterThan(0);
    expect(replies.every((reply) => reply.includes(name))).toBe(true);
    for (const other of Object.keys(agents)) await expect(circle(other)).toHaveAttribute('data-state', 'succeeded');
  }
});

test('"@" garante quem atende e o texto decide o que vem depois: só ele ou dele em diante', async ({ orquestra: { page } }) => {
  test.setTimeout(180_000);
  await page.getByTestId('queue-default').click();
  await expect(page.getByTestId('message-target')).toHaveCount(0);

  // Mesmo no primeiro pedido, só o Testador.
  await sendMessage(page, '@Testador confira a validação de CPF');
  await expect(page.getByTestId('user-message').locator('[data-mention="tester"]')).toHaveText('@Testador');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Testador')).toHaveCount(1);
  await expect(repliesOf(page, 'Planejador')).toHaveCount(0);
  await expect(page.getByTestId('message-routing')).toHaveCount(0);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
  await expect(repliesOf(page, 'Revisor')).toHaveCount(0);
  // A coluna mostra a fila inteira: quem não atua neste pedido fica de fora.
  for (const agentId of ['planner', 'developer', 'reviewer', 'publisher'])
    await expect(page.getByTestId(`queue-rail-agent-${agentId}`)).toHaveAttribute('data-state', 'outside');
  await expect(page.getByTestId('queue-rail-agent-tester')).toHaveAttribute('data-state', 'succeeded');

  // O texto pede para seguir até o Publicador, que não encontra um repositório.
  await sendMessage(page, '@Desenvolvedor corrija a validação e siga a fila');
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(1, { timeout: 90_000 });
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Testador')).toHaveCount(2);
  await expect(page.getByTestId('message-routing')).toHaveCount(0);
  await expect(repliesOf(page, 'Revisor').first()).toBeVisible();
  await expect(repliesOf(page, 'Publicador')).toHaveCount(1);
  await expect(page.getByTestId('queue-rail-agent-publisher')).toHaveAttribute('data-state', 'succeeded');
});

test('@Testador segue até o Publicador respeitando a parada da revisão', async ({ orquestra: { page } }) => {
  await invokeCore(page, 'queues.setFlow', {
    id: 'default',
    planApproval: 'never',
    publication: 'automatic',
    stepPolicies: { reviewer: 'always' },
  });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, '@Testador rode os testes e depois siga a fila');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingStepApproval', { timeout: 45_000 });
  await expect(repliesOf(page, 'Planejador')).toHaveCount(0);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
  await expect(repliesOf(page, 'Testador')).toHaveCount(1);
  await expect(repliesOf(page, 'Revisor').first()).toBeVisible();
  await expect(repliesOf(page, 'Publicador')).toHaveCount(0);
  await expect(page.getByTestId('message-routing')).toHaveCount(0);
  await page.getByTestId('step-approve').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved');
  await expect(repliesOf(page, 'Publicador')).toHaveCount(1);
  await expect(page.getByText(/Não há repositório vinculado a esta tarefa/)).toBeVisible();
  await expect(page.getByTestId('queue-rail-agent-publisher')).toHaveAttribute('data-state', 'succeeded');
});

test('Se a escolha falha, o agente chamado com "@" atende mesmo assim', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, '@Planejador falhe a escolha');
  await expect(repliesOf(page, 'Planejador')).toHaveCount(1, { timeout: 90_000 });
  await expect(page.getByTestId('message-routing')).toHaveCount(0);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
});

test('"@" sugere os agentes que podem atender: escolher um põe o nome no texto', async ({ orquestra: { page } }) => {
  await page.getByTestId('queue-default').click();
  const input = page.getByTestId('composer-input');
  const mentions = page.getByTestId('agent-mentions');
  await input.fill('@Re');
  await expect(mentions).toContainText('Revisor');
  // O Publicador também atende pedidos diretos de criação pelo chat.
  await input.fill('@P');
  await expect(mentions).toContainText('Planejador');
  await expect(mentions).toContainText('Publicador');
  await page.keyboard.press('Escape');
  await expect(mentions).toHaveCount(0);

  await input.fill('Por favor, @Tes');
  await expect(mentions).toContainText('Testador');
  await page.keyboard.press('Enter');
  await expect(input).toHaveValue('Por favor, @Testador ');
  // O nome fica na cor de link no campo, na mesma posição do texto digitado; um nome que não é de agente, não.
  const mirror = page.getByTestId('composer-mentions');
  await expect(mirror).toHaveText('Por favor, @Testador ');
  await expect(mirror.locator('[data-mention="tester"]')).toHaveText('@Testador');
  await input.fill('@Ninguém faça isso');
  await expect(mirror).toHaveCount(0);

  // Com o campo rolando, o texto desenhado ocupa a mesma altura do campo: as linhas quebram nos mesmos lugares.
  await input.fill(`@Testador ${'confira as palavrascompridas da validação de CPF; '.repeat(40)}\nfim\n`);
  const heights = await input.evaluate((field: HTMLTextAreaElement) => {
    const drawn = document.querySelector('[data-testid="composer-mentions"]') as HTMLElement;
    return {
      typed: field.scrollHeight,
      drawn: drawn.offsetHeight,
      offset: [field.scrollTop - field.clientTop, new DOMMatrix(getComputedStyle(drawn).transform).m42],
    };
  });
  // A última linha vazia só existe no campo.
  expect(Math.abs(heights.typed - heights.drawn)).toBeLessThanOrEqual(26);
  expect(heights.offset[1]).toBeCloseTo(-heights.offset[0], 0);
});
