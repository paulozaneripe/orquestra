import { expect, sendMessage, skipSetup, test, useDemoForAgents } from './app';

test('Acompanhar execuções pagina as conversas, com o tamanho da página escolhido e gravado', async ({ orquestra: { page } }) => {
  test.setTimeout(150_000);
  await useDemoForAgents(page);
  for (let index = 1; index <= 6; index++) {
    await page.getByTestId('queue-default').click();
    await sendMessage(page, `Tarefa ${index}: crie uma função que valide CPF`);
    await expect(page.getByTestId('queue-rail')).toHaveAttribute('data-status', 'awaitingPlanApproval');
  }

  await page.getByTestId('open-run-overview').click();
  const rows = page.getByTestId('run-overview-row');
  const pagination = page.getByTestId('run-overview-pagination');
  // Com 10 por página (o padrão), as 6 cabem numa página só.
  await expect(rows).toHaveCount(6);
  await expect(pagination).toContainText('1–6 de 6');

  await page.getByTestId('run-overview-page-size').click();
  await page.getByRole('option', { name: '5 por página' }).click();
  await expect(rows).toHaveCount(5);
  await expect(pagination).toContainText('1–5 de 6');
  // A mais recente vem primeiro; a primeira tarefa fica sozinha na segunda página.
  await expect(rows.first()).toContainText('Tarefa 6');
  await pagination.getByRole('button', { name: '2' }).click();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('Tarefa 1');
  await expect(pagination).toContainText('6–6 de 6');

  // O tamanho da página fica gravado.
  await page.reload();
  await skipSetup(page);
  await page.getByTestId('open-run-overview').click();
  await expect(rows).toHaveCount(5);
  await expect(page.getByTestId('run-overview-page-size')).toHaveValue('5 por página');
});
