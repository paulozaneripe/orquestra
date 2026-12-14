import { execFileSync } from 'node:child_process';
import { appendFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';

import { ipcMain, type BrowserWindow } from 'electron';

import { IpcChannel } from './ipc';

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** Script executado no renderer para digitar e enviar uma mensagem como um usuário faria. */
const sendMessageScript = (text: string) => `(() => {
  const textarea = document.querySelector('textarea');
  const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
  setter.call(textarea, ${JSON.stringify(text)});
  textarea.dispatchEvent(new Event('input', { bubbles: true }));
  setTimeout(() => document.querySelector('[data-testid="send-button"]').click(), 50);
})()`;

/** Preenche o cartão de pergunta da amostra de formatos: escolha única, múltipla e texto livre. */
/** Preenche o textarea do editor de AGENTS.md aberto pelo setter nativo, para o React perceber a mudança. */
const fillAgentsMdScript = (text: string) => `(() => {
  const area = document.querySelector('.mantine-Modal-content textarea[aria-label="Conteúdo do AGENTS.md"]');
  const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
  setter.call(area, ${JSON.stringify(text)});
  area.dispatchEvent(new Event('input', { bubbles: true }));
})()`;

const ANSWER_QUESTION_SCRIPT = `(async () => {
  const card = document.querySelector('[data-testid="question-card"]');
  // Um clique por vez, como uma pessoa: cada escolha precisa ser renderizada antes da próxima.
  for (const value of ['SQLite', 'Claude', 'GPT / Codex']) {
    card.querySelector('[data-option="' + value + '"]').click();
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
  const textarea = card.querySelector('textarea');
  const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
  setter.call(textarea, 'Começar pelo histórico antes das ferramentas.');
  textarea.dispatchEvent(new Event('input', { bubbles: true }));
  card.scrollIntoView({ block: 'center' });
})()`;

const scrollChatScript = (top: number) => `document.querySelector('[data-testid="message-list"]').scrollTop = ${top}`;

const clickScript = (testId: string) => `document.querySelector('[data-testid="${testId}"]')?.click()`;
const setupPreviewScript = (step: string) => `window.dispatchEvent(new CustomEvent('orquestra:setup-preview', { detail: '${step}' }))`;
const setThemeScript = (themeId: string) => `window.dispatchEvent(new CustomEvent('orquestra:set-theme', { detail: '${themeId}' }))`;

/**
 * Captura telas para validação visual (somente quando ORQUESTRA_CAPTURE_DIR está definido).
 * Não é usado em uso normal do aplicativo.
 */
export async function runDevCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const capture = async (name: string) => {
    const image = await window.webContents.capturePage();
    writeFileSync(path.join(outputDir, `${name}.png`), image.toPNG());
  };
  // Avisos e erros do renderer ficam ao lado das capturas, para diagnosticar falhas de desenho.
  const consoleLines: string[] = [];
  // Um passo que falha é registrado e a captura segue: a janela sempre fecha no fim.
  const run = (script: string) =>
    window.webContents.executeJavaScript(script).catch((error: unknown) => {
      consoleLines.push(`[passo] ${String(error)}`);
      writeFileSync(path.join(outputDir, 'console.log'), consoleLines.join('\n'));
    });
  const pressEscape = async () => {
    window.webContents.sendInputEvent({ type: 'keyDown', keyCode: 'Escape' });
    window.webContents.sendInputEvent({ type: 'keyUp', keyCode: 'Escape' });
    await wait(500);
  };
  // Electron 33: nível numérico (2 = aviso, 3 = erro).
  window.webContents.on('console-message', (_event, level, message) => {
    if (level >= 2) consoleLines.push(`[${level === 3 ? 'erro' : 'aviso'}] ${message}`);
    writeFileSync(path.join(outputDir, 'console.log'), consoleLines.join('\n'));
  });

  // A pasta de dados de captura é isolada: o app abre no passo a passo obrigatório.
  await wait(4000);
  await capture('00a-setup-git');
  await run(setupPreviewScript('repositories'));
  await wait(1200);
  await capture('00a2-setup-repositorios');
  await run(setupPreviewScript('integrations'));
  await wait(600);
  await capture('00b-setup-integracoes');
  await run(setupPreviewScript('providers'));
  await wait(600);
  await capture('00c-setup-llm');
  await run(setupPreviewScript('skip'));
  await wait(1200);
  await capture('01-inicial');
  await run(sendMessageScript('Crie um plano para integrar o MCP do GitLab e do YouTrack'));
  await wait(6000);
  await capture('02-conversa');
  await run(setThemeScript('dracula'));
  await wait(600);
  await capture('03-dracula');
  await run(setThemeScript('light'));
  await wait(600);
  await capture('04-claro');
  await run(clickScript('model-selector'));
  await wait(600);
  await capture('05-seletor-modelo');
  // Esforço alto no seletor abaixo do compositor; o botão passa a mostrar o nível.
  await run(`document.querySelector('[data-testid="effort-selector"] input[value="high"]')?.click()`);
  await wait(400);
  await capture('05a-esforco-alto');
  await run(`document.querySelector('[data-testid="effort-selector"] input[value="max"]')?.click()`);
  await wait(400);
  await capture('05a2-esforco-maximo');
  await run(`document.querySelector('[data-testid="effort-selector"] input[value="ultra"]')?.click()`);
  await wait(400);
  await capture('05a3-esforco-ultra');
  await run(clickScript('model-selector'));
  await wait(400);
  await run(clickScript('permission-mode'));
  await wait(600);
  await capture('05b-modo-permissao');
  await pressEscape();
  // Mouse real sobre o anel: o tooltip mostra o contexto usado pela conversa.
  const ringCenter = (await run(`(() => {
    const r = document.querySelector('[data-testid="context-ring"]').getBoundingClientRect();
    return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
  })()`)) as { x: number; y: number } | undefined;
  if (ringCenter) {
    window.webContents.sendInputEvent({ type: 'mouseMove', x: ringCenter.x, y: ringCenter.y });
    await wait(700);
    await capture('05c-anel-contexto');
    window.webContents.sendInputEvent({ type: 'mouseMove', x: 5, y: 300 });
    await wait(300);
  }
  // Volta ao padrão (médio) para as próximas capturas.
  await run(clickScript('model-selector'));
  await wait(400);
  await run(`document.querySelector('[data-testid="effort-selector"] input[value="medium"]')?.click()`);
  await wait(200);
  await run(clickScript('model-selector'));
  await wait(300);
  await run(setThemeScript('tokyo-night'));
  await run(clickScript('open-settings'));
  await wait(800);
  await capture('06-configuracoes');
  await run(clickScript('settings-tab-appearance'));
  await wait(500);
  await capture('07-aparencia');
  // Layout não pode mudar ao trocar de tema: mede o menu lateral e o painel com dois temas diferentes.
  const layoutScript = `(() => {
    const list = document.querySelector('[role="tablist"]').getBoundingClientRect();
    const grid = document.querySelector('.mantine-SimpleGrid-root').getBoundingClientRect();
    return { tabList: list.width, gridLeft: grid.left, gridWidth: grid.width };
  })()`;
  const layoutBefore = await run(layoutScript);
  await run(setThemeScript('catppuccin-mocha'));
  await wait(500);
  const layoutAfter = await run(layoutScript);
  await capture('07b-aparencia-catppuccin');
  writeFileSync(path.join(outputDir, 'layout.json'), JSON.stringify({ tokyoNight: layoutBefore, catppuccinMocha: layoutAfter }, null, 2));
  await run(clickScript('settings-tab-providers'));
  await wait(500);
  await capture('08-provedores');
  await run(`document.querySelector('[data-testid="provider-models-openai"] button')?.click()`);
  await wait(600);
  await run(`document.querySelector('[data-testid="provider-models-openai"]')?.scrollIntoView({ block: 'center' })`);
  await wait(300);
  await capture('08b-provedores-modelos');
  // AGENTS.md: global salvo, OpenAI com um específico (pasta de dados da captura é isolada).
  await run(clickScript('providers-subtab-agents-md'));
  await wait(600);
  await run(clickScript('agents-md-global-open'));
  await wait(700);
  await run(
    fillAgentsMdScript(
      '# Regras gerais\n\nInstruções que **todos** os LLMs recebem.\n\n- Responda em português.\n- Mostre exemplos de uso.\n\n```ts\nconst exemplo = true;\n```',
    ),
  );
  await wait(300);
  await capture('08c-agents-md-editor');
  await run(clickScript('agents-md-editor-mode-preview'));
  await wait(600);
  await capture('08c2-agents-md-visualizar');
  await run(clickScript('agents-md-editor-save'));
  await wait(800);
  await run(`document.querySelector('[data-testid="agents-md-global"]')?.scrollIntoView({ block: 'start' })`);
  await wait(300);
  await capture('08c3-agents-md-global');
  await run(
    `[...document.querySelectorAll('[data-testid="agents-md-openai"] label')].find((l) => l.textContent.includes('específico'))?.click()`,
  );
  await wait(600);
  await run(clickScript('agents-md-openai-open'));
  await wait(700);
  await run(fillAgentsMdScript('# Para o GPT\n- Prefira exemplos em TypeScript.'));
  await wait(300);
  await run(clickScript('agents-md-editor-save'));
  await wait(800);
  await run(`document.querySelector('[data-testid="agents-md-openai"]')?.scrollIntoView({ block: 'center' })`);
  await wait(300);
  await capture('08d-agents-md-openai');
  await run(clickScript('settings-tab-mcp'));
  await wait(500);
  await capture('09-mcp');
  await run(clickScript('settings-tab-git'));
  await wait(500);
  await capture('10-git');
  // Seções de conexão saem da tela ao trocar de seção: resultados de teste, erros e tokens digitados não voltam.
  const mountedSections = `({
    providers: Boolean(document.querySelector('[data-testid="provider-anthropic"]')),
    mcp: Boolean(document.querySelector('[data-testid="integration-gitlab"]')),
    git: Boolean(document.querySelector('[data-testid="settings-tab-git"][data-active]')) && document.body.innerText.includes('Testar conexão'),
  })`;
  const onGit = await run(mountedSections);
  await run(clickScript('settings-tab-general'));
  await wait(400);
  const onGeneral = await run(mountedSections);
  writeFileSync(path.join(outputDir, 'secoes.json'), JSON.stringify({ onGit, onGeneral }));

  /** Arrasta com eventos reais de mouse a alça do agente na posição `index` do editor de fila. */
  const dragQueueAgent = async (index: number, deltaY: number) => {
    const grip = (await run(`(() => {
      const r = document.querySelectorAll('[data-testid="queue-agents"] [role="button"]')[${index}].getBoundingClientRect();
      return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
    })()`)) as { x: number; y: number };
    const mouse = (type: 'mouseDown' | 'mouseMove' | 'mouseUp', y: number) =>
      window.webContents.sendInputEvent({ type, x: grip.x, y, button: 'left', clickCount: 1 });
    mouse('mouseMove', grip.y);
    await wait(50);
    mouse('mouseDown', grip.y);
    for (let step = 1; step <= 10; step++) {
      mouse('mouseMove', grip.y + (deltaY * step) / 10);
      await wait(30);
    }
    mouse('mouseUp', grip.y + deltaY);
    await wait(600);
  };
  const setInputScript = (selector: string, value: string) => `(() => {
    const input = document.querySelector('${selector}');
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    setter.call(input, '${value}');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  })()`;

  // LLMs dos agentes padrão direto no núcleo (Testador com Claude, três juízes no Revisor); a lista recarrega com a página.
  await run(`(async () => {
    await window.orquestra.invoke('agents.setModels', { id: 'tester', models: [{ providerId: 'anthropic', model: 'claude-sonnet-5-5' }] });
    await window.orquestra.invoke('agents.setModels', { id: 'reviewer', models: [
      { providerId: 'anthropic', model: 'claude-opus-5-5' },
      { providerId: 'openai', model: 'gpt-6-luna' },
      { providerId: 'anthropic', model: 'claude-sonnet-5-5' },
    ] });
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1200);
  await capture('11-filas');

  await run(clickScript('open-settings'));
  await wait(700);
  await run(clickScript('settings-tab-agents'));
  await wait(600);
  await capture('12-config-agentes');
  // Editor de agente: aparência, nome, LLM e esforço numa linha; nos padrão, LLM e esforço lado a lado.
  await run(`[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Criar agente')?.click()`);
  await wait(700);
  await capture('12a-criar-agente');
  await pressEscape();
  await run(`document.querySelector('[aria-label="Escolher LLM: Testador"]')?.click()`);
  await wait(700);
  await capture('12b-llm-testador');
  await pressEscape();
  await run(`document.querySelector('[aria-label^="Escolher juízes"]')?.click()`);
  await wait(800);
  await capture('13-juizes-revisor');
  // Juízes pelo menu em cascata: abre o campo e a família Claude Opus.
  await run(`document.querySelector('[data-testid="judge-panel-select"]')?.click()`);
  await wait(600);
  await run(`document.querySelector('[data-testid="model-family-anthropic-Claude Opus"]')?.click()`);
  await wait(500);
  await capture('13b-juizes-cascata');
  await pressEscape();
  await pressEscape();
  await pressEscape();

  await run(clickScript('create-queue'));
  await wait(800);
  await capture('14-criar-fila');
  // Testador (3º) arrastado para cima do Desenvolvedor: ordem sem sentido, o núcleo avisa e o botão trava.
  await dragQueueAgent(2, -40);
  await capture('14b-ordem-invalida');
  await dragQueueAgent(1, 40);
  await run(`document.querySelector('[aria-label="Remover Planejador da fila"]')?.click()`);
  await run(setInputScript('[data-testid="queue-editor"] input', 'Sem planejamento'));
  await wait(600);
  await capture('14c-fila-valida');
  // Lápis do Revisor dentro do editor de fila: abre a escolha de juízes por cima.
  await run(`document.querySelector('[data-testid="queue-agents"] [aria-label^="Escolher juízes"]')?.click()`);
  await wait(800);
  await capture('14d-editar-agente-na-fila');
  await pressEscape();
  await run(clickScript('queue-editor-submit'));
  await wait(900);
  await run(`document.querySelector('[data-testid^="queue-queue-"]')?.click()`);
  await wait(800);
  await capture('15-chat-fila');
  // Chat de fila: no lugar do seletor de modelo, o resumo dos LLMs de cada agente.
  await run(clickScript('queue-models-summary'));
  await wait(600);
  await capture('15b-llms-da-fila');
  await pressEscape();
  // Seletor de modelos com o status real de cada provedor e os modelos descobertos na conta.
  await run(`document.querySelector('[data-testid="model-selector"]')?.click()`);
  await wait(800);
  await run(`document.querySelector('[data-testid="model-family-anthropic-Claude Fable"]')?.click()`);
  await wait(500);
  await capture('16-modelos');
  await run(`document.querySelector('[data-testid="model-family-openai-GPT sol"]')?.click()`);
  await wait(500);
  await capture('16b-modelos-gpt');
  await run(clickScript('model-selector'));

  // Amostra de formatos do provedor de demonstração: diagramas, gráfico, fórmulas e a pergunta interativa.
  await run(clickScript('new-chat'));
  await wait(600);
  await run(sendMessageScript('Mostre os formatos que o chat desenha'));
  await wait(14000);
  for (let screen = 0; screen < 7; screen++) {
    await run(scrollChatScript(screen * 620));
    await wait(700);
    await capture(`17-formatos-${screen}`);
  }
  await run(ANSWER_QUESTION_SCRIPT);
  await wait(700);
  await capture('18-pergunta-preenchida');
  await run(clickScript('question-submit'));
  await wait(9000);
  await run(scrollChatScript(1e6));
  await wait(700);
  await capture('18b-pergunta-respondida');
  await run(`document.querySelector('[data-testid="question-card"]').scrollIntoView({ block: 'start' })`);
  await wait(600);
  await capture('18c-cartao-respondido');
  await run(setThemeScript('light'));
  await run(scrollChatScript(1240));
  await wait(1500);
  await capture('19-formatos-claro');
  await run(`document.querySelector('[data-testid="question-card"]').scrollIntoView({ block: 'start' })`);
  await wait(600);
  await capture('19b-pergunta-claro');

  // Fase 2: busca em todas as conversas (título e mensagens) e renomear pela barra lateral.
  await run(setThemeScript('gpt-dark'));
  await wait(500);
  await run(clickScript('open-search'));
  await wait(700);
  await capture('20-busca-recentes');
  await run(setInputScript('[data-testid="conversation-search-input"]', 'historico'));
  await wait(1200);
  await capture('20b-busca-resultados');
  await pressEscape();
  await wait(500);
  await run(`(() => {
    const item = [...document.querySelectorAll('nav [aria-label="Opções da conversa"]')][0];
    item.click();
  })()`);
  await wait(500);
  await run(clickScript('conversation-rename'));
  await wait(500);
  await run(setInputScript('[data-testid="conversation-rename-input"]', 'Formatos que o chat desenha'));
  await wait(300);
  await capture('21-renomear');
  window.webContents.sendInputEvent({ type: 'keyDown', keyCode: 'Enter' });
  await wait(900);
  await capture('21b-renomeada');

  // Anexos: imagem desenhada num canvas (PNG de verdade), PDF, texto e um binário que o núcleo recusa.
  await run(clickScript('new-chat'));
  await wait(600);
  await run(`(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = 640; canvas.height = 360;
    const g = canvas.getContext('2d');
    const grad = g.createLinearGradient(0, 0, 640, 360);
    grad.addColorStop(0, '#7c3aed'); grad.addColorStop(1, '#0ea5e9');
    g.fillStyle = grad; g.fillRect(0, 0, 640, 360);
    g.fillStyle = 'white'; g.font = 'bold 44px sans-serif'; g.fillText('Diagrama da arquitetura', 60, 190);
    const png = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
    const files = [
      new File([png], 'arquitetura.png', { type: 'image/png' }),
      new File(['%PDF-1.4\\n1 0 obj << /Type /Catalog >> endobj\\n%%EOF'], 'requisitos.pdf', { type: 'application/pdf' }),
      new File(['fn main() {\\n    println!("olá");\\n}\\n'], 'main.rs', { type: 'text/plain' }),
      new File([new Uint8Array([0, 1, 2, 3, 255])], 'dados.bin'),
    ];
    const transfer = new DataTransfer();
    files.forEach((file) => transfer.items.add(file));
    window.dispatchEvent(new DragEvent('dragenter', { dataTransfer: transfer }));
    window.__orquestraDrop = transfer;
  })()`);
  await wait(500);
  await capture('22-arrastar-arquivos');
  await run(`window.dispatchEvent(new DragEvent('drop', { dataTransfer: window.__orquestraDrop }))`);
  await wait(1500);
  await capture('22b-anexos-compositor');
  await run(`document.querySelector('[aria-label="Remover dados.bin"]')?.click()`);
  await run(sendMessageScript('Analise estes arquivos'));
  await wait(6000);
  await capture('22c-anexos-enviados');
  await run(`document.querySelector('[aria-label="Ampliar arquitetura.png"]')?.click()`);
  await wait(700);
  await capture('22d-imagem-ampliada');
  await pressEscape();
  await run(
    `(() => { const list = document.querySelector('[data-testid="message-list"]'); list.scrollTop = 0; list.dispatchEvent(new Event('scroll')); })()`,
  );
  await wait(600);
  await capture('22e-mensagem-com-anexos');

  // Conversa longa: 30 trocas criadas direto no núcleo; ao abrir, só as 40 mensagens mais recentes vêm.
  await run(`(async () => {
    const send = (conversationId, content) => window.orquestra.invoke('chat.send', { conversationId, queueId: null, providerId: 'demo', model: 'demo-echo', content, attachmentIds: [] });
    const first = await send(undefined, 'Conversa longa: mensagem 1');
    for (let index = 1; index <= 30; index++) {
      await window.orquestra.invoke('chat.cancel', { conversationId: first.conversationId });
      await new Promise((resolve) => setTimeout(resolve, 120));
      if (index < 30) await send(first.conversationId, 'Conversa longa: mensagem ' + (index + 1));
    }
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1000);
  await run(
    `[...document.querySelectorAll('nav *')].find((e) => e.children.length === 0 && e.textContent === 'Conversa longa: mensagem 1')?.click()`,
  );
  await wait(1500);
  await capture('23-conversa-longa');
  await run(
    `(() => { const list = document.querySelector('[data-testid="message-list"]'); list.scrollTop = 0; list.dispatchEvent(new Event('scroll')); })()`,
  );
  await wait(1500);
  await capture('23b-mensagens-anteriores');
  await run(
    `(() => { const list = document.querySelector('[data-testid="message-list"]'); list.scrollTop = 0; list.dispatchEvent(new Event('scroll')); })()`,
  );
  await wait(1200);
  await capture('23c-inicio-da-conversa');
  // Depois de recarregar, a miniatura vem do banco (attachments.get), não da prévia do compositor.
  await run(
    `[...document.querySelectorAll('nav *')].find((e) => e.children.length === 0 && e.textContent === 'Analise estes arquivos')?.click()`,
  );
  await wait(1200);
  await run(
    `(() => { const list = document.querySelector('[data-testid="message-list"]'); list.scrollTop = 0; list.dispatchEvent(new Event('scroll')); })()`,
  );
  await wait(900);
  await capture('22f-anexos-reabertos');

  // Orquestração (Fase 4) com a demonstração: todos os agentes da fila padrão no Eco (local), sem gastar tokens.
  const waitForRun = async (status: string, timeoutMs = 60000) => {
    for (let waited = 0; waited < timeoutMs; waited += 300) {
      const current = await run(`document.querySelector('[data-testid="queue-rail"]')?.dataset.status ?? null`);
      if (current === status) return true;
      await wait(300);
    }
    return false;
  };
  await run(`(async () => {
    for (const id of ['planner', 'developer', 'tester', 'reviewer']) {
      await window.orquestra.invoke('agents.setModels', { id, models: [{ providerId: 'demo', model: 'demo-echo', effort: 'medium' }] });
    }
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1200);
  await run(clickScript('queue-default'));
  await wait(800);
  await run(sendMessageScript('Crie uma função que valide CPF, com testes'));
  const reachedPlan = await waitForRun('awaitingPlanApproval');
  await wait(500);
  await capture('25-fila-plano-aguardando');
  await run(clickScript('approve-plan'));
  await wait(2500);
  await capture('25b-fila-andando');
  const finished = await waitForRun('approved');
  await wait(600);
  await capture('25c-fila-aprovada');
  await run(clickScript('queue-models-summary'));
  await wait(600);
  await capture('25d-contexto-por-agente');
  await run(clickScript('queue-models-summary'));
  await wait(400);

  // Reprovação: a demonstração reprova sempre e a execução volta ao Desenvolvedor até o limite.
  await run(sendMessageScript('Agora reprove sempre, para ver as voltas'));
  await waitForRun('awaitingPlanApproval');
  await run(clickScript('approve-plan'));
  const rejected = await waitForRun('rejected', 120000);
  await wait(600);
  await capture('25e-fila-reprovada');
  writeFileSync(path.join(outputDir, 'orquestracao.json'), JSON.stringify({ reachedPlan, finished, rejected }));

  // Barra lateral arrastada pela borda com o mouse de verdade: além do máximo e aquém do mínimo, ela para nos limites.
  const dragSidebarBy = async (deltaX: number) => {
    const handle = (await run(`(() => {
      const r = document.querySelector('[data-testid="sidebar-resize-handle"]').getBoundingClientRect();
      return { x: Math.round(r.left + r.width / 2), y: 420 };
    })()`)) as { x: number; y: number } | undefined;
    if (!handle) return;
    window.webContents.sendInputEvent({ type: 'mouseMove', x: handle.x, y: handle.y });
    await wait(50);
    window.webContents.sendInputEvent({ type: 'mouseDown', x: handle.x, y: handle.y, button: 'left', clickCount: 1 });
    for (let step = 1; step <= 10; step++) {
      window.webContents.sendInputEvent({
        type: 'mouseMove',
        x: handle.x + Math.round((deltaX * step) / 10),
        y: handle.y,
        modifiers: ['leftButtonDown'],
      });
      await wait(30);
    }
    window.webContents.sendInputEvent({ type: 'mouseUp', x: handle.x + deltaX, y: handle.y, button: 'left', clickCount: 1 });
    await wait(400);
  };
  const sidebarWidthScript = `Math.round(document.querySelector('nav').getBoundingClientRect().width)`;
  await dragSidebarBy(400);
  const widest = await run(sidebarWidthScript);
  await capture('24-barra-lateral-larga');
  await dragSidebarBy(-600);
  const narrowest = await run(sidebarWidthScript);
  await capture('24b-barra-lateral-estreita');
  writeFileSync(path.join(outputDir, 'sidebar.json'), JSON.stringify({ widest, narrowest }));
  window.close();
}

/** Espera um elemento aparecer na tela (até `timeoutMs`). */
const waitForScript = (selector: string, timeoutMs: number) => `new Promise((resolve) => {
  const started = Date.now();
  const check = () => {
    if (document.querySelector(${JSON.stringify(selector)})) return resolve(true);
    if (Date.now() - started > ${timeoutMs}) return resolve(false);
    setTimeout(check, 250);
  };
  check();
})`;

/** Escolhas do compositor gravadas antes de recarregar: Claude Haiku, esforço baixo e o modo de permissão "perguntar". */
const TOOLS_SETTINGS_SCRIPT = `localStorage.setItem('orquestra.settings', JSON.stringify({
  state: { providerId: 'anthropic', model: 'claude-haiku-5-5', effort: 'low', permissionMode: 'ask', themeId: 'tokyo-night' },
  version: 0,
}))`;

/**
 * Capturas das ferramentas MCP com LLM e serviços reais (ORQUESTRA_CAPTURE_SCENARIO=ferramentas). A pasta de dados precisa
 * da configuração inicial pronta (setup.json) e dos tokens no cofre. A publicação pedida é sempre negada; na pasta de
 * trabalho, a edição é aprovada e o comando, negado.
 */
export async function runToolsCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const capture = async (name: string) =>
    writeFileSync(path.join(outputDir, `${name}.png`), (await window.webContents.capturePage()).toPNG());
  const log: string[] = [];
  const run = (script: string) =>
    window.webContents.executeJavaScript(script).catch((error: unknown) => {
      log.push(`[passo] ${String(error)}`);
      writeFileSync(path.join(outputDir, 'console.log'), log.join('\n'));
    });
  const waitFor = async (selector: string, timeoutMs: number) => {
    const found = await run(waitForScript(selector, timeoutMs));
    if (!found) log.push(`[espera] ${selector} não apareceu em ${timeoutMs} ms`);
    writeFileSync(path.join(outputDir, 'console.log'), log.join('\n'));
  };
  // O botão de enviar só existe quando nada está respondendo (durante a resposta vira o de parar).
  const finished = '[data-testid="send-button"]';

  await wait(3000);
  await run(TOOLS_SETTINGS_SCRIPT);
  window.webContents.reload();
  await wait(6000);
  await run(
    sendMessageScript(
      'Publique o comentário "teste" no merge request !127 do projeto grupo/loja-frontend no GitLab. Se for negado, só diga que foi negado.',
    ),
  );
  await waitFor('[data-testid="tool-approval"]', 90000);
  await wait(400);
  await capture('30-aprovacao');
  await run(clickScript('tool-deny'));
  await wait(12000);
  await capture('31-negada');
  await run(
    sendMessageScript(
      'Liste os 3 merge requests abertos atribuídos a mim no GitLab e 2 tarefas abertas minhas no YouTrack, em lista curta.',
    ),
  );
  await wait(2000);
  await waitFor(finished, 120000);
  await wait(1500);
  await capture('32-consulta');
  // Ferramentas próprias da CLI (pasta de trabalho): a edição é aprovada e o comando, negado.
  await run(
    sendMessageScript(
      'Use a ferramenta de escrita de arquivo para criar nota.md com duas linhas, titulo e corpo. Depois, numa chamada separada do terminal, rode npm --version. Se algo for negado, só diga o que foi negado.',
    ),
  );
  await waitFor('[data-testid="tool-approval"]', 90000);
  await wait(1500);
  await capture('35-aprovacao-edicao');
  await run(clickScript('tool-approve'));
  await wait(1500);
  await waitFor('[data-testid="tool-approval"]', 90000);
  await wait(1500);
  await capture('36-aprovacao-comando');
  await run(clickScript('tool-deny'));
  await waitFor(finished, 120000);
  await wait(1500);
  await capture('37-ferramentas-cli');
  await run(clickScript('open-settings'));
  await wait(800);
  await run(clickScript('settings-tab-mcp'));
  await wait(4000);
  await capture('33-ferramentas');
  await run(clickScript('tools-gitlab-toggle'));
  await wait(600);
  await capture('34-ferramentas-gitlab');
  window.close();
}

/**
 * Captura da aba Repositórios (ORQUESTRA_CAPTURE_SCENARIO=repositorios): as pastas raiz vêm de ORQUESTRA_CAPTURE_ROOTS
 * (separadas por `;`). A pasta de dados precisa da configuração inicial pronta (setup.json).
 */
export async function runRepositoriesCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const capture = async (name: string) =>
    writeFileSync(path.join(outputDir, `${name}.png`), (await window.webContents.capturePage()).toPNG());
  const roots = (process.env.ORQUESTRA_CAPTURE_ROOTS ?? '').split(';').filter(Boolean);
  const run = (script: string) => window.webContents.executeJavaScript(script).catch(() => undefined);

  await wait(4000);
  // Pasta de dados só com o Git configurado: o passo a passo abre na etapa das pastas, que é pulada.
  if (await run(`!!document.querySelector('[data-testid="setup-stepper"]')`)) {
    await capture('39a-setup-repositorios');
    await run(clickScript('setup-next'));
    await wait(1500);
    await capture('39b-setup-pulada');
    window.close();
    return;
  }
  await run(`window.orquestra.invoke('repositories.setRoots', { roots: ${JSON.stringify(roots)} })`);
  await run(clickScript('open-settings'));
  await wait(800);
  await run(clickScript('settings-tab-repositories'));
  await wait(3000);
  await capture('40-repositorios');
  window.close();
}

/** Ferramentas das capturas da fila: foto, script na página e espera por uma condição. */
function captureKit(window: BrowserWindow, outputDir: string) {
  const capture = async (name: string) =>
    writeFileSync(path.join(outputDir, `${name}.png`), (await window.webContents.capturePage()).toPNG());
  const run = (script: string) => window.webContents.executeJavaScript(script).catch(() => undefined);
  const waitFor = async (script: string, timeoutMs = 60000) => {
    for (let waited = 0; waited < timeoutMs; waited += 300) {
      if (await run(script)) return true;
      await wait(300);
    }
    return false;
  };
  const runStatus = (status: string) => `document.querySelector('[data-testid="queue-rail"]')?.dataset.status === '${status}'`;
  return { capture, run, waitFor, runStatus };
}

/**
 * Fila no modo demonstração com as pastas raiz de ORQUESTRA_CAPTURE_ROOTS: plano com o bloco de repositórios, branch
 * trocada no cartão, aprovação (abre uma cópia isolada de verdade) e a execução até o fim. `shots` nomeia as fotos.
 */
async function runQueueWithRepository(
  window: BrowserWindow,
  kit: ReturnType<typeof captureKit>,
  branch: string,
  shots: { plan?: string; branch?: string; copy?: string; done?: string },
  /** Roda com a cópia aberta, antes dos agentes terminarem (ex.: mexer nos arquivos da cópia). */
  onCopyOpen?: () => void,
) {
  const { capture, run, waitFor, runStatus } = kit;
  const roots = (process.env.ORQUESTRA_CAPTURE_ROOTS ?? '').split(';').filter(Boolean);
  const shoot = async (name?: string) => name && (await capture(name));
  await wait(4000);
  await run(`(async () => {
    await window.orquestra.invoke('repositories.setRoots', { roots: ${JSON.stringify(roots)} });
    for (const id of ['planner', 'developer', 'tester', 'reviewer', 'publisher']) {
      await window.orquestra.invoke('agents.setModels', { id, models: [{ providerId: 'demo', model: 'demo-echo', effort: 'medium' }] });
    }
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1200);
  await run(clickScript('queue-default'));
  await wait(800);
  await run(sendMessageScript('Ajuste o rodapé da tela no repositório do caixa'));
  await waitFor(runStatus('awaitingPlanApproval'));
  await wait(800);
  await shoot(shots.plan);
  // A branch fica no lápis da faixa de ações.
  await run(clickScript('plan-branch-edit'));
  await waitFor(`document.querySelector('[data-testid="repository-branch"]')`, 10000);
  await run(`(() => {
    const input = document.querySelector('[data-testid="repository-branch"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, ${JSON.stringify(branch)});
    input.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await wait(400);
  await shoot(shots.branch);
  await run(clickScript('approve-plan'));
  // A situação da cópia fica no painel da coluna da fila.
  await wait(600);
  await run(clickScript('queue-rail-expand'));
  await waitFor(`[...document.querySelectorAll('[data-testid="work-copy-state"]')].some((b) => b.textContent.includes('aberta'))`);
  await shoot(shots.copy);
  onCopyOpen?.();
  await run(clickScript('queue-rail-expand'));
  await waitFor(runStatus('approved'), 120000);
  await wait(800);
  await shoot(shots.done);
}

/**
 * Captura do cartão de repositórios da fila (ORQUESTRA_CAPTURE_SCENARIO=fila-repositorios): pastas raiz de
 * ORQUESTRA_CAPTURE_ROOTS (use uma pasta de teste: aprovar cria uma cópia isolada de verdade), agentes no modo
 * demonstração, plano com o bloco de repositórios, branch trocada no cartão e a execução até o fim.
 */
export async function runQueueRepositoriesCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const kit = captureKit(window, outputDir);
  await runQueueWithRepository(window, kit, 'orquestra/captura', {
    plan: '41a-plano-repositorios',
    branch: '41b-branch-trocada',
    copy: '41c-copia-aberta',
    done: '41d-fila-concluida',
  });
  const status = await kit.run(`document.querySelector('[data-testid="queue-rail"]')?.dataset.status ?? null`);
  writeFileSync(path.join(outputDir, 'fila-repositorios.json'), JSON.stringify({ status }));
  window.close();
}

/**
 * Entrega e aba MRs (ORQUESTRA_CAPTURE_SCENARIO=fila-entrega): a fila de fila-repositorios na branch de
 * ORQUESTRA_CAPTURE_BRANCH (uma branch com MR no GitLab, só lido), o botão Entregar (no modo demonstração o Desenvolvedor
 * não publica nada), a barra vertical, a aba MRs e a volta ao chat.
 */
export async function runQueueDeliveryCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const kit = captureKit(window, outputDir);
  const { capture, run, waitFor, runStatus } = kit;
  await runQueueWithRepository(window, kit, process.env.ORQUESTRA_CAPTURE_BRANCH ?? 'orquestra/captura', { done: '42a-entregar' });
  await run(clickScript('deliver-run'));
  await waitFor(runStatus('delivered'), 120000);
  await waitFor(`!document.querySelector('[data-testid="rail-mergeRequests"]')?.disabled`, 60000);
  await wait(1000);
  await capture('42b-entregue');
  await run(clickScript('rail-mergeRequests'));
  await waitFor(`document.querySelector('[data-testid^="merge-request-"]')`, 60000);
  await wait(1200);
  await capture('42c-aba-mrs');
  // Só abre o menu do último estágio (o do snapshot): nenhum botão de ação é clicado, nada roda no GitLab.
  await run(`[...document.querySelectorAll('[data-testid="pipeline-stages"] button')].pop()?.click()`);
  await wait(800);
  await capture('42e-menu-estagio');
  await run(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
  await wait(400);
  await run(clickScript('rail-chat'));
  await wait(800);
  await capture('42d-volta-chat');
  const result = await run(`({
    status: document.querySelector('[data-testid="queue-rail"]')?.dataset.status ?? null,
    mergeRequests: document.querySelectorAll('[data-testid^="merge-request-"]').length,
    // Centro da barra vertical menos o centro da janela (0 = centrada na altura da janela).
    railOffset: (() => {
      const rect = document.querySelector('[data-testid="conversation-rail"]')?.getBoundingClientRect();
      return rect ? Math.round(rect.top + rect.height / 2 - window.innerHeight / 2) : null;
    })(),
  })`);
  writeFileSync(path.join(outputDir, 'fila-entrega.json'), JSON.stringify(result));
  window.close();
}

/**
 * Menu de tema do cabeçalho (ORQUESTRA_CAPTURE_SCENARIO=tema): a grade de miniaturas, a troca para o Dracula e o atalho
 * para a aba Aparência das Configurações.
 */
export async function runThemeMenuCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run } = captureKit(window, outputDir);
  await wait(4000);
  await run(setupPreviewScript('skip'));
  await wait(1200);
  await run(clickScript('theme-menu'));
  await wait(800);
  await capture('47a-menu-tema');
  // Mouse sobre o Nord: o rodapé mostra o nome dele no lugar do tema atual.
  const nord = await run(`(() => {
    const rect = document.querySelector('[data-testid="theme-option-nord"]').getBoundingClientRect();
    return { x: Math.round(rect.x + rect.width / 2), y: Math.round(rect.y + rect.height / 2) };
  })()`);
  if (nord) window.webContents.sendInputEvent({ type: 'mouseMove', x: nord.x, y: nord.y });
  await wait(500);
  await capture('47a2-mouse-no-nord');
  window.webContents.sendInputEvent({ type: 'mouseMove', x: 10, y: 500 });
  await wait(300);
  await run(clickScript('theme-option-dracula'));
  await wait(800);
  await capture('47b-tema-trocado');
  await run(clickScript('theme-menu-appearance'));
  await wait(1000);
  await capture('47c-aparencia');
  await run(setThemeScript('gpt-dark'));
  window.close();
}

/**
 * Como a fila anda (ORQUESTRA_CAPTURE_SCENARIO=publicacao): Configurações > Geral sem preferência de publicação, o editor
 * da fila padrão (composição travada, só a aprovação do plano e a publicação mudam), a troca das escolhas com o resumo,
 * a gravação e o editor reaberto; no fim, o editor de uma fila nova com os padrões e a descrição do modo de permissão.
 */
export async function runPublishingApprovalCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run } = captureKit(window, outputDir);
  const flowState = `(() => ({
    plan: document.querySelector('[data-testid="queue-plan-approval"]')?.dataset.value,
    publication: document.querySelector('[data-testid="queue-publication"]')?.dataset.value,
    agents: document.querySelector('[data-testid="queue-agents"]')?.innerText.replace(/\\s+/g, ' '),
    canSave: !document.querySelector('[data-testid="queue-editor-submit"]')?.disabled,
    name: document.querySelector('[data-testid="queue-name"]')?.textContent ?? document.querySelector('[data-testid="queue-name-input"]')?.value,
    scrolls: (() => { const c = document.querySelector('.mantine-Modal-content'); return c.scrollHeight > c.clientHeight; })(),
  }))()`;
  const openDefaultQueue = `document.querySelector('[aria-label^="Editar fila"]')?.click()`;
  const states: Record<string, unknown> = {};
  await wait(4000);
  await run(setupPreviewScript('skip'));
  await wait(1200);
  await run(clickScript('open-settings'));
  await wait(800);
  await run(clickScript('settings-tab-general'));
  await wait(600);
  states.generalHasPublishing = await run(`document.querySelector('.mantine-Modal-content')?.innerText.includes('Publicação')`);
  await capture('48a-configuracoes-gerais');
  await run(`document.querySelector('.mantine-Modal-close')?.click()`);
  await wait(600);
  await run(openDefaultQueue);
  await wait(1000);
  states.opened = await run(flowState);
  await capture('48b-fila-padrao-editor');
  await run(clickScript('queue-plan-approval-whenInDoubt'));
  await run(clickScript('queue-publication-automatic'));
  await wait(500);
  states.changed = await run(flowState);
  await capture('48c-fila-padrao-escolhas');
  await run(clickScript('queue-editor-submit'));
  await wait(1200);
  await run(openDefaultQueue);
  await wait(1000);
  states.reopened = await run(flowState);
  await capture('48d-fila-padrao-reaberta');
  await run(clickScript('queue-plan-approval-always'));
  await run(clickScript('queue-publication-onClick'));
  await wait(300);
  await run(clickScript('queue-editor-submit'));
  await wait(1200);
  // A maior fila do usuário (com um agente personalizado): o editor precisa caber sem rolagem.
  await run(`[...document.querySelectorAll('[aria-label^="Editar fila"]')].pop()?.click()`);
  await wait(1000);
  states.custom = await run(flowState);
  await capture('48g-fila-personalizada');
  // Hover no remover do primeiro agente (vermelho) e a cor do Excluir fila.
  const removeRect = (await run(`(() => {
    const r = document.querySelector('[aria-label$="da fila"][aria-label^="Remover"]').getBoundingClientRect();
    return { x: Math.round(r.x + r.width / 2), y: Math.round(r.y + r.height / 2) };
  })()`)) as { x: number; y: number };
  window.webContents.sendInputEvent({ type: 'mouseMove', x: removeRect.x, y: removeRect.y });
  await wait(400);
  states.removeHover = await run(`(() => {
    const button = document.querySelector('[aria-label$="da fila"][aria-label^="Remover"]');
    const remove = getComputedStyle(button).color;
    const del = [...document.querySelectorAll('button')].find((b) => b.textContent.includes('Excluir fila'));
    return { remove, removeRadius: getComputedStyle(button).borderRadius, delete: del && getComputedStyle(del).color, deleteBorder: del && getComputedStyle(del).borderColor, deleteBg: del && getComputedStyle(del).backgroundColor };
  })()`);
  await capture('48k-remover-hover');
  window.webContents.sendInputEvent({ type: 'mouseMove', x: 5, y: 5 });
  // Editor do agente personalizado (Resumidor), por cima: o Excluir agente com o mesmo vermelho.
  await run(`[...document.querySelectorAll('[aria-label^="Editar agente:"]')].pop()?.click()`);
  await wait(1000);
  states.agentDelete = await run(`(() => {
    const del = [...document.querySelectorAll('button')].find((b) => b.textContent.includes('Excluir agente'));
    return del && { color: getComputedStyle(del).color, background: getComputedStyle(del).backgroundColor };
  })()`);
  await capture('48l-excluir-agente');
  await run(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
  await wait(600);
  // Renomear pelo lápis do cabeçalho; Esc desfaz e não fecha o editor.
  await run(`document.querySelector('[aria-label="Renomear fila"]')?.click()`);
  await wait(400);
  await run(`(() => {
    const input = document.querySelector('[data-testid="queue-name-input"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, 'Com resumo e docs');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await wait(300);
  states.renaming = await run(flowState);
  await capture('48j-renomeando');
  await run(
    `document.querySelector('[data-testid="queue-name-input"]')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`,
  );
  await wait(400);
  states.renameReverted = await run(`document.querySelector('[data-testid="queue-name"]')?.textContent`);
  // O último agente sobe uma posição pelo teclado: a parada da publicação acompanha o Publicador.
  await run(
    `[...document.querySelectorAll('[aria-label^="Mover "]')].pop()?.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }))`,
  );
  await wait(500);
  states.moved = await run(flowState);
  await capture('48h-fila-reordenada');
  // Sem o Publicador, a fila não publica: some a parada da publicação.
  await run(`document.querySelector('[aria-label="Remover Publicador da fila"]')?.click()`);
  await wait(500);
  states.withoutPublisher = await run(flowState);
  await capture('48i-fila-sem-publicador');
  await run(clickScript('queue-editor-close'));
  await wait(600);
  await run(clickScript('create-queue'));
  await wait(1000);
  states.created = await run(flowState);
  await capture('48e-fila-nova');
  await run(clickScript('queue-editor-close'));
  await run(clickScript('queue-default'));
  await wait(600);
  await run(clickScript('permission-mode'));
  await wait(600);
  await capture('48f-modo-de-permissao');
  appendFileSync(path.join(outputDir, 'fluxo.json'), JSON.stringify(states, null, 2));
  window.close();
}

/**
 * Notificações (ORQUESTRA_CAPTURE_SCENARIO=notificacoes), no modo demonstração: a seção nas Configurações com o aviso do
 * Windows ligado nos quatro momentos, uma resposta do chat livre e uma fila até o fim. Os avisos pedidos ao processo
 * principal vão para avisos.json, na ordem; no fim, com a janela minimizada, um aviso de teste aparece de verdade.
 */
export async function runNotificationsCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor, runStatus } = captureKit(window, outputDir);
  const requests: unknown[] = [];
  const pageErrors: string[] = [];
  ipcMain.on(IpcChannel.ShowNotification, (_, request) => requests.push({ ...request, focused: window.isFocused() }));
  window.webContents.on('console-message', (_, level, message) => {
    if (level >= 3) pageErrors.push(message);
  });
  await wait(4000);
  await run(setupPreviewScript('skip'));
  await wait(1000);
  await run(`(async () => {
    await window.orquestra.invoke('agents.setGlobalModel', { model: { providerId: 'demo', model: 'demo-echo', effort: 'medium' } });
    for (const id of ['planner', 'developer', 'tester', 'reviewer', 'publisher']) {
      await window.orquestra.invoke('agents.configureBuiltIn', { id, modelSource: 'global', models: [], extraInstructions: '' });
    }
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1000);
  await run(clickScript('open-settings'));
  await wait(800);
  await run(clickScript('settings-tab-notifications'));
  await wait(700);
  await capture('49a-notificacoes');
  for (const kind of ['agentSucceeded', 'agentFailed', 'runSucceeded', 'freeChatReplied']) {
    await run(`(() => {
      const toggle = document.querySelector('[data-testid="notification-${kind}-system"]');
      if (toggle && !toggle.checked) toggle.click();
    })()`);
  }
  await run(clickScript('notification-runSucceeded-preview'));
  await wait(1200);
  await capture('49b-avisos-ligados');
  await run(`document.querySelector('.mantine-Modal-close')?.click()`);
  await wait(600);
  await run(sendMessageScript('Olá, tudo bem?'));
  await wait(6000);
  await capture('49c-chat-livre');
  await run(clickScript('queue-default'));
  await wait(800);
  await run(sendMessageScript('Crie a validação de CPF'));
  await waitFor(runStatus('awaitingPlanApproval'));
  await wait(1500);
  await run(clickScript('approve-plan'));
  const finished = await waitFor(runStatus('approved'), 90000);
  await wait(2000);
  await capture('49d-fila-concluida');
  window.minimize();
  await wait(800);
  await run(`window.orquestra.showNotification({ title: 'Orquestra', body: 'Aviso de teste das notificações', conversationId: 'teste' })`);
  await wait(1500);
  writeFileSync(path.join(outputDir, 'avisos.json'), JSON.stringify({ finished, requests, pageErrors }, null, 2));
  window.close();
}

/**
 * Falha e retomada (ORQUESTRA_CAPTURE_SCENARIO=falha-continuar), no modo demonstração: o pedido com o gatilho faz o
 * Testador falhar; a faixa mostra "Trocar LLM" e "Continuar", e o campo, para quem vai a mensagem. "Continuar" retoma no
 * Testador (e falha de novo, o gatilho segue no pedido); uma mensagem para o Testador, sem o gatilho, leva a fila ao fim.
 * Os avisos pedidos ao processo principal vão para falha-continuar.json, com quem atuou em cada passo; no fim, a seta de
 * ir ao fim do chat.
 */
export async function runFailureResumeCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor, runStatus } = captureKit(window, outputDir);
  const requests: unknown[] = [];
  const pageErrors: string[] = [];
  ipcMain.on(IpcChannel.ShowNotification, (_, request) => requests.push(request));
  window.webContents.on('console-message', (_, level, message) => {
    if (level >= 3) pageErrors.push(message);
  });
  // Quem respondeu na conversa mais recente, na ordem (com a situação de cada resposta).
  const agentsInChat = () =>
    run(`(async () => {
      const page = await window.orquestra.invoke('conversations.list');
      const view = await window.orquestra.invoke('conversations.get', { id: page.items[0].id });
      return view.messages.filter((m) => m.agentId).map((m) => m.agentId + ':' + (m.step ?? '') + ':' + m.status);
    })()`);
  await wait(4000);
  await run(setupPreviewScript('skip'));
  await wait(1000);
  await run(`(async () => {
    await window.orquestra.invoke('agents.setGlobalModel', { model: { providerId: 'demo', model: 'demo-echo', effort: 'medium' } });
    for (const id of ['planner', 'developer', 'tester', 'reviewer', 'publisher']) {
      await window.orquestra.invoke('agents.configureBuiltIn', { id, modelSource: 'global', models: [], extraInstructions: '' });
    }
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1000);
  await run(clickScript('open-settings'));
  await wait(800);
  await run(clickScript('settings-tab-notifications'));
  await wait(700);
  for (const kind of ['agentSucceeded', 'agentFailed', 'runSucceeded', 'freeChatReplied']) {
    await run(`(() => {
      const toggle = document.querySelector('[data-testid="notification-${kind}-system"]');
      if (toggle && !toggle.checked) toggle.click();
    })()`);
  }
  await run(`document.querySelector('.mantine-Modal-close')?.click()`);
  await wait(600);
  await run(clickScript('queue-default'));
  await wait(800);
  await run(sendMessageScript('Crie a validação de CPF e simule uma falha'));
  await waitFor(runStatus('awaitingPlanApproval'));
  await wait(1500);
  await run(clickScript('approve-plan'));
  const failed = await waitFor(runStatus('failed'), 90000);
  await wait(1500);
  await capture('50a-faixa-de-falha');
  await run(clickScript('failed-agent-model'));
  await wait(800);
  await capture('50b-trocar-llm');
  await run(clickScript('failed-agent-model'));
  await wait(500);
  await run(clickScript('resume-recipient'));
  await wait(800);
  await capture('50c-para-quem');
  await run(clickScript('resume-recipient'));
  await wait(500);
  const strip = await run(`({
    text: document.querySelector('[data-testid="run-action-strip"]')?.textContent ?? null,
    recipient: document.querySelector('[data-testid="resume-recipient"]')?.textContent ?? null,
    placeholder: document.querySelector('[data-testid="composer-input"]')?.getAttribute('placeholder') ?? null,
  })`);
  const beforeResume = await agentsInChat();
  await run(clickScript('resume-run'));
  await wait(1000);
  const failedAgain = await waitFor(runStatus('failed'), 60000);
  await wait(1500);
  const afterResume = await agentsInChat();
  await capture('50d-continuar-falhou-de-novo');
  await run(sendMessageScript('Teste de novo, agora sem falha'));
  const finished = await waitFor(runStatus('approved'), 90000);
  await wait(2500);
  const afterMessage = await agentsInChat();
  await capture('50e-fila-concluida');
  await run(
    `(() => { const list = document.querySelector('[data-testid="message-list"]'); list.dispatchEvent(new WheelEvent('wheel', { deltaY: -400, bubbles: true })); list.scrollTop = 0; })()`,
  );
  await wait(800);
  const arrowShown = await run(`Boolean(document.querySelector('[data-testid="follow-latest"]'))`);
  await capture('50f-seta-ir-ao-fim');
  await run(clickScript('follow-latest'));
  await wait(800);
  const followed = await run(`(() => {
    const list = document.querySelector('[data-testid="message-list"]');
    return { atBottom: list.scrollHeight - list.scrollTop - list.clientHeight < 2, arrow: Boolean(document.querySelector('[data-testid="follow-latest"]')) };
  })()`);
  await capture('50g-acompanhando');
  writeFileSync(
    path.join(outputDir, 'falha-continuar.json'),
    JSON.stringify(
      { failed, strip, beforeResume, failedAgain, afterResume, finished, afterMessage, arrowShown, followed, requests, pageErrors },
      null,
      2,
    ),
  );
  window.close();
}

/**
 * Mensagem a um agente sem falha (ORQUESTRA_CAPTURE_SCENARIO=fila-volta), no modo demonstração: com a fila aprovada, o menu
 * "Para:" escolhe o Desenvolvedor e "Voltar a onde a fila estava"; só ele atua e a execução volta a aprovada. Depois, para o
 * Revisor seguindo a fila. Quem atuou em cada passo vai para fila-volta.json.
 */
export async function runRecipientDetourCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor, runStatus } = captureKit(window, outputDir);
  const pageErrors: string[] = [];
  window.webContents.on('console-message', (_, level, message) => {
    if (level >= 3) pageErrors.push(message);
  });
  // A conversa mais recente: quem respondeu (com a situação) e a execução.
  const latest = `(async () => {
    const page = await window.orquestra.invoke('conversations.list');
    const view = await window.orquestra.invoke('conversations.get', { id: page.items[0].id });
    return { run: view.run, agents: view.messages.filter((m) => m.agentId).map((m) => m.agentId + ':' + m.status) };
  })()`;
  // A execução parou de novo (aprovada) com mais respostas que antes, nenhuma em andamento.
  const settledAfter = (replies: number) =>
    `(${latest}).then(({ run, agents }) => run.status === 'approved' && agents.length > ${replies} && !agents.some((a) => a.endsWith(':streaming')))`;
  await wait(4000);
  await run(setupPreviewScript('skip'));
  await wait(1000);
  await run(`(async () => {
    await window.orquestra.invoke('agents.setGlobalModel', { model: { providerId: 'demo', model: 'demo-echo', effort: 'medium' } });
    for (const id of ['planner', 'developer', 'tester', 'reviewer', 'publisher']) {
      await window.orquestra.invoke('agents.configureBuiltIn', { id, modelSource: 'global', models: [], extraInstructions: '' });
    }
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1000);
  await run(clickScript('queue-default'));
  await wait(800);
  await run(sendMessageScript('Crie a validação de CPF'));
  await waitFor(runStatus('awaitingPlanApproval'));
  await wait(1500);
  await run(clickScript('approve-plan'));
  await waitFor(runStatus('approved'), 90000);
  await wait(2000);
  const approved = await run(latest);
  await capture('51a-fila-aprovada-novo-pedido');
  await run(clickScript('resume-recipient'));
  await wait(800);
  await capture('51b-menu-agentes');
  await run(clickScript('resume-recipient-developer'));
  await wait(500);
  await run(clickScript('resume-recipient'));
  await wait(800);
  await run(clickScript('resume-after-returnToPrevious'));
  await wait(600);
  await capture('51c-menu-voltar');
  await run(clickScript('resume-recipient'));
  await wait(600);
  const composer = await run(`({
    recipient: document.querySelector('[data-testid="resume-recipient"]')?.textContent ?? null,
    placeholder: document.querySelector('[data-testid="composer-input"]')?.getAttribute('placeholder') ?? null,
  })`);
  await capture('51d-para-dev-e-volta');
  await run(sendMessageScript('Renomeie a função para validarCpf'));
  await waitFor(runStatus('running'), 10000);
  await capture('51e-dev-na-volta');
  await waitFor(settledAfter(approved.agents.length), 90000);
  await wait(2000);
  const afterDetour = await run(latest);
  await capture('51f-voltou-aprovada');
  // A escolha vale só para aquela mensagem: o campo volta a "Novo pedido". Agora, para o Revisor seguindo a fila.
  const resetRecipient = await run(`document.querySelector('[data-testid="resume-recipient"]')?.textContent ?? null`);
  await run(clickScript('resume-recipient'));
  await wait(800);
  await run(clickScript('resume-recipient-reviewer'));
  await wait(600);
  await run(sendMessageScript('Revise de novo com atenção ao nome'));
  await waitFor(settledAfter(afterDetour.agents.length), 90000);
  await wait(2000);
  const afterFollow = await run(latest);
  await capture('51g-revisor-seguindo-a-fila');
  writeFileSync(
    path.join(outputDir, 'fila-volta.json'),
    JSON.stringify({ approved, composer, afterDetour, resetRecipient, afterFollow, pageErrors }, null, 2),
  );
  window.close();
}

/** A cópia isolada mais recente entre as pastas raiz da captura (`<raiz>/.orquestra/<repositório>-<execução>`). */
function newestWorkCopy(): string | null {
  const roots = (process.env.ORQUESTRA_CAPTURE_ROOTS ?? '').split(';').filter(Boolean);
  const copies = roots.flatMap((root) => {
    const folder = path.join(root, '.orquestra');
    try {
      return readdirSync(folder).map((name) => path.join(folder, name));
    } catch {
      return [];
    }
  });
  return copies.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0] ?? null;
}

