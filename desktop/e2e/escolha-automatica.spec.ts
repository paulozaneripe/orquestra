import type { Page } from '@playwright/test';

import { THEMES } from '../src/theme/themes';
import { expect, invokeCore, sendMessage, skipSetup, test, useDemoForAgents } from './app';

// O Eco faz o papel do LLM do Orquestrador: escolhe pelas palavras do pedido ("rode os testes" → Testador, analise → Planejador só
// de consulta, "quem deve revisar" → pergunta, "falhe a escolha" → resposta fora do formato, o resto → fila inteira).

const repliesOf = (page: Page, name: string) => page.getByTestId('message-agent').filter({ hasText: name });
const routingStrip = (page: Page) => page.getByTestId('auto-routing');

test.beforeEach(async ({ orquestra: { page } }) => {
  await useDemoForAgents(page);
  await invokeCore(page, 'queues.setFlow', { id: 'default', planApproval: 'never', publication: 'onClick' });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('queue-default').click();
});

test('anexos saem do campo antes da escolha e voltam ao cancelar', async ({ orquestra: { page } }) => {
  const png = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 600;
    canvas.height = 60;
    return canvas.toDataURL().split(',')[1];
  });
  await page.getByTestId('composer-input').fill('Confira os anexos');
  await page.getByTestId('attachment-input').setInputFiles([
    { name: 'larga.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') },
    { name: 'notas.txt', mimeType: 'text/plain', buffer: Buffer.from('oi') },
  ]);
  const chips = page.getByTestId('attachment-chip');
  await expect(chips).toHaveCount(2);
  await expect(chips.last()).toHaveAttribute('data-status', 'ready');
  await page.getByTestId('send-button').click();
  const snapshot = await routingStrip(page).evaluate(() => {
    const image = document.querySelector('[data-testid="message-attachments"] img');
    const result = {
      chips: document.querySelectorAll('[data-testid="attachment-chip"]').length,
      width: image?.getBoundingClientRect().width,
      height: image?.getBoundingClientRect().height,
      fit: image && getComputedStyle(image).objectFit,
    };
    document.querySelector<HTMLButtonElement>('[data-testid="stop-button"]')!.click();
    return result;
  });
  expect(snapshot).toEqual({ chips: 0, width: 122, height: 122, fit: 'cover' });
  await expect(chips).toHaveCount(2);
  await expect(page.getByTestId('composer-input')).toHaveValue('Confira os anexos');
});

test('O balão aparece antes da escolha em cada tema e cancelar restaura o texto', async ({ orquestra: { page } }) => {
  const input = page.getByTestId('composer-input');
  const rgb = (hex: string) =>
    'rgb(' +
    hex
      .slice(1)
      .match(/../g)!
      .map((pair) => parseInt(pair, 16))
      .join(', ') +
    ')';
  for (const { id, palette } of THEMES) {
    await page.getByTestId('theme-menu').click();
    await page.getByTestId('theme-option-' + id).click();
    await page.keyboard.press('Escape');
    const prompt = 'Teste de escolha no tema ' + id;
    await input.fill(prompt);
    await page.getByTestId('send-button').click();
    const status = await routingStrip(page).evaluate((el) => {
      const dots = el.querySelectorAll('span > span');
      const stop = document.querySelector<HTMLButtonElement>('[data-testid="stop-button"]')!;
      const result = {
        text: el.textContent,
        color: getComputedStyle(el).color,
        background: getComputedStyle(el).backgroundColor,
        dots: dots.length,
        accent: getComputedStyle(dots[0]).backgroundColor,
        prompt: document.querySelector('[data-testid="user-message"]')?.textContent,
        routing: document.querySelector('[data-testid="message-routing"]')?.textContent,
        label: stop.getAttribute('aria-label'),
      };
      stop.click();
      return result;
    });
    expect(status, id).toEqual({
      text: 'Escolhendo agente…',
      color: rgb(palette.textDimmed),
      background: rgb(palette.main),
      dots: 3,
      accent: rgb(palette.accent),
      prompt,
      routing: undefined,
      label: 'Cancelar escolha do agente',
    });
    await expect(input).toHaveValue(prompt);
    await expect(routingStrip(page)).toHaveCount(0);
    await expect(page.getByTestId('user-message')).toHaveCount(0);
  }
});

