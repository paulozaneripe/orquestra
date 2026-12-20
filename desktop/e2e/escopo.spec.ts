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

test('"Para:" num pedido novo: só o Testador (com o Planejador antes) e depois até o Desenvolvedor, sem publicar', async ({
  orquestra: { page },
}) => {
  test.setTimeout(180_000);
  await page.getByTestId('queue-default').click();
  const chip = page.getByTestId('message-target');
  await expect(chip).toHaveText('Para: Fila inteira');

  // Só o Testador: a conversa ainda não tem onde trabalhar, então o Planejador vai antes; ninguém mais atua.
  await chip.click();
  await page.getByTestId('request-scope-tester').click();
  await expect(page.getByTestId('request-scope-reach-onlyAgent')).toContainText('Só ele');
  await page.getByTestId('request-scope-reach-onlyAgent').click();
  await expect(chip).toHaveText('Para: Testador · só ele');
  await sendMessage(page, 'Rode os testes da validação de CPF');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Planejador')).toHaveCount(1);
  await expect(repliesOf(page, 'Testador')).toHaveCount(1);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
  await expect(repliesOf(page, 'Revisor')).toHaveCount(0);
  // Depois do envio, o próximo pedido volta para a fila inteira.
  await expect(chip).toHaveText('Para: Fila inteira');

  // Até o Desenvolvedor: a fila anda do início até ele e para, sem o Testador nem o Revisor.
  await chip.click();
  await page.getByTestId('request-scope-developer').click();
  await page.getByTestId('request-scope-reach-upToAgent').click();
  await expect(chip).toHaveText('Para: Desenvolvedor · até ele');
  await sendMessage(page, 'Crie a função validaCpf');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'completed', { timeout: 90_000 });
  await expect(repliesOf(page, 'Planejador')).toHaveCount(2);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(1);
  await expect(repliesOf(page, 'Testador')).toHaveCount(1);
  await expect(repliesOf(page, 'Publicador')).toHaveCount(0);
});

test('"@" sugere os agentes do pedido: escolher um põe o nome no texto e manda o pedido só para ele', async ({ orquestra: { page } }) => {
  test.setTimeout(180_000);
  await page.getByTestId('queue-default').click();
  const input = page.getByTestId('composer-input');
  await input.fill('@Re');
  const mentions = page.getByTestId('agent-mentions');
  await expect(mentions).toContainText('Revisor');
  // O Publicador não atende pedidos: fica fora da lista.
  await input.fill('@P');
  await expect(mentions).toContainText('Planejador');
  await expect(mentions).not.toContainText('Publicador');
  await page.keyboard.press('Escape');
  await expect(mentions).toHaveCount(0);

  await input.fill('Por favor, @Tes');
  await expect(mentions).toContainText('Testador');
  await page.keyboard.press('Enter');
  await expect(input).toHaveValue('Por favor, @Testador ');
  await expect(page.getByTestId('message-target')).toHaveText('Para: Testador · só ele');
  await input.pressSequentially('rode os testes');
  await page.keyboard.press('Enter');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Testador')).toHaveCount(1);
  await expect(repliesOf(page, 'Desenvolvedor')).toHaveCount(0);
});

test('Um só "Para:" com a execução parada: continuar com um agente dela ou um pedido novo só para uma parte da fila', async ({
  orquestra: { page },
}) => {
  test.setTimeout(180_000);
  await page.getByTestId('queue-default').click();
  await sendMessage(page, 'Crie a função validaCpf');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  const reviews = await repliesOf(page, 'Revisor').count();
  const target = page.getByTestId('message-target');
  await expect(target).toHaveCount(1);
  await expect(target).toHaveText('Para: Fila inteira');

  // Continuar com o Revisor da execução parada; depois, trocar para um pedido novo só do Testador.
  await target.click();
  await page.getByTestId('resume-recipient-reviewer').click();
  await expect(target).toHaveText(/^Para: Revisor · /);
  await page.getByTestId('request-scope-tester').click();
  await page.getByTestId('request-scope-reach-onlyAgent').click();
  await expect(target).toHaveText('Para: Testador · só ele');
  await sendMessage(page, 'Rode os testes de novo');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(repliesOf(page, 'Testador')).toHaveCount(2);
  await expect(repliesOf(page, 'Revisor')).toHaveCount(reviews);
  // A coluna mostra a fila inteira: quem não atua neste pedido (nem na publicação, que ele não tem) fica de fora.
  for (const agentId of ['developer', 'reviewer', 'publisher'])
    await expect(page.getByTestId(`queue-rail-agent-${agentId}`)).toHaveAttribute('data-state', 'outside');
  await expect(page.getByTestId('queue-rail-agent-tester')).toHaveAttribute('data-state', 'succeeded');
});