/**
 * Abas Alterações e Tarefa (ORQUESTRA_CAPTURE_SCENARIO=fila-alteracoes): a fila de fila-repositorios na branch de
 * ORQUESTRA_CAPTURE_BRANCH (com a chave de uma tarefa do YouTrack, só lida). Com a cópia aberta, a captura muda um arquivo
 * e cria outro (ficam sem commit); depois abre o diff, recolhe um arquivo e abre a ficha da tarefa.
 */
export async function runQueueChangesCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const kit = captureKit(window, outputDir);
  const { capture, run, waitFor } = kit;
  let copy: string | null = null;
  await runQueueWithRepository(
    window,
    kit,
    process.env.ORQUESTRA_CAPTURE_BRANCH ?? 'orquestra/captura',
    { done: '45a-fila-concluida' },
    () => {
      copy = newestWorkCopy();
      if (!copy) return;
      // Um arquivo commitado (sem assinatura, só na cópia de teste), um alterado e um novo sem commit.
      appendFileSync(path.join(copy, 'CHANGELOG.md'), '\n* Entrada de teste da captura das Alterações\n');
      const identity = ['-c', 'user.name=Captura', '-c', 'user.email=captura@x.com', '-c', 'commit.gpgsign=false'];
      execFileSync('git', ['-C', copy, ...identity, 'commit', '-qam', 'Captura: entrada no CHANGELOG']);
      appendFileSync(path.join(copy, 'README.md'), '\nAjuste feito pela captura das Alterações.\n');
      writeFileSync(
        path.join(copy, 'utilitario-captura.ts'),
        "export function somar(a: number, b: number): number {\n  return a + b;\n}\n\nexport const NOME = 'captura';\n",
      );
    },
  );
  await waitFor(`!document.querySelector('[data-testid="rail-changes"]')?.disabled`, 60000);
  await wait(800);
  await capture('45b-barra-contador');
  await run(clickScript('rail-changes'));
  await waitFor(`document.querySelector('[data-testid="changes-file"]')`, 60000);
  await wait(1200);
  await capture('45c-aba-alteracoes');
  // Os arquivos começam recolhidos: expande todos e rola até o fim do diff.
  await run(clickScript('changes-toggle-all'));
  await wait(800);
  await capture('45d-todos-expandidos');
  await run(clickScript('changes-toggle-all'));
  await wait(500);
  // O último arquivo da árvore: abre e rola o diff até ele.
  await run(`[...document.querySelectorAll('[data-testid="changes-tree-file"]')].pop()?.click()`);
  await wait(1000);
  await capture('45d2-arvore-clique');
  await run(clickScript('changes-tree-toggle'));
  await wait(600);
  await capture('45d3-arvore-recolhida');
  await run(clickScript('changes-tree-toggle'));
  await wait(600);
  await run(`document.querySelector('[data-testid="changes-panel"]').scrollTop = 1e6`);
  await wait(500);
  await capture('45e-fim-do-diff');
  const changes = await run(`({
    files: document.querySelectorAll('[data-testid="changes-file"]').length,
    uncommittedBadges: [...document.querySelectorAll('[data-testid="changes-file"]')].filter((f) => f.textContent.includes('sem commit')).length,
    railCount: document.querySelector('[data-testid="rail-changes"]')?.closest('.mantine-Indicator-root')?.textContent ?? null,
  })`);
  const taskReady = await waitFor(`!document.querySelector('[data-testid="rail-task"]')?.disabled`, 60000);
  await run(clickScript('rail-task'));
  await waitFor(`document.querySelector('[data-testid="task-issue"]')`, 30000);
  await wait(1500);
  await capture('45f-aba-tarefa');
  // Só abre a confirmação do /dev-ia-review: a captura nunca comenta no YouTrack.
  const reviewButton = await run(`Boolean(document.querySelector('[data-testid="task-request-review"]'))`);
  if (reviewButton) {
    await run(clickScript('task-request-review'));
    await wait(700);
    await capture('45f2-pedir-revisao');
    await run(clickScript('task-request-review'));
    await wait(400);
  }
  await run(`document.querySelector('[data-testid="task-panel"]').scrollTop = 1e6`);
  await wait(500);
  await capture('45g-tarefa-comentarios');
  // O comentário com tabela na coluna e depois em tela cheia (sem tabela, o último).
  // Rola só o painel (`scrollIntoView` rolaria também a janela do app).
  await run(`(() => {
    const panel = document.querySelector('[data-testid="task-panel"]');
    const table = panel?.querySelector('table');
    if (table) panel.scrollTop += table.getBoundingClientRect().top - panel.getBoundingClientRect().top - 12;
  })()`);
  await wait(500);
  await capture('45g2-tabela-na-coluna');
  await run(`(() => {
    const comments = [...document.querySelectorAll('[data-testid="comment-expand"]')];
    const withTable = comments.find((button) => button.closest('[class*="comment"]')?.querySelector('table'));
    (withTable ?? comments[comments.length - 1])?.click();
  })()`);
  await wait(1200);
  await capture('45h-comentario-tela-cheia');
  // O modal tem o tamanho do conteúdo: com a tabela, até a largura da janela; com um comentário curto, estreito.
  const wideModal = await run(`Math.round(document.querySelector('.mantine-Modal-content')?.getBoundingClientRect().width ?? 0)`);
  await run(`document.querySelector('.mantine-Modal-close')?.click()`);
  await wait(600);
  await run(`(() => {
    const comments = [...document.querySelectorAll('[data-testid="comment-expand"]')];
    const short = comments.find((button) => (button.closest('[class*="comment"]')?.textContent.length ?? 1e9) < 400);
    short?.click();
  })()`);
  await wait(1000);
  const shortModal = await run(`Math.round(document.querySelector('.mantine-Modal-content')?.getBoundingClientRect().width ?? 0)`);
  await capture('45i-comentario-curto');
  const task = await run(`({
    ready: ${taskReady},
    reviewButton: ${reviewButton},
    key: document.querySelector('[data-testid="task-issue"] [class*="key"]')?.textContent ?? null,
    wideModal: ${wideModal},
    shortModal: ${shortModal},
    railTooltip: document.querySelector('[data-testid="rail-task"]')?.getAttribute('aria-label') ?? null,
  })`);
  writeFileSync(path.join(outputDir, 'fila-alteracoes.json'), JSON.stringify({ copy, changes, task }));
  window.close();
}