test('Automático: o pedido vai a quem a escolha indicar, com a linha da escolha abaixo da mensagem', async ({ orquestra: { page } }) => {
  test.setTimeout(180_000);
  await expect(page.getByTestId('composer-input')).toHaveAttribute('placeholder', /chame um agente com @/);
  // A conversa vazia oferece, abaixo do campo, outros jeitos de começar (a fila Padrão já está escolhida).
  await expect(page.getByTestId('start-describeQueue')).toBeVisible();
  await expect(page.getByTestId('start-freeChat')).toBeVisible();
  await expect(page.getByTestId('start-softwareDevelopment')).toHaveCount(0);

  await sendMessage(page, 'Rode os testes da validação de CPF');
  await expect(page.getByTestId('message-routing').first()).toHaveText('Escolha automática: Testador · só ele');
  await expect(page.getByTestId('queue-rail')).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Testador')).toHaveCount(1);
  await expect(page.getByTestId('message-agent')).toHaveCount(1);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);

  // Pedido só de análise: o Planejador, sem alterar arquivos.
  await sendMessage(page, 'Analise a arquitetura do cadastro, sem implementar');
  await expect(page.getByTestId('message-routing').last()).toHaveText('Escolha automática: Planejador · sem alterar arquivos');
  await expect(page.getByTestId('user-message')).toHaveCount(2);
  await expect(repliesOf(page, 'Planejador')).toHaveCount(1, { timeout: 90_000 });
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
});

test('consultar o trabalho preserva a fila mesmo se o roteador indicar todos e o plano exigir aprovação', async ({
  orquestra: { page },
}) => {
  await invokeCore(page, 'queues.setFlow', { id: 'default', planApproval: 'always', publication: 'onClick' });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, 'Crie uma calculadora de descontos');
  const rail = page.getByTestId('queue-rail');
  await expect(rail).toHaveAttribute('data-status', 'awaitingPlanApproval');
  await expect(page.getByTestId('message-list').getByTestId('approve-plan')).toBeInViewport();
  await page.getByTestId('approve-plan').click();
  await expect(page.getByTestId('decision-answer')).toContainText('Aprovar');
  await expect(rail).toHaveAttribute('data-status', 'approved', { timeout: 45_000 });

  const before = await page.getByTestId('message-agent').count();
  await sendMessage(page, 'rode os testes novamente');
  await expect(page.getByTestId('message-routing').last()).toHaveText('Escolha automática: Testador · só ele');
  await expect(page.getByTestId('queue-rail-agent-tester')).toHaveAttribute('data-state', 'active');
  for (const id of ['planner', 'developer', 'reviewer', 'publisher']) {
    await expect(page.getByTestId('queue-rail-agent-' + id)).toHaveAttribute('data-state', 'succeeded');
  }
  await expect(rail).toHaveAttribute('data-status', 'approved');
  await expect(page.getByTestId('message-agent')).toHaveCount(before + 1);
  await expect(page.getByTestId('message-agent').last()).toContainText('Testador');
  await expect(page.getByTestId('approve-plan')).toHaveCount(0);

  for (const [question, name] of [
    ['o que foi implementado?', 'Desenvolvedor'],
    ['resuma a fila inteira', 'Planejador'],
  ]) {
    const replies = page.getByTestId('message-agent');
    const count = await replies.count();
    await sendMessage(page, question);
    await expect(page.getByTestId('message-routing').last()).toHaveText('Escolha automática: ' + name + ' · sem alterar arquivos');
    await expect(replies.nth(count)).toContainText(name);
    await expect(rail).toHaveAttribute('data-status', 'approved');
    await expect(replies).toHaveCount(count + 1);
    await expect(page.getByTestId('approve-plan')).toHaveCount(0);
    for (const id of ['planner', 'developer', 'tester', 'reviewer', 'publisher'])
      await expect(page.getByTestId('queue-rail-agent-' + id)).toHaveAttribute('data-state', 'succeeded');
  }
});

