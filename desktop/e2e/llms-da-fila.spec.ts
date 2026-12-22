import { expect, invokeCore, sendMessage, skipSetup, test, useDemoForAgents } from './app';

test('o painel dos LLMs da fila troca o LLM na linha, e o anel do Revisor mostra o contexto de cada juiz', async ({
  orquestra: { page },
}) => {
  await useDemoForAgents(page);
  await page.getByTestId('queue-default').click();
  // O Planejador responde: só ele tem contexto usado.
  await sendMessage(page, 'Crie uma função que valide CPF');
  await expect(page.getByTestId('approve-plan')).toBeVisible();

  // Um segundo juiz além do LLM global, só depois da resposta: a conta dele não está conectada e travaria o envio.
  const providers = await invokeCore<{ id: string; models: { id: string; name: string }[] }[]>(page, 'providers.list');
  const other = providers.find((p) => p.id !== 'demo' && p.models.length > 0)!;
  const judge = other.models[0];
  await invokeCore(page, 'agents.configureBuiltIn', {
    id: 'reviewer',
    modelSource: 'global',
    models: [{ providerId: other.id, model: judge.id, effort: 'low' }],
    extraInstructions: '',
  });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('conversation-item').getByRole('button').first().click();
  await page.getByTestId('queue-models-summary').click();
  const panel = page.getByTestId('queue-models-list');
  await expect(panel.getByTestId('global-model-field').getByTestId('agent-model-select')).toContainText('Eco');
  // O Orquestrador logo abaixo do LLM global, sem os exemplos (ficam nas Configurações); a troca não fecha o painel.
  await expect(panel.getByTestId('orchestration-router-model')).toContainText('· padrão');
  await expect(panel.getByTestId('orchestration-see-examples')).toHaveCount(0);
  await panel.getByTestId('orchestration-router-effort').click();
  await page.getByRole('option', { name: 'Médio' }).click();
  await expect(panel.getByTestId('orchestration-router-effort')).toHaveValue('Médio');
  const row = (id: string) => panel.getByTestId(`agent-row-${id}`);
  await expect(row('planner').getByTestId('context-ring')).not.toHaveAttribute('aria-label', /vazio/);

  // Um anel só no Revisor, com os dois juízes no tooltip.
  await expect(row('reviewer').getByTestId('context-ring')).toHaveCount(1);
  await row('reviewer').getByTestId('context-ring').hover();
  await expect(page.getByTestId('judges-context')).toContainText('Eco (local): vazio');
  await expect(page.getByTestId('judges-context')).toContainText(`${judge.name}: vazio`);

  // A troca na linha é gravada na hora, com o painel aberto; remover o juiz deixa só o global.
  await row('reviewer').getByTestId('remove-judge').click();
  await expect(row('reviewer').getByTestId('agent-model-select')).toHaveCount(1);
  await row('tester').getByTestId('agent-model-select').click();
  await expect(row('tester').getByTestId('model-pinned-option')).toBeVisible();
  await row('tester').getByTestId('model-pinned-option').click();
  await expect(panel).toBeVisible();
  const agents = await invokeCore<{ id: string; ownModels?: unknown[] }[]>(page, 'agents.list');
  expect(agents.find((a) => a.id === 'reviewer')?.ownModels ?? []).toEqual([]);
});