/**
 * Ações dos MRs (ORQUESTRA_CAPTURE_SCENARIO=aba-mrs): com uma cópia do banco do usuário em user-data, abre a conversa
 * cujo título tem ORQUESTRA_CAPTURE_CONVERSATION, a aba MRs (só lê o GitLab), o menu "..." de um MR e a confirmação de
 * fechar, que é cancelada. Nenhuma ação é confirmada: nada muda no GitLab.
 */
export async function runMergeRequestActionsCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor } = captureKit(window, outputDir);
  const title = JSON.stringify(process.env.ORQUESTRA_CAPTURE_CONVERSATION ?? 'CLOUD-');
  await wait(2500);
  await run(
    `[...document.querySelectorAll('nav *, aside *')].find((el) => el.children.length === 0 && el.textContent.includes(${title}))?.click()`,
  );
  await waitFor(`!document.querySelector('[data-testid="rail-mergeRequests"]')?.disabled`, 30000);
  await run(clickScript('rail-mergeRequests'));
  await waitFor(`document.querySelector('[data-testid="merge-request-actions"]')`, 90000);
  await wait(1500);
  await capture('50a-selo-rascunho');
  await run(clickScript('merge-request-actions'));
  await wait(700);
  await capture('50b-menu-mr');
  const menu = await run(`[...document.querySelectorAll('.mantine-Menu-item')].map((item) => item.textContent.trim())`);
  // Só abre a confirmação de fechar e cancela.
  await run(clickScript('merge-request-close'));
  await wait(800);
  await capture('50c-confirmar-fechar');
  const modal = await run(`document.querySelector('.mantine-Modal-content')?.textContent ?? null`);
  await run(
    `[...document.querySelectorAll('.mantine-Modal-content button')].find((button) => button.textContent.trim() === 'Cancelar')?.click()`,
  );
  await wait(600);
  const result = await run(`({
    readiness: [...document.querySelectorAll('[data-testid="merge-request-readiness"]')].map((badge) => badge.textContent.trim()),
    modalClosed: !document.querySelector('.mantine-Modal-content'),
  })`);
  writeFileSync(path.join(outputDir, 'aba-mrs.json'), JSON.stringify({ menu, modal, ...result }));
  window.close();
}

