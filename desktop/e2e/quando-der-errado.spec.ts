import type { Page } from '@playwright/test';

import { expect, invokeCore, sendMessage, skipSetup, test, useDemoForAgents } from './app';

/** Situação da execução na coluna da fila (`RunStatus`). */
const queueRail = (page: Page) => page.getByTestId('queue-rail');

/** Fila Padrão sem a parada do plano e com o "Quando der errado" pedido (o Eco é o LLM do Orquestrador). */
async function useRecovery(page: Page, recovery: 'orchestrator' | 'askFirst', maxUnattendedReturns = 3) {
  await useDemoForAgents(page);
  await invokeCore(page, 'queues.setFlow', {
    id: 'default',
    planApproval: 'never',
    publication: 'onClick',
    recovery,
    maxUnattendedReturns,
  });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('queue-default').click();
}

test('perguntando antes, a reprovação espera você com a sugestão do Orquestrador; encerrar deixa a execução reprovada', async ({
  orquestra: { page },
}) => {
  test.setTimeout(120_000);
  await useRecovery(page, 'askFirst');
  await sendMessage(page, 'Crie uma função que valide CPF e reprove sempre');

  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 60_000 });
  const card = page.getByTestId('recovery-decision');
  await expect(card).toHaveCount(1);
  await expect(card).toContainText('Testador reprovou.');
  await expect(card).toContainText('O Orquestrador sugere: Desenvolvedor · Eco: o problema é da implementação.');
  await expect(card).toContainText('Ou escreva abaixo para orientar Desenvolvedor.');
  await expect(page.getByTestId('composer-input')).toHaveAttribute('placeholder', 'Oriente quem refaz (ou decida acima)');

  // Uma mensagem orienta quem refaz (o sugerido): o Desenvolvedor refaz e, reprovado de novo, a fila espera outra vez.
  await sendMessage(page, 'Valide também os dígitos repetidos e reprove sempre');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 60_000 });
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Desenvolvedor' })).toHaveCount(2);

  await page.getByTestId('recovery-end').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'rejected');
  await expect(page.getByTestId('recovery-decision')).toHaveCount(0);
});

test('com o Orquestrador decidindo, a reprovação volta a quem ele escolhe e, depois de 3 voltas, a fila espera você', async ({
  orquestra: { page },
}) => {
  test.setTimeout(180_000);
  await useRecovery(page, 'orchestrator');
  // O Eco manda replanejar: cada reprovação volta ao Planejador, sem parar (a fila não pede a aprovação do plano).
  await sendMessage(page, 'Crie uma função que valide CPF, reprove sempre e replaneje');

  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 120_000 });
  await expect(page.getByText('Orquestrador: Testador reprovou → Planejador.', { exact: false })).toHaveCount(3);
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Planejador' })).toHaveCount(4);
  const card = page.getByTestId('recovery-decision');
  await expect(card).toContainText('O Orquestrador sugere: Planejador');
  await expect(page.getByTestId('recovery-reason')).toHaveText('O trabalho já foi refeito 3 vezes seguidas sem você.');

  // Escolher outro agente: o Desenvolvedor refaz e a contagem recomeça (o Orquestrador volta a decidir sozinho).
  await page.getByTestId('recovery-choose-agent').click();
  await expect(page.getByTestId('recovery-send-to-planner')).toHaveCount(0);
  await page.getByTestId('recovery-send-to-developer').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'running');
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 120_000 });
  await expect(page.getByText('Orquestrador: Testador reprovou → Planejador.', { exact: false })).toHaveCount(6);
});

test('sem resposta do Orquestrador, a fila espera você dizendo por quê e você escolhe quem refaz', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await useRecovery(page, 'orchestrator');
  await sendMessage(page, 'Crie uma função que valide CPF, reprove sempre e falhe a recuperação');

  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 60_000 });
  await expect(page.getByTestId('recovery-reason')).toContainText('fora do formato');
  await expect(page.getByTestId('recovery-follow-suggestion')).toHaveCount(0);
  await expect(page.getByTestId('recovery-choose-agent')).toHaveText('Escolher quem refaz');
  await page.getByTestId('recovery-choose-agent').click();
  await page.getByTestId('recovery-send-to-planner').click();
  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 60_000 });
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Planejador' })).toHaveCount(2);
});

test('com o limite da fila em 1, a segunda reprovação seguida já espera você', async ({ orquestra: { page } }) => {
  test.setTimeout(120_000);
  await useRecovery(page, 'orchestrator', 1);
  await sendMessage(page, 'Crie uma função que valide CPF e reprove sempre');

  await expect(queueRail(page)).toHaveAttribute('data-status', 'awaitingRecovery', { timeout: 60_000 });
  await expect(page.getByTestId('recovery-reason')).toHaveText('O trabalho já foi refeito 1 vez sem você.');
  await expect(page.getByTestId('message-agent').filter({ hasText: 'Desenvolvedor' })).toHaveCount(2);
});