test('uma consulta no chat novo não pede plano e não impede um pedido de trabalho depois', async ({ orquestra: { page } }) => {
  await invokeCore(page, 'queues.setFlow', { id: 'default', planApproval: 'always', publication: 'onClick' });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, 'Explique o objetivo da fila');
  const rail = page.getByTestId('queue-rail');
  await expect(rail).toHaveAttribute('data-status', 'completed', { timeout: 30_000 });
  await expect(page.getByTestId('approve-plan')).toHaveCount(0);
  await sendMessage(page, '@Planejador prepare o plano para a calculadora');
  await expect(rail).toHaveAttribute('data-status', 'awaitingPlanApproval', { timeout: 30_000 });
  await expect(page.getByTestId('approve-plan')).toBeVisible();
});

test('Pedido ambíguo: a pergunta aparece antes de qualquer agente e a resposta escolhida envia o pedido', async ({
  orquestra: { page },
}) => {
  test.setTimeout(180_000);
  await sendMessage(page, 'Quem deve revisar a validação de CPF?');
  await expect(routingStrip(page)).toHaveAttribute('data-phase', 'clarify');
  await expect(routingStrip(page)).toContainText('Quem deve revisar?');
  await expect(page.getByTestId('user-message')).toHaveCount(1);
  await expect(page.getByTestId('message-routing')).toHaveCount(0);

  const chat = page.getByTestId('message-list');
  await expect(chat.getByTestId('auto-routing')).toBeInViewport();
  await page.getByTestId('auto-routing-option-0').focus();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByTestId('auto-routing-option-1')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(routingStrip(page)).toHaveCount(0);
  await expect(page.getByTestId('message-routing')).toHaveText('Escolha automática: Testador · só ele');
  await expect(repliesOf(page, 'Testador')).toHaveCount(1, { timeout: 90_000 });
  await expect(chat.getByTestId('decision-answer')).toContainText('O Testador');
  await expect(chat.locator('[data-selected=true]')).toBeDisabled();
  await expect(page.getByTestId('queue-rail')).toHaveAttribute('data-status', 'approved');
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('conversation-item').getByRole('button').first().click();
  await expect(chat.getByTestId('decision-record')).toContainText('Quem deve revisar?');
  await expect(chat.locator('[data-selected=true]')).toBeDisabled();
});

test('Escolha que falha: tentar de novo, cancelar (o texto volta ao campo) ou mandar para a fila inteira', async ({
  orquestra: { page },
}) => {
  const input = page.getByTestId('composer-input');
  await sendMessage(page, 'Falhe a escolha, por favor');
  await expect(routingStrip(page)).toHaveAttribute('data-phase', 'failed');
  await expect(input).toHaveValue('');

  await page.getByTestId('auto-routing-retry').click();
  await expect(routingStrip(page)).toHaveAttribute('data-phase', 'failed');
  await expect(page.getByTestId('user-message')).toHaveCount(1);

  await page.getByTestId('auto-routing-cancel').click();
  await expect(routingStrip(page)).toHaveCount(0);
  await expect(input).toHaveValue('Falhe a escolha, por favor');
  await expect(page.getByTestId('user-message')).toHaveCount(0);

  // A fila inteira, sem perguntar de novo: a escolha foi à mão, então não há linha de escolha automática.
  await page.getByTestId('send-button').click();
  await page.getByTestId('auto-routing-whole').click();
  await expect(page.getByTestId('user-message')).toHaveCount(1);
  await expect(repliesOf(page, 'Planejador')).toHaveCount(1, { timeout: 90_000 });
  await expect(page.getByTestId('message-routing')).toHaveCount(0);
});