/**
 * Painel Acompanhar execuções (ORQUESTRA_CAPTURE_SCENARIO=acompanhar-execucoes): com uma cópia do banco do usuário em
 * user-data, abre o painel pela barra lateral, filtra por situação, abre uma conversa pela linha e volta ao painel. Só lê.
 */
export async function runRunOverviewCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor } = captureKit(window, outputDir);
  await wait(2500);
  await run(clickScript('open-run-overview'));
  await waitFor(`document.querySelector('[data-testid="run-overview-row"]')`, 30000);
  await wait(1200);
  await capture('52a-acompanhar-execucoes');
  const readRows = `[...document.querySelectorAll('[data-testid="run-overview-row"]')].map((row) => ({
    activity: row.dataset.activity,
    text: row.textContent.trim(),
  }))`;
  const all = await run(readRows);
  const filters = await run(`[...document.querySelectorAll('[data-testid^="run-overview-filter-"]')].map((tab) => tab.textContent.trim())`);
  const filtered: Record<string, unknown> = {};
  for (const activity of ['waitingForUser', 'done', 'stopped']) {
    await run(clickScript(`run-overview-filter-${activity}`));
    await wait(900);
    filtered[activity] = await run(readRows);
    if (activity === 'stopped') await capture('52b-filtro-paradas');
  }
  await run(clickScript('run-overview-filter-all'));
  await wait(900);
  await run(`document.querySelector('[data-testid="run-overview-row"]')?.click()`);
  await waitFor(`!document.querySelector('[data-testid="run-overview"]')`, 15000);
  await wait(1500);
  await capture('52c-conversa-aberta-pelo-painel');
  const opened = await run(`document.querySelector('[data-testid="chat-title"]')?.textContent ?? null`);
  await run(clickScript('open-run-overview'));
  await waitFor(`document.querySelector('[data-testid="run-overview-row"]')`, 15000);
  writeFileSync(path.join(outputDir, 'acompanhar-execucoes.json'), JSON.stringify({ filters, all, filtered, opened }, null, 2));
  window.close();
}

