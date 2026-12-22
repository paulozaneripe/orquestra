import type { Page } from '@playwright/test';

import { expect, invokeCore, launchOrquestra, sendMessage, skipSetup, test, useDemoForAgents } from './app';

/** Situação da execução na coluna da fila (`RunStatus`). */
const queueRail = (page: Page) => page.getByTestId('queue-rail');

/** Aprovação do resultado de um agente na fila Padrão, pelo editor (aba Paradas). */
async function setResultApproval(page: Page, agentId: string, label: string) {
  await page.getByRole('button', { name: 'Editar fila Padrão' }).click();
  await page.getByTestId('queue-tab-stops').click();
  await page.getByTestId(`queue-result-approval-${agentId}`).getByRole('radio', { name: label }).click();
  await page.getByTestId('queue-editor-submit').click();
  await expect(page.getByTestId('queue-editor')).toHaveCount(0);
}

test.beforeEach(async ({ orquestra: { page } }) => {
  await useDemoForAgents(page);
  // O plano segue sozinho: o teste é sobre a parada depois dos agentes.
  await invokeCore(page, 'queues.setFlow', { id: 'default', planApproval: 'never', publication: 'onClick' });
  await page.reload();
  await skipSetup(page);
});

test('"Sempre solicitar" para no resultado do Desenvolvedor; ajuste refaz só ele, aprovar segue e a espera sobrevive a reabrir', async ({
  orquestra: { app, page },
  dataDir,
}) => {
  test.setTimeout(180_000);
  await setResultApproval(page, 'developer', 'Sempre solicitar');
  await page.getByRole('button', { name: 'Editar fila Padrão' }).click();
  await page.getByTestId('queue-tab-stops').click();
  await expect(page.getByTestId('queue-result-approval-developer')).toHaveAttribute('data-value', 'always');
  // O Planejador e o Publicador têm as paradas deles: sem a aprovação do resultado.
  await expect(page.getByTestId('queue-result-approval-planner')).toHaveCount(0);
  await expect(page.getByTestId('queue-result-approval-publisher')).toHaveCount(0);
  await page.getByTestId('queue-editor-close').click();

  await page.getByTestId('queue-default').click();
  await sendMessage(page, 'Crie uma função que valide CPF, com testes');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingStepApproval', { timeout: 60_000 });
  const decision = page.getByTestId('step-decision');
  await expect(decision).toHaveCount(1);
  await expect(decision).toContainText('o resultado de Desenvolvedor só segue com o seu OK');
  await expect(page.getByTestId('composer-input')).toHaveAttribute('placeholder', 'Escreva um ajuste (ou aprove acima)');

  // Ajuste: só o Desenvolvedor refaz, e a fila espera de novo (o cartão vai para o resultado novo).
  await page.getByTestId('step-adjust').click();
  await expect(page.getByTestId('composer-input')).toBeFocused();
  await sendMessage(page, 'Use o nome validaCpf');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingStepApproval', { timeout: 60_000 });
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Desenvolvedor' })).toHaveCount(2);
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Testador' })).toHaveCount(0);
  await expect(page.getByTestId('step-decision')).toHaveCount(1);

  // A espera fica gravada: fechar e abrir o app mantém o cartão.
  const title = (await page.getByTestId('chat-title').textContent()) ?? '';
  await app.close();
  const reopened = await launchOrquestra(dataDir);
  try {
    const again = reopened.page;
    await skipSetup(again);
    await again.getByTestId('conversation-item').getByRole('button', { name: title }).click();
    await expect(queueRail(again)).toHaveAttribute('data-status', 'awaitingStepApproval');
    await again.getByTestId('step-approve').click();
    await expect(queueRail(again)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
    await expect(again.getByTestId('step-decision')).toHaveCount(0);
  } finally {
    await reopened.app.close();
  }
});

test('"Solicitar se houver dúvidas": pronto segue sozinho; com dúvida espera, a resposta à pergunta refaz e encerrar cancela', async ({
  orquestra: { page },
}) => {
  test.setTimeout(180_000);
  await setResultApproval(page, 'tester', 'Solicitar se houver dúvidas');
  await page.getByTestId('queue-default').click();

  // Sem dúvidas (o Eco escreve a linha "pronto"), a fila segue até o fim.
  await sendMessage(page, 'Crie uma função que valide CPF');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });
  await expect(page.getByTestId('step-decision')).toHaveCount(0);

  // Com a dúvida simulada, o Testador pergunta e a fila espera; responder no cartão de perguntas é o ajuste.
  await sendMessage(page, 'Revise a validação e simule uma dúvida');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingStepApproval', { timeout: 90_000 });
  await expect(page.getByTestId('step-decision')).toContainText('Testador tem uma pergunta');
  await page.getByTestId('question-card').getByText('Manter o nome atual').click();
  await page.getByTestId('question-submit').click();
  // Respondida, o Testador refaz sem dúvida e a fila termina.
  await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 90_000 });

  // De novo com dúvida: encerrar cancela a execução.
  await sendMessage(page, 'Mais uma revisão e simule uma dúvida');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingStepApproval', { timeout: 90_000 });
  await page.getByTestId('step-end').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'cancelled');
  await expect(page.getByTestId('step-decision')).toHaveCount(0);
});

test('em inglês, a parada e o cartão aparecem com os textos do idioma', async ({ dataDir }) => {
  test.setTimeout(150_000);
  const english = await launchOrquestra(`${dataDir}-en`, 'en-US');
  try {
    const { page } = english;
    await skipSetup(page);
    await useDemoForAgents(page);
    await invokeCore(page, 'queues.setFlow', {
      id: 'default',
      planApproval: 'never',
      publication: 'onClick',
      stepPolicies: { reviewer: 'always' },
    });
    await page.reload();
    await skipSetup(page);
    await page.getByRole('button', { name: 'Edit queue Default' }).click();
    await page.getByTestId('queue-tab-stops').click();
    const reviewer = page.getByTestId('queue-result-approval-reviewer');
    await expect(reviewer).toHaveAttribute('data-value', 'always');
    await expect(reviewer).toContainText('Reviewer');
    await expect(reviewer.getByRole('radio', { name: 'Always request' })).toHaveAttribute('aria-checked', 'true');
    await expect(reviewer).toContainText('Waits for your OK before ending the run');
    await page.getByTestId('queue-editor-close').click();

    await page.getByTestId('queue-default').click();
    await sendMessage(page, 'Create a function that validates a tax id');
    await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingStepApproval', { timeout: 90_000 });
    await expect(page.getByTestId('step-decision')).toContainText("Reviewer's result only moves on with your OK");
    await page.getByTestId('step-approve').click();
    await expect(queueRail(page)).toHaveAttribute('data-status', 'approved', { timeout: 60_000 });
  } finally {
    await english.app.close();
  }
});