test('No modo "Perguntar sempre", o pedido que altera arquivos espera o Começar', async ({ orquestra: { page } }) => {
  test.setTimeout(180_000);
  await page.getByTestId('open-settings').click();
  await page.getByTestId('settings-tab-agents').click();
  // Só os modelos pequenos das contas prontas: o Eco, padrão por ser o do LLM global.
  await expect(page.getByTestId('orchestration-router-model')).toContainText('· padrão');
  await page.getByTestId('orchestration-see-examples').click();
  await expect(page.getByTestId('orchestration-examples')).toContainText('Testador · só ele');
  // O primeiro Esc fecha o balão; o segundo, as Configurações.
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('orchestration-examples')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.getByTestId('permission-mode').click();
  await page.getByTestId('permission-mode-ask').click();

  await sendMessage(page, 'Crie a função validaCpf');
  await expect(routingStrip(page)).toHaveAttribute('data-phase', 'confirm');
  await expect(page.getByTestId('message-routing')).toHaveText('Escolha automática: Fila inteira');
  await expect(page.getByTestId('user-message')).toHaveCount(1);
  await page.getByTestId('auto-routing-start').click();
  await expect(page.getByTestId('decision-answer')).toContainText('Começar');
  await expect(page.getByTestId('message-routing')).toHaveText('Escolha automática: Fila inteira');
  await expect(repliesOf(page, 'Planejador')).toHaveCount(1, { timeout: 90_000 });
});

test('Pergunta na conversa em todos os temas, resposta livre e cancelamento', async ({ orquestra: { page } }, info) => {
  const input = page.getByTestId('composer-input');
  await sendMessage(page, 'Quem deve revisar a validação de CPF?');
  const card = page.getByTestId('message-list').getByTestId('auto-routing');
  await expect(card).toHaveAttribute('data-phase', 'clarify');
  for (const { id } of THEMES) {
    await page.getByTestId('theme-menu').click();
    await page.getByTestId('theme-option-' + id).click();
    await page.keyboard.press('Escape');
    await expect(card).toBeInViewport();
    expect(await card.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    await expect(page.getByTestId('theme-option-' + id)).toBeHidden();
    if (id === 'light' || id === 'dracula') await card.screenshot({ path: info.outputPath(id + '.png'), animations: 'disabled' });
  }
  await page.getByTestId('auto-routing-write').click();
  await expect(input).toBeFocused();
  await input.fill('Quero comparar as alternativas primeiro');
  await input.press('Enter');
  await expect(page.getByTestId('decision-answer')).toHaveText('Quero comparar as alternativas primeiro');
  await expect(card).toHaveAttribute('data-phase', 'clarify');
  await page.getByTestId('auto-routing-cancel').click();
  await expect(input).toHaveValue(/Quem deve revisar a validação/);
  await expect(input).toHaveValue(/Quero comparar as alternativas primeiro/);
  await expect(page.getByTestId('decision-record')).toHaveCount(0);
});

test('Uma pergunta do Orquestrador segura a próxima mensagem na fila', async ({ orquestra: { page } }) => {
  await sendMessage(page, 'Implemente uma função de exemplo');
  await expect(page.getByTestId('queue-rail')).toHaveAttribute('data-status', 'running');
  await sendMessage(page, 'Quem deve revisar a validação de CPF?');
  await sendMessage(page, 'Rode os testes novamente');
  await expect(routingStrip(page)).toHaveAttribute('data-phase', 'clarify', { timeout: 45000 });
  await expect(page.getByTestId('queued-messages')).toHaveAttribute('data-hold', 'decision');
  await expect(page.getByTestId('queued-message')).toHaveCount(1);
  await page.getByTestId('auto-routing-option-1').click();
  await expect(page.getByTestId('decision-answer')).toContainText('O Testador');
  await expect(page.getByTestId('queued-message')).toHaveCount(0);
  await expect(page.getByTestId('user-message').last()).toContainText('Rode os testes novamente');
});

test('Aprovação de plano no histórico permanece inativa após recarregar', async ({ orquestra: { page } }) => {
  await invokeCore(page, 'queues.setFlow', { id: 'default', planApproval: 'always', publication: 'onClick' });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, 'Crie a função de exemplo');
  const chat = page.getByTestId('message-list');
  await expect(chat.getByTestId('approve-plan')).toBeInViewport();
  await chat.getByTestId('discard-plan').click();
  await expect(chat.getByTestId('decision-answer')).toHaveText('Descartar');
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('conversation-item').getByRole('button').first().click();
  await expect(chat.getByTestId('decision-answer')).toHaveText('Descartar');
  await expect(chat.getByTestId('approve-plan')).toHaveCount(0);
  await expect(chat.locator('[data-selected=true]')).toBeDisabled();
});