/**
 * Chamadas de ferramenta no histórico (ORQUESTRA_CAPTURE_SCENARIO=historico-ferramentas): com um banco em user-data que
 * já tem uma resposta com chamadas, abre a conversa cujo título tem ORQUESTRA_CAPTURE_CONVERSATION e mostra as chamadas
 * gravadas, lidas do banco ao abrir (o app acabou de subir: nada veio de evento).
 */
export async function runToolHistoryCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor } = captureKit(window, outputDir);
  const title = JSON.stringify(process.env.ORQUESTRA_CAPTURE_CONVERSATION ?? '');
  await wait(2500);
  await run(
    `[...document.querySelectorAll('nav *, aside *')].find((el) => el.children.length === 0 && el.textContent.includes(${title}))?.click()`,
  );
  await waitFor(`document.querySelector('[data-testid="tool-calls"]')`, 30000);
  await wait(800);
  await capture('51a-chamadas-no-historico');
  const calls = await run(`[...document.querySelectorAll('[data-testid="tool-calls"]')].map((list) => list.textContent.trim())`);
  writeFileSync(path.join(outputDir, 'historico-ferramentas.json'), JSON.stringify({ calls }));
  window.close();
}

/**
 * Intervalo do diff (ORQUESTRA_CAPTURE_SCENARIO=alteracoes-commits): com uma cópia do banco do usuário em user-data, abre
 * a conversa cujo título tem ORQUESTRA_CAPTURE_CONVERSATION e a aba Alterações; abre a lista "até", escolhe o penúltimo
 * commit, liga "Só este commit" e volta com "Ver tudo". Só lê o git local.
 */
