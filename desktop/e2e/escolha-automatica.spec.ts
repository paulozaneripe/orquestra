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
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);

  // Pedido só de análise: o Planejador, sem alterar arquivos.
  await sendMessage(page, 'Analise a arquitetura do cadastro, sem implementar');
  await expect(page.getByTestId('message-routing').last()).toHaveText('Escolha automática: Planejador · só ele · sem alterar arquivos');
  await expect(page.getByTestId('user-message')).toHaveCount(2);
  await expect(repliesOf(page, 'Planejador')).toHaveCount(2, { timeout: 90_000 });
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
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

  await page.getByTestId('auto-routing-option-1').click();
  await expect(routingStrip(page)).toHaveCount(0);
  await expect(page.getByTestId('message-routing')).toHaveText('Escolha automática: Testador · só ele');
  await expect(repliesOf(page, 'Testador')).toHaveCount(1, { timeout: 90_000 });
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
  await expect(page.getByTestId('message-routing')).toHaveText('Escolha automática: Fila inteira');
  await expect(repliesOf(page, 'Planejador')).toHaveCount(1, { timeout: 90_000 });
});
