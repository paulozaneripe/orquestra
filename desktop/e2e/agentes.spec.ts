import { expect, invokeCore, skipSetup, test, useDemoForAgents } from './app';

test('a aba Agentes junta o LLM global, o do Orquestrador e os agentes numa tabela, com o LLM trocado na linha', async ({
  orquestra: { page },
}) => {
  await useDemoForAgents(page);
  // Um agente com LLM próprio ao lado dos que usam o global.
  await invokeCore(page, 'agents.configureBuiltIn', {
    id: 'tester',
    modelSource: 'specific',
    models: [{ providerId: 'demo', model: 'demo-echo', effort: 'medium' }],
    extraInstructions: '',
  });
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('open-settings').click();
  await expect(page.getByTestId('settings-tab-orchestration')).toHaveCount(0);
  await page.getByTestId('settings-tab-agents').click();

  await expect(page.getByTestId('global-model-field').getByTestId('agent-model-select')).toContainText('Eco');
  await expect(page.getByTestId('orchestration-router-model')).toContainText('· padrão');
  await expect(page.getByTestId('orchestration-router-effort')).toBeVisible();

  const row = (id: string) => page.getByTestId(`agent-row-${id}`);
  const modelOf = (id: string) => row(id).getByTestId('agent-model-select');
  await expect(modelOf('developer')).toHaveText('Global');
  await expect(row('developer').getByTestId('agent-model-effort')).toBeDisabled();
  await expect(modelOf('tester')).toContainText('Eco');

  // A opção "Global" do menu devolve o agente ao LLM global, gravada na hora.
  await modelOf('tester').click();
  await page.getByTestId('model-pinned-option').click();
  await expect(modelOf('tester')).toHaveText('Global');
  const agents = await invokeCore<{ id: string; usesGlobalModel: boolean }[]>(page, 'agents.list');
  expect(agents.find((a) => a.id === 'tester')?.usesGlobalModel).toBe(true);

  // "Ver exemplos" mostra o que o Orquestrador faz, sem sair da aba.
  await page.getByTestId('orchestration-see-examples').click();
  await expect(page.getByTestId('orchestration-examples')).toContainText('Fila inteira');
  // O Esc fecha só o balão; as Configurações continuam abertas.
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('orchestration-examples')).toHaveCount(0);
  await expect(page.getByTestId('settings-tab-agents')).toBeVisible();

  await row('developer')
    .getByRole('button', { name: /^Configurar agente/ })
    .click();
  await expect(page.getByTestId('agent-model-choice')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('agent-model-choice')).toHaveCount(0);

  await page.getByTestId('create-agent').click();
  await expect(page.getByTestId('agent-model-choice')).toBeVisible();
});