export async function runChangesRangeCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor } = captureKit(window, outputDir);
  const title = JSON.stringify(process.env.ORQUESTRA_CAPTURE_CONVERSATION ?? 'CLOUD-');
  const summary = () =>
    run(`({
      from: document.querySelector('[data-testid="changes-range-from"]')?.value ?? null,
      to: document.querySelector('[data-testid="changes-range-to"]')?.value ?? null,
      files: document.querySelectorAll('[data-testid="changes-file"]').length,
      single: document.querySelector('[data-testid="changes-range-single"]')?.getAttribute('aria-pressed') ?? null,
    })`);
  // Clica no item da lista do seletor (a lista do outro seletor também fica no DOM, escondida).
  const chooseOption = (testId: string, index: number) =>
    run(`(() => {
      const input = document.querySelector('[data-testid="${testId}"]');
      const listbox = document.getElementById(input.getAttribute('aria-controls'));
      listbox?.querySelectorAll('.mantine-Select-option')[${index}]?.click();
    })()`);
  await wait(2500);
  await run(
    `[...document.querySelectorAll('nav *, aside *')].find((el) => el.children.length === 0 && el.textContent.includes(${title}))?.click()`,
  );
  await waitFor(`!document.querySelector('[data-testid="rail-changes"]')?.disabled`, 30000);
  await run(clickScript('rail-changes'));
  await waitFor(`document.querySelector('[data-testid="changes-range"]')`, 60000);
  await wait(1200);
  await capture('51a-barra-intervalo');
  const whole = await summary();
  await run(clickScript('changes-range-to'));
  await wait(700);
  await capture('51b-lista-ate');
  // O 3º item: a versão atual, o último commit e o penúltimo.
  await chooseOption('changes-range-to', 2);
  await wait(2500);
  await capture('51c-ate-penultimo');
  const untilCommit = await summary();
  await run(clickScript('changes-range-single'));
  await wait(2500);
  await capture('51d-so-este-commit');
  const single = await summary();
  await run(clickScript('changes-range-from'));
  await wait(700);
  await capture('51e-lista-de');
  await run(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
  await run(clickScript('changes-range-reset'));
  await wait(2500);
  const reset = await summary();
  writeFileSync(path.join(outputDir, 'alteracoes-commits.json'), JSON.stringify({ whole, untilCommit, single, reset }));
  window.close();
}

/**
 * Entrega sem MR (ORQUESTRA_CAPTURE_SCENARIO=fila-entrega-negada): a fila de fila-repositorios numa branch sem MR no
 * GitLab; no modo demonstração o Desenvolvedor não abre o MR, então a entrega termina como falha, com a nota e o
 * "Entregar de novo".
 */
export async function runQueueDeniedDeliveryCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const kit = captureKit(window, outputDir);
  const { capture, run, waitFor, runStatus } = kit;
  await runQueueWithRepository(window, kit, process.env.ORQUESTRA_CAPTURE_BRANCH ?? 'orquestra/captura-sem-mr', {});
  await run(clickScript('deliver-run'));
  const failed = await waitFor(runStatus('failed'), 120000);
  await wait(1500);
  await capture('46a-entrega-sem-mr');
  const result = await run(`({
    status: document.querySelector('[data-testid="queue-rail"]')?.dataset.status ?? null,
    retry: document.querySelector('[data-testid="deliver-run"]')?.textContent ?? null,
  })`);
  writeFileSync(path.join(outputDir, 'fila-entrega-negada.json'), JSON.stringify({ failed, ...result }));
  window.close();
}

/**
 * Coluna da fila, bloqueios e LLM global (ORQUESTRA_CAPTURE_SCENARIO=fila-coluna), no modo demonstração e sem repositório:
 * o plano com a faixa de ações, o bloqueio esperando a resposta, o painel da coluna e o fim; depois o LLM
 * global nas configurações, o editor de um agente padrão (com instruções adicionais), o do Revisor e o editor de fila.
 */
export async function runQueueRailCapture(window: BrowserWindow, outputDir: string): Promise<void> {
  const { capture, run, waitFor, runStatus } = captureKit(window, outputDir);
  await wait(4000);
  // A configuração copiada é de antes da etapa do nome: o app volta só a ela. O campo descarta números e símbolos.
  const askedForName = await run(`!!document.querySelector('[data-testid="setup-user-name"]')`);
  await capture('44a-setup-nome');
  await run(`document.querySelector('[data-testid="setup-user-name"]')?.focus()`);
  window.webContents.insertText("paulo 2 D'Ávila#");
  await wait(400);
  const typedName = await run(`document.querySelector('[data-testid="setup-user-name"]')?.value`);
  await run(`document.querySelector('[data-testid="setup-user-color"] button[aria-label="Roxo"]')?.click()`);
  await wait(300);
  await capture('44b-setup-nome-digitado');
  await run(clickScript('setup-user-save'));
  await waitFor(`!!document.querySelector('[data-testid="setup-finish"]')`, 8000);
  await capture('44c-setup-concluido');
  await run(clickScript('setup-finish'));
  await wait(800);
  await run(`(async () => {
    await window.orquestra.invoke('agents.setGlobalModel', { model: { providerId: 'demo', model: 'demo-echo', effort: 'medium' } });
    for (const id of ['planner', 'developer', 'tester', 'reviewer']) {
      await window.orquestra.invoke('agents.configureBuiltIn', { id, modelSource: 'global', models: [], extraInstructions: '' });
    }
  })()`);
  window.webContents.reload();
  await wait(3500);
  await run(setupPreviewScript('skip'));
  await wait(1200);
  await run(clickScript('queue-default'));
  await wait(800);
  await run(sendMessageScript('Crie a validação de CPF e simule um bloqueio'));
  await waitFor(runStatus('awaitingPlanApproval'));
  await wait(800);
  await capture('43a-plano-faixa');
  await run(clickScript('approve-plan'));
  await waitFor(runStatus('awaitingBlockerAnswer'));
  await wait(800);
  await capture('43c-bloqueio-aguardando');
  await run(clickScript('queue-rail-expand'));
  await wait(700);
  await capture('43d-painel-da-fila');
  const geometry = await run(`(() => {
    const rail = document.querySelector('[data-testid="queue-rail"]').getBoundingClientRect();
    const main = document.querySelector('main').getBoundingClientRect();
    return { railOffset: Math.round(rail.top + rail.height / 2 - window.innerHeight / 2), railLeft: Math.round(rail.left - main.left) };
  })()`);
  await run(clickScript('queue-rail-expand'));
  await wait(400);
  await run(sendMessageScript('Siga a primeira opção'));
  const finished = await waitFor(runStatus('approved'), 60000);
  await wait(800);
  await capture('43e-fila-aprovada');
  // Rolada um pouco para cima: a conversa aparece nos cantos do campo flutuante, sem uma faixa cortando.
  await run(
    `(() => { const list = document.querySelector('[data-testid="message-list"]'); list.scrollTop = list.scrollHeight - list.clientHeight - 140; })()`,
  );
  await wait(500);
  await capture('43j-conversa-atras-do-campo');
  // Quanto o fim da lista fica acima do campo (positivo = a última mensagem não fica escondida).
  const lastMessageClearance = await run(`(() => {
    const list = document.querySelector('[data-testid="message-list"]');
    list.scrollTop = list.scrollHeight;
    const last = [...list.querySelectorAll('[data-message-id], article')].pop() ?? list.firstElementChild.lastElementChild;
    const composer = document.querySelector('textarea').closest('[class*="composer"]');
    return Math.round(composer.getBoundingClientRect().top - last.getBoundingClientRect().bottom);
  })()`);
  const agentStates = await run(
    `[...document.querySelectorAll('[data-testid^="queue-rail-agent-"]')].map((e) => e.dataset.testid.replace('queue-rail-agent-', '') + ':' + e.dataset.state)`,
  );
  // LLMs da fila: cada agente no global ou num específico, trocado ali mesmo; o LLM global no rodapé.
  await run(clickScript('queue-models-summary'));
  await wait(700);
  await capture('43k-llms-da-fila');
  await run(
    `[...document.querySelectorAll('[data-testid="queue-models-source-developer"] label')].find((l) => l.textContent === 'Específico')?.click()`,
  );
  await waitFor(`document.querySelector('[data-testid="queue-models-agent-developer"] [data-testid="agent-model-select"]')`, 10000);
  await wait(600);
  await capture('43l-desenvolvedor-especifico');
  await run(`document.querySelector('[data-testid="queue-models-global"] [data-testid="agent-model-select"]')?.click()`);
  await wait(700);
  await capture('43m-trocar-llm-global');
  // Fecha o menu clicando de novo no campo (ele alterna); o painel continua aberto.
  await run(`document.querySelector('[data-testid="queue-models-global"] [data-testid="agent-model-select"]')?.click()`);
  await wait(400);
  // Revisor no específico: um juiz por linha, com remover e o botão de somar juízes.
  await run(
    `[...document.querySelectorAll('[data-testid="queue-models-source-reviewer"] label')].find((l) => l.textContent === 'Específico')?.click()`,
  );
  await waitFor(`document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="agent-model-select"]')`, 10000);
  await wait(500);
  await capture('43n-revisor-especifico');
  await run(`document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="add-model-button"]')?.click()`);
  await wait(700);
  await capture('43o-somar-juiz');
  await run(`document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="add-model-button"]')?.click()`);
  await wait(400);
  await waitFor(`!document.querySelector('[data-testid="model-cascade"]')`, 5000);
  await wait(400);
  // No global, o primeiro juiz é o LLM global em texto: o Revisor fica sem campo de LLM até somar um juiz.
  await run(
    `[...document.querySelectorAll('[data-testid="queue-models-source-reviewer"] label')].find((l) => l.textContent === 'Global')?.click()`,
  );
  await waitFor(`!document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="agent-model-select"]')`, 10000);
  await wait(500);
  await capture('43p-revisor-global');
  const panelStillOpen = await run(`!!document.querySelector('[data-testid="queue-models-list"]')`);
  const developerSource = await run(
    `window.orquestra.invoke('agents.list').then((agents) => agents.find((a) => a.id === 'developer')?.usesGlobalModel ?? false)`,
  );
  // Fecha o painel pelo próprio botão (ele alterna): as próximas capturas abrem as configurações por baixo dele.
  if (panelStillOpen) await run(clickScript('queue-models-summary'));
  await wait(500);
  await run(clickScript('open-settings'));
  await wait(800);
  await run(clickScript('settings-tab-agents'));
  await wait(1200);
  await capture('43f-llm-global');
  await run(`[...document.querySelectorAll('[data-testid="agent-row-planner"] button')].pop()?.click()`);
  await wait(900);
  await run(`(() => {
    const area = document.querySelector('[data-testid="agent-extra-instructions"]');
    const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
    setter.call(area, 'Escreva os planos em tópicos curtos e cite os arquivos afetados.');
    area.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await wait(500);
  await capture('43g-agente-instrucoes');
  await run(
    `document.querySelector('[data-testid="agent-models-editor"]')?.closest('.mantine-Modal-content')?.querySelector('.mantine-Modal-close')?.click()`,
  );
  await wait(700);
  await run(`[...document.querySelectorAll('[data-testid="agent-row-reviewer"] button')].pop()?.click()`);
  await wait(900);
  await capture('43h-revisor-global');
  await run(
    `document.querySelector('[data-testid="agent-models-editor"]')?.closest('.mantine-Modal-content')?.querySelector('.mantine-Modal-close')?.click()`,
  );
  await wait(700);
  await run(`document.querySelector('.mantine-Modal-close')?.click()`);
  await wait(700);
  await run(clickScript('create-queue'));
  await wait(1200);
  await capture('43i-fila-resolve-bloqueios');
  await run(clickScript('queue-editor-close'));
  await wait(700);
  // Por último (muda o tamanho e o zoom da janela): o painel dos LLMs aberto numa janela baixa, onde a lista dos agentes
  // rola e o LLM global continua fixo embaixo, sem o painel passar da janela.
  await run(clickScript('queue-models-summary'));
  await wait(700);
  // Três juízes extras pelo próprio "+ Juiz" (cada um, o primeiro modelo ainda livre no menu).
  for (let judge = 0; judge < 3; judge++) {
    await run(`document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="add-model-button"]')?.click()`);
    await wait(600);
    await run(
      `[...document.querySelectorAll('[data-testid="model-cascade"] [data-testid^="model-option-"]')].find((o) => !o.disabled && o.getAttribute('aria-disabled') !== 'true' && !o.dataset.disabled)?.click()`,
    );
    await wait(900);
  }
  const reviewerJudges = await run(
    `window.orquestra.invoke('agents.list').then((agents) => agents.find((a) => a.id === 'reviewer')?.ownModels?.length ?? 0)`,
  );
  const [contentWidth, contentHeight] = window.getContentSize();
  // A janela não desce de 600px; com zoom, a página fica com menos altura útil e o painel não cabe inteiro.
  window.setContentSize(contentWidth, 600);
  window.webContents.setZoomFactor(1.4);
  await wait(1200);
  await capture('43q-painel-com-rolagem');
  const panelFit = await run(`(() => {
    const panel = document.querySelector('[data-testid="queue-models-list"]').getBoundingClientRect();
    const viewport = document.querySelector('[data-testid="queue-models-scroll"] .mantine-ScrollArea-viewport');
    const footer = document.querySelector('[data-testid="queue-models-global"]').getBoundingClientRect();
    return { panelTop: Math.round(panel.top), panelBottom: Math.round(panel.bottom), windowHeight: innerHeight,
      scrolls: viewport.scrollHeight > viewport.clientHeight, footerInside: footer.bottom <= panel.bottom };
  })()`);
  window.webContents.setZoomFactor(1);
  window.setContentSize(contentWidth, contentHeight);
  await wait(800);
  // O × de cada juiz: o remover padrão (quadrado, sem fundo), vermelho no hover; remove até o último no específico.
  if (!(await run(`!!document.querySelector('[data-testid="queue-models-list"]')`))) await run(clickScript('queue-models-summary'));
  await wait(600);
  await run(
    `[...document.querySelectorAll('[data-testid="queue-models-source-reviewer"] label')].find((l) => l.textContent === 'Específico')?.click()`,
  );
  await waitFor(`!!document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="remove-judge"]')`, 5000);
  await wait(600);
  const removeRect = await run(`(() => {
    const r = document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="remove-judge"]').getBoundingClientRect();
    return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
  })()`);
  const removeStyle = `(() => { const b = document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="remove-judge"]');
    const c = getComputedStyle(b); return { background: c.backgroundColor, color: c.color, opacity: c.opacity }; })()`;
  const removeIdle = await run(removeStyle);
  if (removeRect) window.webContents.sendInputEvent({ type: 'mouseMove', x: removeRect.x, y: removeRect.y });
  await wait(400);
  const removeHover = await run(removeStyle);
  await capture('44d-remover-juiz-hover');
  const judgeCount = `window.orquestra.invoke('agents.list').then((agents) => agents.find((a) => a.id === 'reviewer')?.ownModels?.length ?? -1)`;
  for (let left = 8; left > 0 && (await run(judgeCount)) > 0; left--) {
    await run(`document.querySelector('[data-testid="queue-models-agent-reviewer"] [data-testid="remove-judge"]')?.click()`);
    await wait(700);
  }
  const judgesAfterRemoving = await run(judgeCount);
  await capture('44e-revisor-sem-juiz');
  await run(clickScript('queue-models-summary'));
  await wait(500);
  // Rodapé: o avatar com a inicial, o @usuário do git e o selo de commit assinado; o clique no avatar troca a cor.
  await run(clickScript('user-avatar'));
  await wait(500);
  // O Grafite escolhido: a amostra escura é a que mostrava o anel serrilhado.
  await run(`document.querySelector('[data-testid="user-avatar-colors"] button[aria-label="Grafite"]')?.click()`);
  await wait(600);
  await capture('44f-cor-do-avatar');
  // De perto, para ver a borda das amostras.
  window.webContents.setZoomFactor(3);
  await wait(800);
  await capture('44f2-cor-do-avatar-zoom');
  window.webContents.setZoomFactor(1);
  await wait(600);
  await run(`document.querySelector('[data-testid="user-avatar-colors"] button[aria-label="Petróleo"]')?.click()`);
  await wait(600);
  const identity = await run(`(async () => ({
    name: document.querySelector('[data-testid="user-name"]')?.textContent,
    gitName: document.querySelector('[data-testid="user-git-name"]')?.textContent,
    signed: !!document.querySelector('[data-testid="user-signed-commits"]'),
    saved: (await window.orquestra.invoke('setup.status')).user,
  }))()`);
  await run(clickScript('user-avatar'));
  await wait(500);
  await capture('44g-rodape');
  writeFileSync(
    path.join(outputDir, 'fila-coluna.json'),
    JSON.stringify({
      finished,
      agentStates,
      lastMessageClearance,
      panelStillOpen,
      developerUsesGlobal: developerSource,
      panelFit,
      reviewerJudges,
      askedForName,
      typedName,
      removeIdle,
      removeHover,
      judgesAfterRemoving,
      identity,
      ...geometry,
    }),
  );

  window.close();
}
