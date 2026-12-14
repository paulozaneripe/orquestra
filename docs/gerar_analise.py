# -*- coding: utf-8 -*-
"""Gera docs/analise-orquestra.pdf - analise e planejamento do projeto Orquestra.

Uso: python docs/gerar_analise.py
Este arquivo e a fonte da verdade do documento; edite aqui e gere novamente.
"""
import os
from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import (KeepTogether, PageBreak, Paragraph, Preformatted,
                                SimpleDocTemplate, Spacer, Table, TableStyle)

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "analise-orquestra.pdf")
FONTS = "C:/Windows/Fonts"

pdfmetrics.registerFont(TTFont("Segoe", f"{FONTS}/segoeui.ttf"))
pdfmetrics.registerFont(TTFont("Segoe-Bold", f"{FONTS}/segoeuib.ttf"))
pdfmetrics.registerFont(TTFont("Consolas", f"{FONTS}/consola.ttf"))
pdfmetrics.registerFontFamily("Segoe", normal="Segoe", bold="Segoe-Bold",
                              italic="Segoe", boldItalic="Segoe-Bold")

ACCENT = colors.HexColor("#10A37F")
INK = colors.HexColor("#1F2328")
MUTED = colors.HexColor("#57606A")
SOFT = colors.HexColor("#F3F5F7")
LINE = colors.HexColor("#D0D7DE")

S = {
    "title": ParagraphStyle("title", fontName="Segoe-Bold", fontSize=30, leading=36, textColor=INK),
    "subtitle": ParagraphStyle("subtitle", fontName="Segoe", fontSize=14, leading=20, textColor=MUTED),
    "h1": ParagraphStyle("h1", fontName="Segoe-Bold", fontSize=18, leading=24, textColor=INK,
                         spaceBefore=6, spaceAfter=8),
    "h2": ParagraphStyle("h2", fontName="Segoe-Bold", fontSize=13, leading=18, textColor=ACCENT,
                         spaceBefore=10, spaceAfter=4),
    "body": ParagraphStyle("body", fontName="Segoe", fontSize=10, leading=15, textColor=INK, spaceAfter=5),
    "bullet": ParagraphStyle("bullet", fontName="Segoe", fontSize=10, leading=15, textColor=INK,
                             leftIndent=14, bulletIndent=4, spaceAfter=2),
    "cell": ParagraphStyle("cell", fontName="Segoe", fontSize=8.8, leading=12, textColor=INK),
    "cellh": ParagraphStyle("cellh", fontName="Segoe-Bold", fontSize=8.8, leading=12, textColor=colors.white),
    "code": ParagraphStyle("code", fontName="Consolas", fontSize=8.2, leading=10.5, textColor=INK,
                           backColor=SOFT, borderPadding=6, leftIndent=6, rightIndent=6,
                           spaceBefore=4, spaceAfter=8),
    "note": ParagraphStyle("note", fontName="Segoe", fontSize=9.5, leading=14, textColor=INK,
                           backColor=colors.HexColor("#E8F6F1"), borderPadding=8,
                           leftIndent=8, rightIndent=8, spaceBefore=6, spaceAfter=10),
    "center": ParagraphStyle("center", fontName="Segoe", fontSize=10, alignment=TA_CENTER, textColor=MUTED),
}

story = []


def h1(t):
    story.append(Paragraph(t, S["h1"]))


def h2(t):
    story.append(Paragraph(t, S["h2"]))


def p(t):
    story.append(Paragraph(t, S["body"]))


def ul(items):
    for it in items:
        story.append(Paragraph(it, S["bullet"], bulletText="\u2022"))
    story.append(Spacer(1, 4))


def note(t):
    story.append(Paragraph(t, S["note"]))


def code(t):
    story.append(Preformatted(t.strip("\n"), S["code"]))


def table(rows, widths):
    data = [[Paragraph(c, S["cellh"]) for c in rows[0]]]
    data += [[Paragraph(c, S["cell"]) for c in r] for r in rows[1:]]
    t = Table(data, colWidths=[w * mm for w in widths], repeatRows=1)
    t.setStyle(TableStyle([
        ("BACKGROUND", (0, 0), (-1, 0), INK),
        ("ROWBACKGROUNDS", (0, 1), (-1, -1), [colors.white, SOFT]),
        ("GRID", (0, 0), (-1, -1), 0.4, LINE),
        ("VALIGN", (0, 0), (-1, -1), "TOP"),
        ("TOPPADDING", (0, 0), (-1, -1), 4),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 4),
    ]))
    story.append(t)
    story.append(Spacer(1, 8))


# ---------------------------------------------------------------- capa
story.append(Spacer(1, 60 * mm))
story.append(Paragraph("Orquestra", S["title"]))
story.append(Spacer(1, 4 * mm))
story.append(Paragraph("Orquestrador desktop de agentes de IA multi-LLM", S["subtitle"]))
story.append(Paragraph("Análise completa, arquitetura e planejamento de implementação", S["subtitle"]))
story.append(Spacer(1, 18 * mm))
story.append(Paragraph("Stack: Electron + React + Mantine UI (atomic design) | Núcleo em Rust (hexagonal)", S["body"]))
story.append(Paragraph("Versão do documento: 1.4 - 10/12/2026", S["body"]))
story.append(Paragraph("Documento vivo: a fonte é <font face='Consolas'>docs/gerar_analise.py</font>. "
                       "Consulte-o antes de cada fase e atualize-o ao mudar decisões.", S["body"]))
story.append(PageBreak())

# ---------------------------------------------------------------- sumario
h1("Sumário")
for i, t in enumerate([
    "Visão geral e objetivos", "Requisitos funcionais e não funcionais", "Referências de produto",
    "Arquitetura geral e comunicação Electron - Rust", "Frontend: Electron, React, Mantine e atomic design",
    "Backend: núcleo Rust em arquitetura hexagonal", "Provedores de LLM suportados", "Modelo de orquestração de agentes",
    "MCP: GitLab, YouTrack e outros", "Git, SSH e GPG", "Persistência, segredos e segurança",
    "Temas visuais", "Protocolo JSON-RPC (contrato v0)", "Empacotamento e distribuição",
    "Riscos e mitigações", "Roadmap por fases", "Plano detalhado da Fase 0 (hoje)",
    "Convenções de código e decisões registradas"], 1):
    story.append(Paragraph(f"{i}. {t}", S["body"]))
story.append(PageBreak())

# ---------------------------------------------------------------- 1
h1("1. Visão geral e objetivos")
p("O <b>Orquestra</b> é um aplicativo desktop que coordena múltiplos agentes de IA, cada um apoiado por um "
  "provedor de LLM diferente (Claude e GPT/Codex). A experiência principal é "
  "uma interface de conversa no estilo ChatGPT, ampliada com recursos de orquestração: agentes com papéis, "
  "delegação de tarefas entre agentes, ferramentas via MCP (GitLab, YouTrack) e acesso ao repositório git do "
  "usuário com suas chaves SSH/GPG.")
h2("Objetivos do produto")
ul([
    "Uma única interface para conversar com qualquer LLM principal, trocando de modelo por conversa.",
    "Orquestrar vários agentes em paralelo ou em cadeia (planejador, executor, revisor), com visibilidade do que cada um faz.",
    "Integração nativa com o fluxo de trabalho de desenvolvimento: GitLab (MR, pipelines), YouTrack (tarefas) e git local.",
    "Credenciais sempre locais: tokens das integrações no cofre do sistema operacional e login dos LLMs nas próprias CLIs; nada exposto ao renderer.",
    "Base de código preparada para manutenção: frontend em atomic design e núcleo em portas e adaptadores.",
])
h2("Objetivo imediato (Fase 0)")
note("Ter um <b>executável Windows</b> que abre a interface inicial: barra lateral estilo ChatGPT, seletor de "
     "agente/modelo, área de conversa, compositor de mensagens, modal de configurações e troca de temas "
     "(1 claro + 7 escuros), já conversando com o núcleo Rust via JSON-RPC (com um provedor de demonstração "
     "que transmite respostas em streaming).")

# ---------------------------------------------------------------- 2
h1("2. Requisitos")
h2("2.1 Funcionais")
table([
    ["ID", "Requisito", "Fase"],
    ["RF01", "Conversas em formato chat com streaming de tokens, markdown e blocos de código.", "0-1"],
    ["RF02", "Seleção de provedor/modelo por conversa e por agente.", "0-1"],
    ["RF03", "Conexão dos LLMs pelas CLIs oficiais com a assinatura do usuário (Claude Code e Codex): entrar no navegador, cancelar, testar conexão.", "1"],
    ["RF04", "Histórico de conversas persistido, busca e agrupamento por data.", "2"],
    ["RF05", "Perfis de agentes: nome, papel (system prompt), LLMs com esforço e instruções adicionais; todo agente usa qualquer ferramenta.", "4"],
    ["RF06", "Orquestração: fila de agentes com aprovação do plano, voltas ao Desenvolvedor e painel de juízes; delegação por ferramenta depois.", "4"],
    ["RF07", "Ferramentas MCP do GitLab e do YouTrack para todos os agentes, servidas pelo núcleo às CLIs; servidores MCP personalizados (stdio e HTTP) depois da Fase 7.", "3"],
    ["RF08", "Aprovação no chat antes de ferramentas que alteram algo, conforme o modo de permissão da conversa.", "3"],
    ["RF09", "Agentes trabalham no repositório numa cópia isolada por execução: ler e editar arquivos, rodar testes e comandos, com o modo de permissão da conversa.", "5"],
    ["RF10", "Operações git (status, diff, branch, commit assinado GPG, push via SSH), com aprovação na tela.", "5"],
    ["RF11", "Temas: 1 claro e diversos escuros conhecidos, troca instantânea e persistida.", "0"],
    ["RF12", "Modal de configurações (geral, agentes, aparência, provedores, MCP, git, sobre).", "0-2"],
    ["RF13", "Painel Acompanhar execuções: as conversas de fila com a situação, os agentes e os números de cada uma, filtradas por situação.", "7"],
], [16, 140, 18])
h2("2.2 Não funcionais")
ul([
    "<b>Desempenho:</b> primeira janela em menos de 2s; streaming sem travar a UI; núcleo Rust com baixo consumo de memória.",
    "<b>Segurança:</b> contextIsolation, sandbox e sem nodeIntegration no renderer; segredos apenas no processo Rust e nas CLIs.",
    "<b>Portabilidade:</b> Windows primeiro; macOS e Linux sem mudanças de arquitetura.",
    "<b>Manutenibilidade:</b> fronteiras claras (portas) para trocar provedores, armazenamento ou até a linguagem do núcleo.",
    "<b>Observabilidade:</b> logs do núcleo em stderr, coletados pelo processo principal do Electron e gravados em arquivo.",
    "<b>Retrocompatibilidade:</b> contrato JSON-RPC versionado; chaves persistidas (ids de provedor, tema, enums) nunca renomeadas.",
])

# ---------------------------------------------------------------- 3
h1("3. Referências de produto")
h2("Maestri (inspiração de orquestração)")
p("O Maestri trabalha com um canvas onde agentes (terminais de CLIs como Claude Code e Codex) são posicionados, "
  "conectados entre si e com notas, permitindo que um agente envie mensagens a outro. O Orquestra adota a ideia "
  "central - agentes com papéis que se comunicam - mas parte de uma interface de chat e evolui para uma visão de "
  "orquestração (grafo de agentes) na Fase 4. Não copiamos nome, marca nem visual do produto.")
h2("ChatGPT (inspiração de interface)")
ul([
    "Barra lateral à esquerda, recolhível: <i>Chat livre</i>, busca, <i>Filas de orquestração</i> (clicar numa fila abre um chat com ela), histórico agrupado por data, usuário no rodapé.",
    "Cabeçalho mínimo com seletor de modelo à esquerda e ações à direita.",
    "Estado vazio centralizado (\"Por onde começamos?\") com o compositor no meio da tela.",
    "Mensagens do usuário em balão à direita; respostas do assistente em texto corrido com ações (copiar, refazer).",
    "Compositor arredondado, com botão de anexos/ferramentas e botão circular de envio/parada.",
])

# ---------------------------------------------------------------- 4
h1("4. Arquitetura geral")
p("O aplicativo tem três processos: o <b>main</b> do Electron (janela, ciclo de vida, ponte IPC), o "
  "<b>renderer</b> React (apenas UI) e o <b>orquestra-core</b>, um binário Rust executado como processo filho "
  "(sidecar). O renderer nunca fala diretamente com o núcleo: ele chama a API exposta pelo preload, o main "
  "repassa via stdio e devolve respostas e eventos.")
code("""
 +-----------------------------+      IPC (contextBridge)      +----------------------------+
 |  Renderer (React + Mantine) | <---------------------------> |  Electron main (Node)      |
 |  atoms/molecules/organisms  |   invoke(method, params)      |  CoreProcess: spawn, fila  |
 |  Zustand stores             |   onEvent(cb)                 |  de requisições, logs      |
 +-----------------------------+                               +-------------+--------------+
                                                                             | stdin/stdout
                                                                             | JSON-RPC 2.0 (NDJSON)
                                                               +-------------v--------------+
                                                               |  orquestra-core (Rust)     |
                                                               |  inbound: jsonrpc stdio    |
                                                               |  application: casos de uso |
                                                               |  domain: entidades, regras |
                                                               |  outbound: CLIs dos LLMs,  |
                                                               |  MCP, git, sqlite, keyring |
                                                               +----------------------------+
""")
h2("Por que sidecar com JSON-RPC via stdio")
table([
    ["Alternativa", "Prós", "Contras", "Decisão"],
    ["Sidecar + JSON-RPC stdio", "Sem porta aberta; contrato agnóstico de linguagem; núcleo testável isolado; crash do núcleo não derruba a UI.",
     "Serialização JSON; precisa gerenciar ciclo de vida do processo.", "<b>Escolhida</b>"],
    ["Addon nativo (napi-rs)", "Chamada direta, sem serialização.", "Acopla ao ABI do Node/Electron; crash derruba o main; troca de linguagem difícil.", "Descartada"],
    ["Servidor HTTP/WebSocket local", "Ferramentas de depuração prontas.", "Porta exposta exige autenticação local; mais superfície de ataque.", "Descartada (pode servir a MCP HTTP)"],
    ["Tauri em vez de Electron", "Binário menor, Rust nativo.", "Usuário pediu Electron; WebView varia por SO.", "Fora do escopo"],
], [34, 52, 58, 30])
note("O protocolo JSON-RPC é a <b>fronteira de troca de linguagem</b>: qualquer núcleo (Rust, Go, Python) que "
     "implemente os mesmos métodos e eventos substitui o atual sem tocar no frontend.")

# ---------------------------------------------------------------- 5
h1("5. Frontend")
h2("5.1 Stack")
table([
    ["Item", "Escolha", "Motivo"],
    ["Shell desktop", "Electron 33", "Requisito; Chromium atual; ecossistema maduro."],
    ["Bundler", "Vite 5 (renderer) + esbuild (main/preload)", "Rápido; compatível com Node 18 instalado."],
    ["UI", "React 18 + Mantine 7 + @tabler/icons-react", "Requisito; Mantine tem tema por CSS variables e componentes completos."],
    ["Estado", "Zustand", "Simples, sem boilerplate, ótimo para eventos de streaming."],
    ["Markdown", "react-markdown + remark-gfm", "Respostas de LLM em markdown com tabelas e código."],
    ["Linguagem", "TypeScript (strict)", "Contrato tipado com o núcleo."],
], [30, 62, 82])
h2("5.2 Atomic design")
code("""
desktop/
  electron/            main.ts (janela, CoreProcess), preload.ts (contextBridge)
  src/
    components/
      atoms/           Logo, ProviderIcon, AgentIcon, StatusDot, EffortName, ThemeSwatch,
                       ControlButton, TooltipIconButton
      molecules/       ChatListItem, QueueListItem, ModelSelector, ModelCascade,
                       PermissionModeMenu, QueueModelsSummary, QueueRail, RunActionStrip, ContextRing,
                       ProviderAccountCard, ConnectionCheckAlert, MarkdownContent, rich/
      organisms/       Sidebar, ChatHeader, MessageList, MessageItem, Composer,
                       SettingsModal, AgentEditorModal, QueueEditorModal, GitProfileForm,
                       ProviderConnections, IntegrationConnections, ConversationSearchModal
      templates/       AppLayout (sidebar + área principal)
      pages/           ChatPage, SetupPage (configuração inicial)
    core/              coreClient.ts (invoke/onEvent tipados), types.ts (contrato)
    config/            chatSettings, providerAccountGuides, richBlocks, agentAppearance
    hooks/             useCoreConnection, useSubmission, useAttachmentDraft, useFileDrop
    stores/            useChatStore, useCoreStore, useSettingsStore, useSetupStore,
                       useAgentsMdStore, useUiStore
    theme/             themes.ts (catálogo), buildTheme.ts (Mantine + CSS vars)
""")
ul([
    "<b>Atoms</b> não conhecem stores nem o núcleo; recebem tudo por props.",
    "<b>Molecules</b> combinam atoms; leem dados globais só quando o componente precisa deles para se desenhar (ex.: a escala de esforço).",
    "<b>Organisms</b> podem ler stores (Zustand) e disparar ações.",
    "<b>Templates</b> definem layout; <b>pages</b> compõem organisms e conectam ao roteamento.",
    "Toda chamada ao núcleo passa por <font face='Consolas'>core/coreClient.ts</font> (fonte única).",
])

# ---------------------------------------------------------------- 6
h1("6. Backend: núcleo Rust (hexagonal pragmático)")
p("Um único crate <font face='Consolas'>orquestra-core</font> organizado em módulos. A regra é simples: "
  "<b>domain</b> não depende de nada; <b>application</b> depende de domain e define as <b>portas</b> (traits); "
  "<b>adapters</b> implementam as portas; <b>main.rs</b> é a raiz de composição. Quando o projeto crescer, "
  "os módulos podem virar crates de um workspace sem mudar o código.")
code("""
core/src/
  main.rs                     composição: cria adaptadores, injeta nos serviços, inicia o servidor
  domain/
    conversation.rs           Conversation, Message, Role
    provider.rs               ProviderInfo, ModelInfo (contexto e níveis de esforço), ProviderStatus
    effort.rs                 Effort (nível aberto, nome da CLI), EffortScale, PermissionMode
    agent.rs                  AgentProfile, AgentRole (papel e etapa), ModelRef
    queue.rs                  OrchestrationQueue, regra de ordem das etapas
    orchestration.rs          Run (execução da fila), StepKind, Verdict
    tools.rs                  ToolAccess (leitura/escrita) e a decisão de cada modo de permissão
    mcp_server.rs             servidor MCP personalizado: validação do cadastro, prefixo, leitura do bloco mcpServers
    attachment.rs, agents_md.rs, setup.rs (etapas obrigatórias e validações)
  application/
    ports.rs                  LlmProvider, ToolSource, ConversationRepository, AttachmentStore... (traits)
    tool_hub.rs               central de ferramentas: sessão por resposta, regra de aprovação, repasse às fontes
    mcp_server_service.rs     servidores MCP personalizados: cadastro, segredos, conexão e acesso de cada ferramenta
    chat_service.rs           enviar mensagem, streaming, cancelamento
    chat_service/orchestration.rs  motor da fila (plano, voltas, bloqueios, painel de juízes)
    orchestration_prompt.rs   instruções de cada etapa e histórico do ponto de vista do agente
    catalog_service.rs        provedores, modelos e escala de esforço
    agent_service.rs          agentes padrão + personalizados
    setup_service.rs          configuração inicial: Git -> pastas (opcional) -> GitLab e YouTrack -> LLM
    provider_connection.rs, conversation_title.rs, system_prompt.rs, response_format.rs, ...
  adapters/
    inbound/jsonrpc.rs        servidor JSON-RPC 2.0 em stdin/stdout
    inbound/mcp_http.rs       servidor MCP local (HTTP em 127.0.0.1) que as CLIs recebem a cada resposta
    outbound/providers/       cli.rs (base comum das CLIs), claude_code.rs, codex.rs, demo.rs
    outbound/child_processes.rs  Job Object: as CLIs terminam junto com o núcleo
    outbound/storage/         sqlite_conversations.rs (histórico e anexos), json_* (setup, agentes, AGENTS.md)
    outbound/secrets.rs       cofre do SO via keyring (tokens do GitLab e do YouTrack)
    outbound/git_cli.rs       git, ssh e gpg da máquina (detecção e teste SSH)
    outbound/credential_verifier.rs  validação dos tokens do GitLab e do YouTrack (reqwest)
    outbound/tools/           gitlab.rs (REST v4, ferramentas nativas), youtrack.rs (cliente do MCP do YouTrack),
                              mcp_protocol.rs (respostas JSON e SSE), mcp_servers/ (cliente stdio e HTTP dos personalizados)
""")
h2("Crates")
table([
    ["Crate", "Uso", "Fase"],
    ["tokio, serde, serde_json, async-trait, uuid, chrono", "Base assíncrona, processos das CLIs, serialização, ids, erros", "0"],
    ["reqwest (TLS nativo do Windows)", "Validação dos tokens do GitLab e do YouTrack na configuração inicial", "Config. inicial"],
    ["keyring", "Tokens das integrações no Windows Credential Manager", "Config. inicial"],
    ["rusqlite (bundled, com FTS5)", "Histórico de conversas, anexos e execuções da fila", "2"],
    ["base64", "Anexos (imagens e PDF) no pedido às CLIs", "2"],
    ["windows-sys", "Job Object que encerra as CLIs junto com o núcleo", "4"],
    ["hyper, hyper-util, http-body-util", "Servidor MCP local das ferramentas (o hyper já vinha com o reqwest)", "3"],
], [70, 82, 22])
note("Os logs do núcleo vão para stderr com eprintln (o crate tracing, previsto no início, não foi necessário). "
     "O HTTP e o SSE dos provedores saíram com a troca para as CLIs.")

# ---------------------------------------------------------------- 7
h1("7. Provedores de LLM")
table([
    ["Provedor", "Como o Orquestra usa (desde 10/12)", "Conta", "Observações"],
    ["Claude (Anthropic)", "CLI do Claude Code: claude -p em stream-json, isolado (--safe-mode, sem ferramentas, sem sessão).", "Assinatura do claude.ai (Pro/Max)", "Streaming por trecho; imagem e PDF."],
    ["GPT / Codex (OpenAI)", "CLI do Codex: codex exec --json, numa pasta própria do Orquestra (CODEX_HOME).", "Conta do ChatGPT, login próprio do Orquestra", "Resposta por mensagem inteira; imagem sim, PDF não."],
], [28, 62, 38, 46])
p("Todos implementam a porta <font face='Consolas'>LlmProvider</font>: <font face='Consolas'>info()</font>, "
  "<font face='Consolas'>refresh()</font> (conta e modelos), <font face='Consolas'>sign_in()</font> (login no navegador, "
  "cancelável) e <font face='Consolas'>stream_chat(request, sink, cancel)</font>. As duas CLIs compartilham a base "
  "<font face='Consolas'>cli.rs</font>: achar o executável (PATH e locais dos instaladores), rodar o processo numa pasta "
  "neutra com o pedido pelo stdin e encerrá-lo na hora ao cancelar.")
note("Sem chave de API e sem créditos à parte: o uso conta na assinatura. A lista de modelos do Claude é fixa (a CLI não "
     "lista modelos) e os níveis de esforço vêm do claude --help; a lista do Codex vem de codex debug models (modelos "
     "visíveis, janela de contexto e níveis de raciocínio). As duas são lidas na abertura e a cada Testar conexão, avisando "
     "a interface por catalog.updated.")

# ---------------------------------------------------------------- 8
h1("8. Modelo de orquestração")
p("A orquestração é construída sobre três conceitos de domínio:")
ul([
    "<b>Agente</b>: perfil com nome, papel (system prompt), provedor/modelo, ferramentas MCP permitidas e política de aprovação.",
    "<b>Sessão de orquestração</b>: conjunto de agentes ativos sobre um objetivo, com um quadro compartilhado (notas/artefatos).",
    "<b>Mensagem entre agentes</b>: delegação (tarefa), resposta (resultado) ou nota; tudo vira evento visível na UI.",
])
h2("Padrões suportados")
table([
    ["Padrão", "Como funciona", "Uso típico"],
    ["Pipeline (feito, Fase 4)", "A fila: Planejador, Desenvolvedor, Testador e Revisor em sequência, com aprovação do plano e voltas ao Desenvolvedor.", "Planejar e implementar uma feature."],
    ["Paralelo + consolidação (feito, Fase 4)", "O Revisor é um painel: vários LLMs avaliam em paralelo, debatem uma rodada e a maioria decide.", "Veredito de revisão."],
    ["Supervisor (depois da Fase 3)", "Agente líder decompõe o objetivo e chama agentes via ferramenta interna delegate(agent, tarefa).", "Tarefas que não cabem numa fila fixa."],
], [30, 94, 50])
p("A delegação é exposta aos modelos como uma ferramenta interna (mesmo mecanismo das ferramentas MCP), o que "
  "mantém um único fluxo de execução de ferramentas, com limite de profundidade e cancelamento por execução. "
  "Sem teto de gasto de tokens: o uso conta na assinatura e o custo se controla pelo esforço de cada agente.")

# ---------------------------------------------------------------- 9
h1("9. MCP: GitLab, YouTrack e outros")
p("O núcleo é a <b>central de MCP</b>. Ele sobe um servidor MCP local (HTTP em 127.0.0.1, porta livre) e o entrega às "
  "duas CLIs a cada resposta, com um token que vale só enquanto a resposta dura e liga as chamadas à conversa. O Claude Code "
  "recebe o servidor por <font face='Consolas'>--mcp-config</font> (com <font face='Consolas'>--strict-mcp-config</font> e "
  "as ferramentas já liberadas por <font face='Consolas'>--allowedTools mcp__orquestra</font>); o Codex, por "
  "<font face='Consolas'>-c mcp_servers.orquestra.*</font> com aprovação automática. O token vai pelo ambiente, nunca pela "
  "linha de comando. A aprovação do usuário acontece dentro do servidor, igual para as duas CLIs.")
table([
    ["Integração", "Como o núcleo fala com ela", "Ferramentas"],
    ["GitLab 14.9", "Sem servidor MCP na versão da empresa: 8 ferramentas nativas sobre a API REST v4, com o token do cofre.", "Buscar projetos, listar e detalhar MRs, diff, comentários, pipelines, arquivo do repositório; comentar em MR (escrita)."],
    ["YouTrack 2026.1", "Cliente do servidor MCP embutido (<font face='Consolas'>/mcp</font>), repassado às CLIs com os schemas originais.", "As 23 do YouTrack: 13 de consulta e 10 de escrita (criar, alterar, comentar, apontar horas...)."],
    ["Personalizados", "Cliente MCP do núcleo: stdio (processo próprio, aberto e mantido vivo) ou HTTP streamable com cabeçalhos; cadastro em mcp-servers.json e segredos no cofre.", "As do servidor, como {prefixo}_{ferramenta}: só leitura (readOnlyHint) roda direto; o resto segue o modo como comando; o usuário troca cada uma."],
], [26, 74, 74])
table([
    ["Modo da conversa", "Consultas", "Editar arquivos", "Comandos, commit e push", "Publicar no GitLab/YouTrack"],
    ["Perguntar sempre", "Direto", "Pede aprovação", "Pede aprovação", "Pede aprovação"],
    ["Aceitar edições", "Direto", "Direto", "Pede aprovação", "Pede aprovação"],
    ["Só planejar", "Direto", "Recusado", "Recusado", "Recusado"],
    ["Ignorar permissões", "Direto", "Direto", "Direto", "Pede aprovação"],
], [34, 22, 36, 44, 38])
note("Regra combinada com o usuário em 10/12 (PermissionMode::decide). Publicar no GitLab ou no YouTrack é o que outras "
     "pessoas veem, por isso nunca roda sem aprovação; o push fica com o que é local, a pedido do usuário. O modo padrão "
     "das conversas novas continua Ignorar permissões.")
ul([
    "O YouTrack não marca quais ferramentas só consultam: a lista de leituras fica no adaptador, e uma ferramenta nova conta "
    "como escrita até ser classificada.",
    "Cada chamada aparece na resposta do agente (consultando, concluída, falhou, negada) pelo evento "
    "<font face='Consolas'>tool.activity</font>. Desde 13/12 a última situação de cada chamada fica no histórico (tabela "
    "<font face='Consolas'>tool_calls</font>) e volta ao reabrir a conversa.",
    "O servidor recusa pedidos sem token vivo e pedidos de páginas da web (cabeçalho Origin).",
    "Arquivos e terminal (Fase 5, etapa 1): as ferramentas próprias das CLIs passam pela mesma regra. O núcleo roda como hook "
    "das duas (<font face='Consolas'>orquestra-core hook &lt;url&gt;</font>, nos eventos PreToolUse, PostToolUse e "
    "PostToolUseFailure) e responde em <font face='Consolas'>/hook</font> do servidor local. Um comando só é consulta quando "
    "todos os programas encadeados só leem (lista fechada: ls, cat, rg, git status/diff/log...) e não há redirecionamento "
    "nem comando embutido; na dúvida é comando. O cartão de aprovação mostra o comando inteiro ou o diff da edição. Sem "
    "resposta do núcleo, o hook recusa; a aprovação vence antes do limite do hook, para nunca deixar a ação seguir por "
    "tempo esgotado.",
    "Na aba Integrações MCP das Configurações, o cartão de cada integração (o mesmo que troca a credencial) lista as "
    "ferramentas dela, recolhidas por padrão, com o selo Leitura ou Escrita.",
])

# ---------------------------------------------------------------- 10
h1("10. Git, SSH e GPG")
p("Decisão: usar o <b>git CLI instalado</b> (processo filho) em vez de uma biblioteca (libgit2), com um "
  "<b>perfil git próprio do Orquestra</b>, definido na configuração inicial e aplicado só nos comandos dos agentes "
  "(<font face='Consolas'>-c user.name/user.email/user.signingkey/commit.gpgsign</font> e "
  "<font face='Consolas'>GIT_SSH_COMMAND</font> com a chave escolhida). O <font face='Consolas'>~/.gitconfig</font> "
  "é lido apenas como sugestão e nunca alterado.")
ul([
    "O Orquestra <b>não lê nem armazena chaves privadas</b>: lista só os arquivos .pub de ~/.ssh e confere que a privada existe.",
    "SSH obrigatório: o perfil só é salvo depois de <font face='Consolas'>ssh -T git@host</font> responder \"Welcome to GitLab\" com a chave escolhida (IdentitiesOnly, BatchMode).",
    "GPG opcional, com aviso: sem assinatura os commits não têm o selo Verified e podem ser recusados por projetos que exigem assinatura. O gpg é procurado na configuração do git, no PATH e no embutido do Git for Windows.",
    "Fase 5: os agentes trabalham numa cópia isolada do repositório para cada execução da fila (git worktree), com as "
    "ferramentas de arquivo e terminal das próprias CLIs e a aprovação na tela. O perfil git chega aos comandos dos agentes "
    "pelo ambiente do processo (<font face='Consolas'>GIT_CONFIG_COUNT/KEY/VALUE</font>, que valem por cima dos arquivos de "
    "configuração, e <font face='Consolas'>GIT_SSH_COMMAND</font> com o OpenSSH do Windows, a chave do perfil e BatchMode), "
    "com <font face='Consolas'>core.longpaths</font> ligado.",
    "Repositórios: o usuário indica pastas raiz (aba Repositórios); o núcleo acha os repositórios dentro delas (até 4 níveis, "
    "sem descer em pastas ocultas, node_modules, target, dist...) e liga cada um ao projeto do GitLab pelo remote origin "
    "(SSH ou HTTPS). A cópia isolada fica em <font face='Consolas'>.orquestra/&lt;repositório&gt;-&lt;execução&gt;</font>, ao "
    "lado do repositório: numa pasta mais funda, projetos com caminhos longos passam do limite de 260 caracteres do Windows. "
    "Branch existente é usada (local ou do remote); branch nova parte da principal do remote, depois de um fetch. No fim, a "
    "cópia sai e a branch fica; com alterações sem commit, a cópia é mantida.",
    "Repositórios da tarefa (etapa 3): o Planejador recebe a lista dos projetos com pasta local e declara no plano um bloco "
    "<font face='Consolas'>repositories</font> (JSON com projeto, branch e base opcional); uma tarefa pode ter vários "
    "projetos. O núcleo lê o último bloco ao fim do plano e localiza cada projeto: pasta local, clone na primeira pasta raiz "
    "ou aviso de que falta uma pasta raiz (a aprovação é recusada). O cartão do plano deixa trocar a branch e a base; trocar "
    "de projeto é um ajuste pedido ao Planejador. A aprovação valida os nomes de branch pelas regras do git, clona o que "
    "falta (SSH do perfil) e as cópias abrem antes do primeiro agente depois do plano. O primeiro projeto é a pasta de "
    "trabalho do agente e os outros entram como pastas extras (--add-dir no Claude Code). Uma nova mensagem na mesma "
    "conversa herda projetos e branches e reaproveita a cópia mantida, achada pelo <font face='Consolas'>git worktree list</font>.",
    "Entrega (etapa 4): com a execução aprovada (ou concluída) e repositórios, o botão Entregar abre uma execução de entrega "
    "(tipo <font face='Consolas'>delivery</font>, gravado na coluna <font face='Consolas'>kind</font> da migração 0006) só "
    "com o Desenvolvedor, nas mesmas cópias e branches. Ele confere o diff, faz o commit, o push (nunca forçado) "
    "e abre o MR com a ferramenta create_merge_request do GitLab: rascunho (prefixo Draft:), atribuído ao usuário do token e "
    "sem duplicar o MR aberto da branch; com vários repositórios, completa os links com update_merge_request. As duas "
    "ferramentas publicam e pedem aprovação. Commit, título e descrição do MR seguem o padrão do AGENTS.md; sem padrão lá, "
    "o commit segue o histórico do repositório (git log). Uma entrega que falhou ou foi cancelada pode ser repetida.",
    "Aba MRs: o núcleo procura os MRs (abertos ou mergeados) que saem das branches da conversa e, por MR, as threads "
    "resolvíveis não resolvidas (o tipo vem do começo do primeiro comentário, como o bot de review escreve), as 3 últimas "
    "pipelines com os jobs e o snapshot (job chamado snapshot). A versão vem do artefato snapshot.env; como ele é um "
    "relatório dotenv, que a API não deixa baixar, ela sai do log do job (a última versão X.Y.Z-SNAPSHOT.N), guardada por "
    "job. Rodar a pipeline dispara o snapshot manual parado ou cria uma pipeline nova na branch, só para MRs da conversa.",
    "Passphrases ficam a cargo do ssh-agent/pinentry; nada é digitado ou guardado pelo app.",
])

# ---------------------------------------------------------------- 11
h1("11. Persistência, segredos e segurança")
table([
    ["Dado", "Onde", "Fase"],
    ["Conversas, mensagens, anexos e execuções da fila", "SQLite em %APPDATA%/Orquestra/orquestra.db", "2"],
    ["Agentes, filas e AGENTS.md", "agents.json e agents-md.json na pasta de dados do app", "4"],
    ["Tokens do GitLab e do YouTrack", "Cofre do SO via keyring (serviço Orquestra no Windows Credential Manager)", "Config. inicial"],
    ["Login dos LLMs", "Nas próprias CLIs: Claude Code com o login do claude.ai; Codex com um login só do Orquestra em %APPDATA%/Orquestra/codex (CODEX_HOME)", "1"],
    ["Perfil git, integrações e provedores validados (sem segredos)", "setup.json na pasta de dados do app (--data-dir)", "Config. inicial"],
    ["Preferências de UI (tema, largura e estado da barra lateral)", "localStorage do renderer (decidido em 10/12: ficam na tela; só a tela as usa e assim o tema aplica sem esperar o núcleo)", "0"],
    ["Logs", "%APPDATA%/Orquestra/logs", "1"],
], [60, 92, 22])
ul([
    "Renderer: <font face='Consolas'>contextIsolation: true</font>, <font face='Consolas'>sandbox: true</font>, "
    "<font face='Consolas'>nodeIntegration: false</font>, CSP restritiva, navegação externa bloqueada (links abrem no navegador do sistema).",
    "O preload expõe apenas <font face='Consolas'>invoke</font>, <font face='Consolas'>onEvent</font> e informações do app; nenhum acesso a fs ou processos.",
    "Segredos nunca trafegam para o renderer: a UI só envia o token para gravar e recebe \"configurado: sim/não\". O login dos LLMs acontece no navegador, pela CLI; o app nunca vê a senha nem o token da conta.",
])

# ---------------------------------------------------------------- 12
h1("12. Temas visuais")
p("Um tema claro e sete escuros. Cada tema define a paleta <font face='Consolas'>dark</font> do Mantine (10 tons), "
  "a cor primária e variáveis CSS de superfície (barra lateral, área principal, balão, compositor, bordas). "
  "O id do tema é persistido e <b>nunca renomeado</b>; apenas o rótulo pode mudar.")
table([
    ["Id", "Nome", "Esquema", "Base"],
    ["light", "Claro", "claro", "Branco neutro, destaque azul"],
    ["gpt-dark", "Grafite", "escuro", "Cinzas neutros estilo ChatGPT, destaque azul"],
    ["dracula", "Dracula", "escuro", "Roxo/rosa"],
    ["one-dark", "One Dark", "escuro", "Atom One Dark"],
    ["nord", "Nord", "escuro", "Azul ártico"],
    ["tokyo-night", "Tokyo Night", "escuro", "Azul noturno"],
    ["catppuccin-mocha", "Catppuccin Mocha", "escuro", "Pastel"],
    ["github-dark", "GitHub Dark", "escuro", "GitHub dimmed/dark"],
], [34, 40, 22, 78])

# ---------------------------------------------------------------- 13
h1("13. Protocolo JSON-RPC (contrato v0)")
p("Mensagens JSON-RPC 2.0, uma por linha (NDJSON), em UTF-8. Requisições têm <font face='Consolas'>id</font>; "
  "eventos do núcleo são notificações sem id. Logs vão para stderr, nunca para stdout.")
table([
    ["Método / evento", "Parâmetros", "Retorno / payload"],
    ["system.info", "-", "{ name, version, protocolVersion, core }"],
    ["providers.list", "-", "ProviderInfo[] (id, nome, situação da conta, modelos com contexto e níveis de esforço)"],
    ["providers.effortScale", "-", "EffortScaleLevel[] { key, description }: todos os níveis, do menor para o maior"],
    ["agents.list", "-", "AgentProfile[]: padrão e personalizados (appearance, role, models, stage)"],
    ["agents.create / agents.update", "{ name, description, systemPrompt, appearance: { glyph, color }, models } / { id, ... }", "AgentProfile[]"],
    ["agents.setModels", "{ id, models: [{ providerId, model, effort }] }", "AgentProfile[] (único jeito de alterar agente padrão)"],
    ["agents.delete", "{ id }", "AgentProfile[]"],
    ["queues.list", "-", "OrchestrationQueue[]: a padrão (travada) primeiro, depois as personalizadas"],
    ["queues.validateOrder", "{ agentIds }", "null, ou erro -32022 com a mensagem da regra (usado ao arrastar)"],
    ["queues.create / queues.update", "{ name, agentIds } / { id, name, agentIds }", "OrchestrationQueue[]"],
    ["queues.delete", "{ id }", "OrchestrationQueue[]"],
    ["agentsMd.get / setGlobal / setProvider", "- / { content } / { providerId, source: global|custom, content }", "AGENTS.md global e a escolha de cada provedor"],
    ["conversations.list", "{ limit?, after? }", "ConversationPage (paginada, das mais recentes)"],
    ["conversations.search", "{ query }", "ConversationSearchHit[] (busca FTS5)"],
    ["conversations.rename", "{ id, title }", "ConversationSummary (título manual)"],
    ["conversations.get", "{ id }", "Conversa com as últimas mensagens e a execução mais recente da fila (run)"],
    ["conversations.olderMessages", "{ conversationId, beforeMessageId, limit? }", "MessagePage (mensagens anteriores)"],
    ["conversations.delete", "{ id }", "{ ok }"],
    ["attachments.limits / add / get / discard", "- / { name, mediaType, data } / { id } / { id }", "Limites, anexo pendente, conteúdo, { ok }"],
    ["chat.send", "{ conversationId?, queueId?, providerId, model, content, attachmentIds, effort, permissionMode }", "{ conversationId, userMessageId, assistantMessageId } (assistantMessageId nulo no chat de fila)"],
    ["chat.cancel", "{ conversationId }", "{ ok }"],
    ["orchestration.approvePlan", "{ conversationId, repositories? }", "Run (a fila segue do agente depois do Planejador; repositories = branches escolhidas no cartão)"],
    ["orchestration.discardPlan", "{ conversationId }", "Run cancelada (a próxima mensagem começa outra execução)"],
    ["setup.status", "-", "SetupStatus { completed, currentStep, git, integrations, providers }"],
    ["setup.detectGit", "-", "GitEnvironment (versão do git, sugestões, chaves SSH .pub, gpg e chaves)"],
    ["setup.testSsh", "{ gitlabHost, sshPublicKeyPath }", "{ ok, message }"],
    ["setup.saveGitProfile", "{ userName, userEmail, gitlabHost, sshPublicKeyPath, signingKeyId? }", "SetupStatus"],
    ["setup.connectIntegration", "{ kind: gitlab|youtrack, baseUrl, token }", "SetupStatus"],
    ["setup.signInProvider", "{ providerId }", "{ ok, message, setup }, ou null se o login foi cancelado (abre o navegador)"],
    ["setup.cancelSignIn", "{ providerId }", "SetupStatus (encerra o login em andamento)"],
    ["setup.testProvider", "{ providerId }", "{ ok, message, setup } (confere a conta e faz um pedido curto ao modelo leve)"],
    ["evento chat.delta", "-", "{ conversationId, messageId, delta }"],
    ["evento chat.done", "-", "{ conversationId, messageId, finishReason: stop | cancelled | length, verdict?, contextTokens? }"],
    ["evento chat.error", "-", "{ conversationId, messageId, message }"],
    ["evento catalog.updated", "-", "ProviderInfo[] (conta verificada ou modelos lidos da CLI)"],
    ["evento conversation.updated", "-", "ConversationSummary"],
    ["evento message.created", "-", "{ conversationId, message } (resposta de um agente da fila, ou nota do painel)"],
    ["evento run.updated", "-", "{ conversationId, run } (status, próximo agente, voltas ao Desenvolvedor)"],
    ["tools.catalog", "-", "ToolGroup[]: ferramentas de cada integração, com acesso leitura ou escrita"],
    ["tools.resolveApproval", "{ callId, approved }", "{ ok } (falso se a chamada já não esperava)"],
    ["mcpServers.list / reconnect", "- / { id }", "McpServerView[] (status, erro, ferramentas com o acesso) / McpServerView"],
    ["mcpServers.save / remove", "{ draft } / { id }", "McpServerView já conectado / { ok }; segredo vazio = mantém o guardado"],
    ["mcpServers.setEnabled / setToolAccess", "{ id, enabled } / { id, tool, access: read|command }", "McpServerView"],
    ["mcpServers.parse", "{ text }", "McpServerDraft[] lidos do bloco mcpServers colado"],
    ["evento tool.activity", "-", "{ conversationId, messageId, callId, family, source (servidor personalizado), tool, access, status, arguments, detail }"],
], [42, 66, 66])
code("""
-> {"jsonrpc":"2.0","id":7,"method":"chat.send","params":{"queueId":null,"providerId":"demo","model":"demo-echo","content":"Olá"}}
<- {"jsonrpc":"2.0","id":7,"result":{"conversationId":"c1...","userMessageId":"m1...","assistantMessageId":"m2..."}}
<- {"jsonrpc":"2.0","method":"chat.delta","params":{"conversationId":"c1...","messageId":"m2...","delta":"Olá! "}}
<- {"jsonrpc":"2.0","method":"chat.done","params":{"conversationId":"c1...","messageId":"m2...","finishReason":"stop"}}
""")

# ---------------------------------------------------------------- 14
h1("14. Empacotamento e distribuição")
ul([
    "<b>Build do núcleo:</b> <font face='Consolas'>cargo build --release</font> gera <font face='Consolas'>orquestra-core.exe</font>.",
    "<b>Build da UI:</b> Vite gera <font face='Consolas'>dist/</font>; esbuild gera <font face='Consolas'>dist-electron/</font>.",
    "<b>Pacote:</b> electron-builder copia o núcleo para <font face='Consolas'>resources/core/</font> (extraResources) e gera o instalador NSIS por usuário (sem administrador, em português ou inglês, com atalhos na Área de Trabalho e no Menu Iniciar). <font face='Consolas'>npm run dist</font> gera e instala em silêncio.",
    "Em desenvolvimento, o main procura o núcleo em <font face='Consolas'>core/target/{release,debug}</font>.",
    "<b>Atualização automática:</b> electron-updater lê as Releases do repositório público no GitHub. Só vale no app instalado: confere ao abrir e a cada 4 horas, baixa em segundo plano e oferece reiniciar (ou instala ao fechar). O workflow Release publica o instalador a cada tag <font face='Consolas'>v*</font> igual à versão do <font face='Consolas'>package.json</font>.",
    "Fora do escopo por ora: assinatura de código e builds para macOS/Linux.",
])

# ---------------------------------------------------------------- 15
h1("15. Riscos e mitigações")
table([
    ["Risco", "Impacto", "Mitigação"],
    ["CLIs mudam o formato da saída ou as opções", "Médio", "Adaptadores isolados por porta e base comum; modelos e níveis de esforço lidos das próprias CLIs; aviso em português quando a CLI está desatualizada para o modelo."],
    ["Fornecedor muda a assinatura ou descontinua a CLI", "Médio", "Provedor removido sem quebrar dados: LLMs dele saem dos agentes e da configuração inicial ao carregar."],
    ["Login da CLI cai por fora do app", "Baixo", "Uma resposta que falha faz o núcleo conferir a conta de novo; Testar conexão mostra o que falta."],
    ["Servidores MCP de GitLab/YouTrack variam por versão", "Médio", "GitLab por REST v4 (estável); YouTrack pelo MCP dele, com ferramenta nova tratada como escrita até ser classificada."],
    ["Agentes executando ações destrutivas", "Alto", "Aprovação obrigatória, lista de permissões por agente, log de auditoria."],
    ["Consumo da assinatura em orquestração", "Médio", "Esforço por agente, no máximo 2 voltas ao Desenvolvedor e 2 bloqueios por execução, anel de contexto por agente na UI."],
    ["Node 18 local limita versões de ferramentas", "Baixo", "Fixar Vite 5/esbuild; recomendar Node 20+ LTS."],
    ["Encoding de arquivos", "Baixo", "UTF-8 sem BOM em todo o projeto; .editorconfig."],
], [56, 20, 98])

# ---------------------------------------------------------------- 16
h1("16. Roadmap por fases")
table([
    ["Fase", "Entrega", "Critério de pronto"],
    ["0 - Fundação (feita)", "Monorepo, núcleo Rust com JSON-RPC e provedor demo, UI estilo ChatGPT, temas, executável.", "Executável abre, conversa com streaming demo, temas trocam."],
    ["Configuração inicial (feita)", "Passo a passo: perfil git (SSH obrigatório, GPG opcional), pastas dos repositórios (opcional, dá para pular), GitLab e YouTrack, pelo menos um LLM; tokens no cofre e LLM pela CLI. Antecipa partes das Fases 2, 3 e 5.", "App só libera o chat com as três etapas validadas."],
    ["1 - Provedores reais (feita)", "Claude Code e Codex pelas CLIs oficiais, com a assinatura: streaming, cancelamento, entrar e testar conexão, modelos e esforços lidos das CLIs.", "Conversa real com cada provedor configurado."],
    ["2 - Persistência (feita)", "SQLite com histórico, busca, renomear, anexos e conversas longas; tokens das integrações no cofre.", "Reabrir o app mantém histórico."],
    ["3 - MCP (feita)", "Núcleo como central de MCP: servidor local entregue às duas CLIs, ferramentas nativas do GitLab e as do YouTrack, aprovação no chat conforme o modo de permissão, ferramentas na tela de integrações.", "Agente lista tarefas do YouTrack e MRs do GitLab."],
    ["4 - Orquestração (feita)", "Fila em sequência com aprovação do plano, voltas ao Desenvolvedor e painel de juízes com debate; progresso no chat. Delegação por ferramenta fica para depois da Fase 3; o painel Execuções, para depois das fases de ferramentas.", "Pedido passa pela fila com eventos visíveis e veredito do painel."],
    ["5 - Repositório e Git", "Os agentes trabalham numa cópia isolada (git worktree) da pasta local do projeto, que o Planejador descobre pela tarefa ou pelo pedido; arquivos, terminal e git pelas ferramentas das CLIs, aprovados pela mesma central do MCP (hook PreToolUse nas duas CLIs); commit assinado, push e MR com o perfil git do Orquestra; chamadas de ferramenta gravadas no histórico.", "Pedido na fila termina com o código alterado, testes rodados, commit, push e MR aprovados pela UI."],
    ["7 - Acabamento (concluída)", "Painel Acompanhar execuções, CI e testes E2E, instalador, atualização automática, atalhos e inglês.", "Primeira Release no GitHub."],
    ["Depois da 7 (feita)", "Servidores MCP personalizados: stdio e HTTP streamable com cabeçalhos, cadastro por formulário ou JSON colado, acesso de cada ferramenta ajustável. OAuth fica para depois.", "Agente usa a ferramenta de um servidor cadastrado, com a aprovação pelo modo."],
], [34, 86, 54])
note("Ordem de execução combinada: 1 → 2 → 4 → 3 → 5 → 7. A antiga Fase 6 (terminais embutidos com Claude Code e Codex) "
     "saiu em 10/12: desde a troca para as CLIs todo agente já roda nelas, e o que ela tinha de valor, agentes que alteram o "
     "código, passou para a Fase 5. O número 6 não é reaproveitado, para não confundir com registros antigos.")

# ---------------------------------------------------------------- 17
h1("17. Plano detalhado da Fase 0 (hoje)")
table([
    ["#", "Tarefa", "Resultado"],
    ["1", "Instalar toolchain Rust (rustup, MSVC).", "cargo disponível."],
    ["2", "Criar core/ com domain, application (portas), adapters (jsonrpc, demo, memória).", "Binário responde system.info e chat.send com streaming."],
    ["3", "Criar desktop/ com Electron + Vite + React + Mantine + Zustand.", "Janela abre com a UI."],
    ["4", "Implementar CoreProcess no main e coreClient no renderer.", "UI mostra status do núcleo e provedores."],
    ["5", "Implementar componentes atomic design estilo ChatGPT.", "Sidebar, cabeçalho, chat, compositor, estado vazio."],
    ["6", "Implementar catálogo de temas (1 claro + 7 escuros) e modal de configurações.", "Troca de tema instantânea e persistida."],
    ["7", "Empacotar com electron-builder incluindo o núcleo.", "Executável Windows."],
], [8, 100, 66])

# ---------------------------------------------------------------- 18
h1("18. Convenções e decisões registradas")
ul([
    "Arquivos em <b>UTF-8 sem BOM</b>; finais de linha LF no repositório.",
    "Ids persistidos (provedores, temas, papéis, métodos JSON-RPC) são contrato: mudar apenas rótulos.",
    "Uma fonte única por conceito: catálogo de temas em <font face='Consolas'>theme/themes.ts</font>, contrato em <font face='Consolas'>core/types.ts</font> espelhando <font face='Consolas'>domain/</font> do Rust.",
    "Regras de negócio no núcleo Rust (fonte da verdade); o renderer só apresenta.",
    "Nomes: classes/structs como substantivos, funções como verbos, booleanos com is/has/can.",
    "Ifs curtos em uma linha sem chaves no TypeScript, quando legível.",
    "Toda decisão arquitetural nova é registrada neste documento (seção 18) antes de ser implementada.",
])
h2("Decisões e constatações da Fase 0 (09/12/2026)")
ul([
    "<b>Caminhos longos no Windows:</b> o linker MSVC 2017 e o NSIS falham acima de 260 caracteres. O script "
    "<font face='Consolas'>scripts/build-core.mjs</font> usa <font face='Consolas'>~/.orquestra/cargo-target</font> "
    "quando o projeto está em pasta profunda. O executável portátil (NSIS) só funciona com o projeto em caminho curto "
    "(ex.: <font face='Consolas'>C:/dev/orquestra</font>); a pasta <font face='Consolas'>win-unpacked</font> funciona sempre.",
    "<b>Node 18 local:</b> versões fixadas (Vite 5, esbuild 0.24, Electron 33, Mantine 7.17). Recomendado migrar para Node 20+ LTS.",
    "<b>Barra de título:</b> <font face='Consolas'>titleBarStyle: hidden</font> + <font face='Consolas'>titleBarOverlay</font>, "
    "com as cores sincronizadas ao tema ativo.",
    "<b>Validação visual:</b> <font face='Consolas'>ORQUESTRA_CAPTURE_DIR</font> faz o app capturar telas "
    "(inicial, conversa, temas, seletor, configurações) e fechar - base para testes visuais futuros.",
    "<b>Uma resposta por conversa:</b> o núcleo reserva atomicamente a conversa durante o streaming (coberto por teste).",
    "<b>Lista de modelos</b> veio da API de cada provedor na Fase 1; desde 10/12 vem das CLIs (os padrões valem até a primeira leitura ou se ela falhar).",
    "<b>Família de cada modelo</b> é definida pelo núcleo (campos family e version do ModelInfo), com regra própria por provedor. "
    "Os seletores mostram provedor → família → modelo em cascata, e a aba Provedores mostra um resumo recolhível por família.",
    "<b>Demonstração</b> segue disponível no seletor de modelo, mas não aparece na aba Provedores: o núcleo informa <i>requiresAccount</i> e só provedores que exigem conta são configuráveis.",
    "<b>Provedores (09/12):</b> Gemini (Google) e Grok (xAI) removidos do escopo; ficam Claude e GPT/Codex. "
    "Provedores não têm descrição na UI nem no contrato (campo <font face='Consolas'>description</font> removido de ProviderInfo).",
    "<b>Logos:</b> marcas oficiais via LobeHub Icons (MIT, <font face='Consolas'>@lobehub/icons-static-svg</font>); "
    "Claude colorido, OpenAI monocromático seguindo a cor do texto do tema.",
    "<b>Configuração inicial obrigatória (09/12):</b> antes do primeiro uso, Git (perfil próprio, SSH obrigatório, GPG opcional com aviso), "
    "depois GitLab e YouTrack (ambos obrigatórios), depois pelo menos um LLM. O núcleo é a fonte da verdade da ordem "
    "(<font face='Consolas'>currentStep</font>) e só grava o que foi validado: SSH testado no GitLab, tokens em "
    "<font face='Consolas'>/api/v4/user</font> e <font face='Consolas'>/api/users/me</font>, e o LLM pela CLI (conta logada e um pedido curto ao modelo leve; até 10/12 era a chave na listagem de modelos). "
    "Configurações > Geral reabre o passo a passo; as abas Provedores, MCP, Git e Repositórios usam os mesmos componentes.",
    "<b>Agentes personalizados (09/12):</b> botão + em Agentes cria um agente com nome, descrição, instruções (system prompt), "
    "ícone e cor. O ícone é o robô com um selo (símbolo + cor); os padrões usam balão/azul, check/roxo, código/verde e lupa/âmbar. "
    "Símbolos e cores ficam em <font face='Consolas'>config/agentAppearance.ts</font>; as chaves dos símbolos são contrato persistido. "
    "A <b>posição na fila</b> é definida arrastando o agente na lista (mouse ou setas do teclado), é guardada pelo núcleo em "
    "<font face='Consolas'>agents.json</font> e define a ordem obrigatória de atuação nas orquestrações (Fase 4) e a ordem na barra lateral. "
    "Agentes padrão não podem ser editados nem excluídos.",
    "<b>Assistente fora da fila (09/12):</b> é o agente geral, responde qualquer coisa sem delegar e não participa das orquestrações "
    "(<i>isOrchestrated = false</i>). Todos os demais agentes, padrão ou personalizados, fazem parte da fila obrigatória: "
    "Planejador, Desenvolvedor e Revisor por padrão. Ordens gravadas antes desta decisão são limpas automaticamente.",
    "<b>Fase 1 - provedores reais (09/12):</b> Claude pela Messages API (HTTP puro, versão 2026-10-21, sem SDK oficial em Rust), "
    "GPT/Codex pela Responses API (store: false), os dois em streaming SSE com "
    "cancelamento imediato. A porta LlmProvider já trabalha com blocos (texto, chamada de ferramenta, resultado de ferramenta e "
    "estado interno do provedor, como o raciocínio assinado do Claude, devolvido intacto só ao mesmo provedor) e devolve o motivo "
    "de parada e o uso de tokens: MCP, git e orquestração plugam ferramentas sem refazer a porta. A chave é lida do cofre do Windows "
    "e fica só na memória do núcleo; o status do provedor (pronto / não conectado) vem do núcleo. Nos modelos que suportam, o Claude "
    "usa o fallback automático da API quando os classificadores recusam. O chat reenvia só o texto dos turnos anteriores (sem o "
    "raciocínio interno, o que a API aceita) e pula respostas que falharam. O chat ainda usa o modelo do seletor do topo; o LLM de cada agente passa a valer na Fase 4.",
    "<b>Respostas ricas e perguntas (09/12):</b> o modelo escreve texto numa sintaxe conhecida e o app desenha: Markdown (GFM), "
    "fórmulas (KaTeX), código destacado (Shiki, motor de regex em JavaScript), diagramas Mermaid (fluxograma, sequência, UML, "
    "estados, ER, Gantt), grafos Graphviz (wasm), gráficos ECharts a partir de JSON de opções e imagens por URL https ou base64. "
    "Um bloco question vira um formulário (escolha única, múltipla ou texto livre, com Outro opcional) cuja resposta segue como "
    "a próxima mensagem do usuário. A instrução de formatos é central no núcleo (response_format.rs) e vai a todo modelo junto com "
    "o papel do agente; o app tem o registro dos mesmos nomes de bloco (richBlocks.ts). Segurança: HTML do modelo não é "
    "interpretado, Mermaid no modo strict, SVG do Graphviz pelo DOMPurify sem links, tooltip do ECharts só em texto; a CSP "
    "ganhou wasm-unsafe-eval e imagens https. As bibliotecas carregam sob demanda, só quando a resposta usa o formato.",
    "<b>AGENTS.md (09/12):</b> na aba Provedores há um AGENTS.md global e, em cada provedor, a escolha entre usar o global ou um "
    "texto específico (o específico fica guardado ao voltar para o global). O núcleo é a fonte da regra: grava em agents-md.json "
    "(chaves de origem global/custom estáveis), limita cada texto a 64.000 caracteres e monta o prompt de sistema num ponto só "
    "(system_prompt.rs): papel do agente, depois o AGENTS.md do provedor da conversa, depois a instrução de formatos. O editor "
    "permite importar um arquivo .md e visualizar o Markdown antes de salvar.",
    "<b>Título das conversas (09/12):</b> o título começa provisório (primeira linha da primeira mensagem) e, a cada resposta "
    "completa, até 3 vezes, o núcleo pede em segundo plano ao modelo mais barato do provedor da conversa (Haiku, GPT mini/nano; "
    "na falta, o próprio modelo da conversa) um resumo de 3 a 6 palavras com as informações-chave. Se a conversa ainda não tem "
    "assunto (ex.: só um cumprimento), o modelo responde SEM_ASSUNTO e o provisório fica para a próxima tentativa. O pedido usa só "
    "o começo da conversa (teto de 6.000 caracteres), tem limite de 45 s e, em falha, nada muda; a interface recebe o novo título "
    "pelo evento conversation.updated. A origem do título (derived/generated) fica na conversa para a persistência da Fase 2.",
    "<b>Fase 2 - Histórico em SQLite (09/12):</b> as conversas ficam em orquestra.db na pasta de dados (rusqlite com SQLite "
    "embutido, modo WAL, chaves estrangeiras e migrações versionadas por PRAGMA user_version; uma versão antiga do app recusa "
    "abrir um banco mais novo). Tabelas conversations e messages com rowid estável (seq) e id UUID público; datas em "
    "microssegundos UTC. Gravação só do que mudou (upsert condicional), então uma resposta nova não regrava a conversa toda. "
    "Ao abrir, respostas que ficaram em andamento no último encerramento viram canceladas. A barra lateral carrega 50 conversas "
    "por vez (cursor por data e id) e busca a próxima página ao rolar até o fim. Busca FTS5 no título e nas mensagens "
    "(unicode61 sem acentos, prefixo em cada termo, todos obrigatórios; o texto digitado nunca chega cru ao FTS5), com o trecho "
    "da melhor mensagem e os termos destacados; abre por Buscar chats ou Ctrl+K. Renomear pelo menu da conversa ou duplo clique "
    "(até 80 caracteres): o título vira manual e a geração automática não o troca mais. O repositório em memória da Fase 0 saiu; "
    "os testes usam o mesmo SQLite em memória.",
    "<b>Fase 2 - Anexos e conversas longas (10/12):</b> o compositor aceita imagens (PNG, JPEG, GIF, WebP), PDF e arquivos "
    "de texto pelo menu +, colando (Ctrl+V de um print) ou arrastando sobre a janela. O tipo é reconhecido pelo conteúdo do "
    "arquivo, não pela extensão. Limites no núcleo: imagem 5 MB, PDF 20 MB, texto 512 KB, 10 arquivos e 30 MB por mensagem. "
    "O arquivo sobe ao núcleo assim que entra no compositor (fica pendente no banco, na tabela attachments da migração 0002) e "
    "passa a pertencer à mensagem na mesma transação que a grava; pendentes não enviados são apagados ao abrir o app e o "
    "anexo sai junto com a mensagem ou a conversa. O núcleo nunca lê caminhos indicados pela interface: recebe só o conteúdo "
    "que o usuário escolheu. Cada provedor recebe no formato da sua API (Anthropic: blocos image/document em base64; OpenAI: "
    "input_image/input_file). Texto vai como texto, com o nome do arquivo; se a conversa trocar "
    "para um provedor que não lê aquele tipo, o histórico manda um aviso no lugar do arquivo. Conversas abrem com as 40 "
    "mensagens mais recentes e as anteriores chegam por página ao rolar para cima, com a leitura parada no mesmo ponto. "
    "Teste real: o Claude Haiku leu a cor de uma imagem e um código escrito dentro de um PDF anexado.",
    "<b>Seletor completo do chat (10/12):</b> o topo mostra o título da conversa (<i>Sem título</i> enquanto o chat está vazio) e "
    "o seletor de LLM foi para baixo da caixa de mensagem, com três controles: <b>modelo e esforço</b> (baixo, médio, alto, extra "
    "alto e máximo; médio é o padrão e só aparecem os níveis que o modelo aceita), <b>modo de permissão</b> (perguntar sempre, "
    "aceitar edições, só planejar e ignorar permissões, o padrão; vale para todos os agentes do chat e passa a agir quando houver "
    "ferramentas) e um <b>anel de uso do contexto</b> com tooltip (tokens da última resposta sobre a janela do modelo). As "
    "sugestões do chat vazio saíram. O núcleo é a fonte da regra: guarda esforço, modo e contexto na conversa (migração 0003, "
    "conversas antigas ficam nos padrões), ajusta o esforço ao nível aceito mais próximo e o traduz para cada API (Anthropic: "
    "output_config.effort; OpenAI: reasoning.effort). A janela de contexto vem da API de modelos "
    "da Anthropic; para a OpenAI, que não informa, vale a página de cada modelo. Cada LLM de um agente "
    "ganhou o seu esforço (ex.: Desenvolvedor no Claude em médio, Testador no GPT em alto); agentes gravados antes ficam em médio.",
    "<b>Chat de fila e acabamento da janela (10/12):</b> no chat de fila o seletor de modelo sai: cada agente responde com o "
    "seu LLM e o seu esforço, e a barra mostra o resumo deles (com atalho para editar cada agente). O núcleo ignora o modelo da "
    "barra nesse chat e, se algum agente da fila não tem LLM, recusa com o aviso para defini-lo (a entrada do chat já fica "
    "travada, com o mesmo aviso), em vez de usar outro modelo sem avisar. O modo de permissão continua nos dois tipos de chat; o anel de contexto fica só no chat livre (na fila, cada "
    "agente tem o seu, no resumo dos LLMs). As cores do esforço esquentam com o custo (baixo e médio neutros, alto amarelo, extra alto "
    "laranja, máximo vermelho). O menu de modelos tem largura fixa, uma linha separa a faixa do título do resto (passando por baixo dos botões da janela) e a barra "
    "lateral se redimensiona pela borda, entre 220 e 420 px (duplo clique volta aos 264 px; a largura fica gravada).",
    "<b>Fase 4 - orquestração (10/12, regras decididas com o usuário):</b> cada pedido num chat de fila vira uma <b>execução</b> "
    "(tabela <font face='Consolas'>runs</font>, migração 0004, ordenada por <i>seq</i>), com a lista de agentes do momento, o próximo "
    "agente e as voltas ao Desenvolvedor. O <b>Planejador</b> responde e a execução para em <i>plano aguardando aprovação</i>: o botão "
    "<i>Aprovar plano</i> segue a fila; uma mensagem nesse estado é um ajuste e o Planejador refaz. O resto anda sozinho. O "
    "<b>Testador</b> e cada juiz terminam com <font face='Consolas'>VEREDITO: APROVADO|REPROVADO</font> (vale a última linha; sem "
    "ela conta como reprovado). O <b>Revisor</b> é um painel: os juízes avaliam em paralelo e, com dois ou mais, fazem uma rodada de "
    "<b>debate</b> vendo as avaliações dos outros e dão o voto final; a maioria decide e o empate reprova. Reprovação devolve ao "
    "Desenvolvedor até <b>3 vezes</b>; depois disso (ou sem Desenvolvedor na fila) a execução termina reprovada. Agentes personalizados "
    "contribuem na sua posição. Cada agente usa o seu LLM e esforço e lê o histórico do seu ponto de vista: as suas respostas como "
    "assistente, as dos outros como texto rotulado ([Desenvolvedor · Claude Opus 5.5]); a instrução da etapa vai no fim do prompt de "
    "sistema, na seção <i># Orquestração</i>. Cada mensagem guarda agente, execução, etapa, veredito e contexto ocupado; a tela mostra "
    "o autor de cada resposta, a barra de progresso da fila (quem atuou, quem está atuando, vereditos e \"volta X/3\") e um anel de "
    "contexto por agente. Nova mensagem depois do fim roda a fila de novo, com todo o histórico. Fechar o app cancela execuções "
    "rodando; o plano aguardando aprovação continua (e pode ser <i>descartado</i>, encerrando a execução como cancelada). Só o "
    "Planejador pergunta ao usuário (a resposta chega como ajuste e ele refaz o plano; aprovado sem resposta, vale a opção que ele "
    "recomendou); os demais agentes não perguntam, porque ninguém responde durante a execução: seguem o plano e registram a "
    "suposição. Na demonstração, \"reprove sempre\" na mensagem faz o Testador reprovar. <b>Teste real (10/12):</b> fila Padrão com "
    "Claude Sonnet 5.5 (esforço baixo) e juízes Sonnet 5.5 + Haiku 5.5: 82 s do pedido ao veredito, 7 chamadas, plano, código e "
    "testes corretos, debate com contestação entre juízes e vereditos lidos sem erro.",
    "<b>Provedores que saem do app (10/12):</b> o núcleo descarta, ao carregar, os LLMs gravados em agentes de provedores que "
    "não existem mais (o agente que ficar sem LLM pede outro e trava a fila com o aviso) e a credencial deles na configuração "
    "inicial (se era o único LLM, a configuração volta à etapa de provedores). Testes com LLM real usam sempre esforço baixo.",
    "<b>Revisão da Fase 4 (10/12):</b> a conversa fica reservada (um guarda que se libera sozinho, até em erro) enquanto a "
    "execução anda e também ao aprovar, descartar ou ajustar o plano, então eles não se atropelam; a reserva é tomada antes de "
    "ler a conversa. A execução em memória é a fonte da verdade enquanto anda: o estado final é gravado, a conversa é liberada "
    "e só então o <font face='Courier'>run.updated</font> sai, para a tela já poder enviar ou aprovar. A falha de um juiz para os "
    "outros da rodada (sinal de cancelamento próprio da rodada, ligado ao do usuário) e nenhuma mensagem fica \"em andamento\"; "
    "agente que perde o LLM no meio da execução deixa um aviso e a execução falha; ajuste sem Planejador é recusado; respostas "
    "interrompidas chegam aos outros agentes com um aviso; nada é avisado de conversa excluída. Na tela: ao reconectar com o "
    "núcleo a conversa aberta é relida (antes ficava presa em \"em andamento\" se o núcleo reiniciasse); eventos de conversa "
    "não carregada se juntam ao histórico ao abrir; aprovar/descartar travam enquanto esperam; conversa de fila excluída fica "
    "travada com aviso; a barra da execução mostra vereditos só da tentativa atual e \"parado\" só em quem chegou a responder; "
    "um só aviso por erro. Teste real com GPT não rodou: a conta da OpenAI está sem créditos (a da Anthropic também).",
    "<b>Provedores pelas CLIs, com a assinatura (10/12):</b> o caminho por API (Messages API e Responses API com chave e "
    "créditos) saiu. Os ids <i>anthropic</i> e <i>openai</i> continuam (conversas, agentes e configuração inicial seguem "
    "válidos); muda a implementação: cada resposta roda a CLI oficial com o pedido no stdin, numa pasta vazia, e o "
    "cancelamento encerra o processo. As CLIs recebem uma mensagem por vez, então o núcleo continua dono do histórico e manda "
    "a conversa como transcrição marcada por autor, com os anexos no lugar. Conectar o provedor é o Testar conexão (mesmo estilo do teste SSH do GitLab): "
    "a CLI instalada e logada (claude auth status, codex login status) e um pedido real e curto ao modelo mais barato da conta, com o tempo de resposta no aviso; o botão Entrar abre o login no navegador, e Cancelar encerra o login abandonado (um clique novo também substitui o anterior). O Codex roda com "
    "uma pasta própria (CODEX_HOME) porque, na padrão, junta a todo pedido o AGENTS.md global do usuário sem opção para "
    "desligar: nos testes a resposta saía com as regras pessoais dele, mesmo instruindo o modelo a ignorá-las. O Claude Code "
    "não precisa: --safe-mode deixa CLAUDE.md, skills, hooks e MCP de fora. As chaves antigas são apagadas do cofre ao abrir "
    "(código legado marcado), e LLMs de agentes fora do catálogo (ex.: gpt-5) somem da tela e não são usados, sem apagar a "
    "escolha gravada. Teste real (esforço baixo): a fila Padrão com Claude foi aprovada por todos os juízes em 96 s.",
    "<b>Fase 4 revisada com as CLIs (10/12):</b> três correções vindas dos testes reais. (1) Aprovar o plano não deixa "
    "mensagem na conversa, e o Desenvolvedor lia o plano como pendente e esperava aprovação: o Planejador não termina mais "
    "dizendo que vai aguardar, e o Desenvolvedor é avisado de que o plano já foi aprovado. (2) O Testador reprovava toda "
    "volta por falta de execução dos testes, impossível sem ferramentas: a instrução comum diz que ninguém grava arquivos "
    "nem executa código nesta fase e que isso não é motivo de reprovação (vale até a Fase 5). (3) Ao fechar o app no "
    "meio de uma resposta, o claude/codex continuava rodando sozinho até o fim (o Windows não encerra os filhos de um "
    "processo): o núcleo entra num Job Object que encerra tudo o que ele criou quando ele termina. Além disso, uma resposta "
    "que falha faz o núcleo conferir de novo a conta do provedor, porque o login da CLI muda por fora do app. Teste real em "
    "esforço baixo: fila Padrão aprovada com Codex (91 s, uma volta) e com Claude (157 s, uma volta, com a pergunta do "
    "Planejador respondida e o plano refeito), sem nenhuma instrução pessoal da máquina nas respostas.",
    "<b>Esforços de cada LLM (10/12):</b> cada modelo mostra só os níveis que a sua CLI aceita. O Codex informa os níveis de "
    "cada modelo (<font face='Consolas'>codex debug models</font>), e o seletor ganhou o <b>Ultra</b> (raciocínio máximo com "
    "delegação automática de tarefas, em roxo) nos GPT Terra, Sol e Astra; os Luna vão até o máximo. O Claude Code não lista "
    "níveis por modelo: valem os cinco de <font face='Consolas'>claude --effort</font> (baixo a máximo), aceitos pelos quatro "
    "modelos. Ultra gravado num agente que passa a usar um modelo sem ele vira máximo, o nível aceito mais próximo.",
    "<b>Níveis de esforço descobertos (10/12):</b> o esforço deixou de ser uma lista fechada no código: é o nome do nível na "
    "CLI, validado (minúsculas, dígitos, - e _), e o que já estava gravado não muda. O Codex informa os níveis de cada modelo "
    "com uma explicação; do Claude Code, o núcleo lê a lista da opção --effort no <font face='Consolas'>claude --help</font> "
    "(se o texto mudar, ficam os cinco conhecidos). Uma <b>escala única</b> no núcleo junta os níveis conhecidos (de none a "
    "ultra) e os novos, cada um logo depois do nível que vem antes dele na lista da CLI; ela decide o nível mais próximo e "
    "chega à tela por <font face='Consolas'>providers.effortScale</font>. Na tela, um nível novo aparece com o nome da CLI "
    "(\"hyper_plus\" vira \"Hyper plus\"), a explicação dela ao passar o mouse e a cor pela posição na escala; para dar um "
    "nome em português basta acrescentá-lo à tabela de nomes.",
    "<b>Fase 3, núcleo como central de MCP (10/12):</b> entre entregar os servidores direto às CLIs e o núcleo no meio, "
    "ficou o núcleo no meio. O YouTrack 2026.1 tem servidor MCP próprio, mas nenhuma ferramenta marca se só consulta, e o "
    "Codex não conecta direto no HTTPS dele; o GitLab 14.9 não tem MCP. Com o servidor local, as duas CLIs veem as mesmas "
    "ferramentas, a aprovação é uma só (no chat, dentro do servidor) e o token de cada resposta morre com ela. O "
    "<font face='Consolas'>--safe-mode</font> do Claude Code desliga também o <font face='Consolas'>--mcp-config</font>, então o "
    "isolamento passou a ser <font face='Consolas'>--setting-sources project</font>, <font face='Consolas'>--disable-slash-commands</font>, "
    "<font face='Consolas'>--strict-mcp-config</font> e as variáveis CLAUDE_CODE_DISABLE_CLAUDE_MDS e "
    "CLAUDE_CODE_DISABLE_AUTO_MEMORY (testado: o agente não recebe o CLAUDE.md nem a memória do usuário). Consultas nunca "
    "pedem aprovação, em nenhum modo; Aceitar edições libera só edição de arquivo (Fase 5), então escrita em serviço ainda "
    "pergunta. Teste real com Claude Haiku e GPT-6 Luna: os dois listaram tarefas do YouTrack e MRs do GitLab, e um "
    "comentário negado no chat não foi publicado. Ficam para depois: servidores MCP personalizados, a lista de ferramentas "
    "por agente (RF05) e guardar as chamadas no histórico.",
    "<b>Fase 5, levantamento e decisões (10/12):</b> as duas CLIs aceitam um hook PreToolUse que recebe cada comando, leitura "
    "e edição antes de rodar e pode negar com um motivo; ele passa a ser a única porta de aprovação, ligada à central do MCP. "
    "O Codex no Windows bloqueia até git status com o sandbox workspace-write, então roda com danger-full-access e o hook "
    "(com --dangerously-bypass-hook-trust; os hooks do repositório não rodam com --ignore-user-config); o Claude Code roda "
    "com bypassPermissions, --setting-sources vazio e o hook em --settings. O SSH do Git Bash é recusado pelo GitLab e o do "
    "Windows entra: o perfil git do Orquestra fixa o SSH do Windows e a assinatura. Decisões do usuário: cópia isolada "
    "(worktree) a partir da pasta local que ele já usa, removida no fim mantendo a branch (ele vê as alterações abrindo a "
    "cópia ou com git switch); o Planejador descobre o projeto e as pastas vêm de pastas raiz varridas, ligadas ao GitLab "
    "pelo remote; ferramentas por agente por grupo com ajuste fino, tudo ligado por padrão; a entrega vai até o MR; as "
    "chamadas de ferramenta passam a ser gravadas no histórico.",
    "<b>Fase 5, etapa 1, hook de aprovação (10/12):</b> o Claude Code recebe Bash, Read, Edit, Write, Glob e Grep e o Codex "
    "o terminal e o apply_patch, numa pasta de trabalho temporária (o repositório chega na etapa 2). Testes reais com Claude "
    "Haiku e GPT-6 Luna: em Aceitar edições a criação de arquivo rodou direto e os comandos pararam na aprovação (negados, "
    "não rodaram; aprovados, rodaram e terminaram como concluídos); em Só planejar o comando foi recusado com o motivo. O "
    "Claude Code abre os comandos com cd &lt;pasta&gt; &amp;&amp;, então o classificador avalia cada parte de um "
    "encadeamento e trata cd como leitura.",
    "<b>Fase 5, etapa 2, repositórios e perfil git (10/12):</b> pastas raiz na aba Repositórios, varredura com o projeto do "
    "GitLab de cada repositório e cópia isolada por execução (ainda sem uso pela fila: a escolha do projeto e da branch é a "
    "etapa 3). As cópias iam para a pasta local do usuário, mas o teste com o loja-frontend falhou com 'Filename too "
    "long': passaram para <font face='Consolas'>.orquestra</font> ao lado do repositório, com core.longpaths. Testes reais: "
    "um agente rodou git config e git ls-remote no GitLab com a identidade, a chave de assinatura e o SSH do perfil; a "
    "cópia de um clone do GitLab foi aberta (fetch pelo SSH) em 2,2 s e removida mantendo a branch. A pedido do usuário, as "
    "pastas entraram no passo a passo como etapa opcional, entre o Git e as integrações; configurações gravadas antes dela "
    "(que já têm integrações) não voltam a ela.",
    "<b>Fase 5, etapa 3, repositórios no plano (10/12):</b> decisões do usuário: vários repositórios por tarefa (uma cópia "
    "por projeto), clone ao aprovar quando não há pasta local, cartão no plano com branch e base editáveis e continuação "
    "na mesma branch. Teste real com Claude Haiku 5.5 (esforço baixo) num clone de teste do loja-frontend: o "
    "Planejador escolheu o projeto e a branch, um nome de branch com espaço foi recusado, a cópia abriu em 2,1 s, o "
    "Desenvolvedor alterou o README na cópia (o repositório original ficou intacto) e, com alterações, a cópia foi mantida. "
    "O teste mostrou que o Desenvolvedor criou dentro da cópia a branch citada no texto do plano em vez de usar a aprovada: "
    "as instruções passaram a dizer que a cópia já está na branch da tarefa e que não se cria nem troca de branch.",
    "<b>Fase 5, etapa 4, entrega e aba MRs (10/12):</b> decisões do usuário: botão Entregar depois da aprovação; modelos de "
    "commit e MR configuráveis, com o padrão dele por omissão e o AGENTS.md global acima; barra vertical em cápsula só em "
    "conversa de fila com repositórios, com 4 botões fixos (os sem dados desabilitados, com o motivo no tooltip); cartões na "
    "aba MRs. Teste real com Claude Haiku 5.5 (esforço baixo) num clone de teste, com o push para um remoto local: o "
    "commit saiu assinado e no padrão [CLOUD-99999], o push chegou ao remoto e o MR pediu aprovação, negada no teste para "
    "nada ser publicado. A aba MRs foi conferida com o MR !133 do loja-frontend (só leitura).",
    "<b>Aba Entrega removida (11/12):</b> a pedido do usuário, saíram a aba Entrega das configurações e os modelos de "
    "commit, título e descrição de MR: escrever esses padrões em campos é subjetivo demais e eles costumam ficar no "
    "AGENTS.md. A entrega manda seguir o padrão das instruções gerais (AGENTS.md) e, sem ele, o histórico do repositório. "
    "Um setup.json antigo com a chave deliveryTemplates continua carregando (a chave é ignorada e some na próxima gravação).",
    "<b>Redesenho da fila (11/12):</b> decisões do usuário: a fila vai para uma coluna à esquerda da conversa, com cada "
    "agente num círculo cuja borda mostra a situação (verde concluiu, vermelha reprovou ou falhou, arco azul atuando, "
    "tracejada parado, esmaecido não chegou) e um painel ao lado com o resultado de cada um e os repositórios; as decisões "
    "(aprovar o plano, responder a um bloqueio, entregar) ficam numa faixa fina acima do campo de mensagem. As voltas ao "
    "Desenvolvedor caem de 3 para 2 (execuções antigas mantêm o limite gravado). Os agentes padrão ganham <b>instruções "
    "adicionais</b>, somadas às de cada um. Há um <b>LLM global</b> (com esforço), padrão de todo agente; cada agente usa o "
    "global ou um específico (agentes já gravados com modelo seguem no específico); no Revisor o global é o primeiro juiz e "
    "dá para somar juízes extras. <b>Bloqueios:</b> o Desenvolvedor que descobre algo que impede concluir responde "
    "BLOQUEIO: ENCONTRADO em vez de entregar pela metade; o bloqueio volta a um agente antes dele, escolhido na fila (o "
    "Planejador por padrão), que responde BLOQUEIO: RESOLVIDO (a fila volta ao Desenvolvedor) ou BLOQUEIO: PERGUNTAR (a "
    "execução para e a próxima mensagem do usuário vai a ele). São até 2 bloqueios por execução, contados à parte das "
    "voltas; no terceiro a execução para como bloqueada. O modo demonstração simula o fluxo com o pedido \"simule um "
    "bloqueio\".",
    "<b>Regra de permissões (10/12):</b> definida com o usuário antes da Fase 5, para valer igual em todas as ferramentas: "
    "consultas nunca perguntam; Aceitar edições libera só a edição de arquivos; Ignorar permissões libera tudo o que é "
    "local, commit e push inclusive; publicar no GitLab ou no YouTrack pede aprovação em todos os modos, menos Só planejar, "
    "que recusa. O padrão das conversas novas segue Ignorar permissões (tabela na seção 9).",
    "<b>Histórico das chamadas de ferramenta e escopo final da Fase 5 (13/12):</b> cada passo de uma chamada (esperando "
    "aprovação, rodando, concluída, falhou, negada) é gravado antes de ir à tela, na tabela <font face='Consolas'>tool_calls"
    "</font> (migração 0011), e a conversa reabre com as chamadas de cada resposta. Chamadas abertas quando o app fechou "
    "viram negadas (esperavam aprovação) ou falhas (rodavam), com o motivo. Decisão do usuário: a escolha de ferramentas por "
    "agente saiu do escopo; todo agente usa qualquer ferramenta, e quem quiser limitar escreve isso nas instruções "
    "adicionais do agente. O painel Execuções da Fase 7 vai se chamar <b>Acompanhar execuções</b>.",
    "<b>Painel Acompanhar execuções (13/12, abre a Fase 7):</b> escolhas do usuário: uma linha por conversa de fila (não por "
    "execução), no formato lista com trilho. Cada linha mostra os agentes da execução mais recente em círculos, os mesmos da "
    "coluna da fila, o selo da situação e, em texto pequeno, os números somados de todas as execuções da conversa: voltas, "
    "bloqueios, votos da última decisão do painel, tokens e duração. O núcleo decide a situação "
    "(<font face='Consolas'>Run::activity</font>: andando, esperando o usuário, concluída ou parada) e responde ao método "
    "<font face='Consolas'>runs.overview</font> com uma página por cursor e as contagens de todas as situações, que aparecem "
    "nos filtros. O painel abre pela barra lateral, cobre a conversa sem desmontá-la e se relê quando uma execução muda.",
    "<b>CI e testes E2E (13/12):</b> o Playwright abre o app de verdade (Electron + núcleo) com "
    "<font face='Consolas'>ORQUESTRA_E2E_DATA_DIR</font>: pasta de dados própria por teste e o provedor de demonstração, "
    "como as capturas de tela; a trava de instância única é por pasta de dados, então os testes rodam com o app do usuário "
    "aberto. A configuração inicial é pulada pelo mesmo aviso das capturas, porque Git, GitLab, YouTrack e LLM reais não "
    "existem no teste (a primeira abertura tem um teste próprio). Cenários: primeira abertura, chat livre reaberto depois de "
    "fechar o app, busca, fila Padrão até a aprovação e reprovação até o limite, as duas conferidas no painel Acompanhar "
    "execuções. A CI (GitHub Actions, Windows) roda cargo test, guarda o binário de desenvolvimento do núcleo e com ele faz o "
    "build do desktop e os testes E2E; usa o Node 22, porque com o 26 a extração do Electron no npm ci sai incompleta. O "
    "formato do código (prettier, com as opções em .prettierrc.json) também é conferido na CI.",
    "<b>Fim da Fase 7 (13/12):</b> escolhas do usuário: inglês em tudo, inclusive prompts internos e descrições das "
    "ferramentas; o padrão segue o Windows (pt* abre em português, o resto em inglês) e a escolha fica em Configurações > Geral, "
    "gravada pelo núcleo em <font face='Consolas'>preferences.json</font>. O núcleo guarda o idioma num valor do processo e "
    "escolhe cada texto com <font face='Consolas'>tr(pt, en)</font>; os agentes embutidos não são gravados, então nome e "
    "prompt seguem o idioma; as marcas lidas nas respostas (veredito, bloqueio, plano) são aceitas nos dois idiomas. A "
    "interface usa dicionários tipados por área (o inglês tem o formato do português, então falta de chave é erro de "
    "compilação) e recarrega a tela ao trocar o idioma. O que já foi salvo fica no idioma em que foi escrito. Atalhos de "
    "teclado numa lista única (Ctrl+/ mostra todos). Instalador NSIS e atualização automática pelas Releases do repositório, "
    "que passa a ser público. Depois, a pedido do usuário: a troca de idioma ganhou as bandeiras do Brasil e dos Estados "
    "Unidos (desenhadas em SVG, porque o Windows não tem emoji de bandeira) no seletor das Configurações, num botão do "
    "cabeçalho ao lado do tema e no topo da configuração inicial; a falha ao procurar atualização virou frase curta (sem "
    "versão publicada, sem conexão ou falha), com o detalhe só no log. Antes da primeira Release o histórico foi refeito "
    "num commit único, sem nomes internos de empresa, e o repositório recriado público.",
    "<b>Servidores MCP personalizados (13/12):</b> regras decididas pelo usuário: ferramenta que o servidor marca como só "
    "leitura (readOnlyHint) roda direto; as outras seguem o modo da conversa como os comandos, e na tela cada uma pode ser "
    "trocada entre Leitura e Ação (a escolha só é gravada quando difere da marca do servidor). Cadastro por formulário (stdio "
    "com comando, argumentos e variáveis; HTTP streamable com endereço e cabeçalhos) ou colando o bloco mcpServers do Claude "
    "Code, do Claude Desktop ou do VS Code, com \"Adicionar todos\" quando há vários. Os valores das variáveis e dos "
    "cabeçalhos ficam no cofre do Windows (<font face='Consolas'>mcp:{id}:{env|header}:{nome}</font>); no arquivo só os nomes. "
    "Todos os agentes e o chat livre recebem as ferramentas como <font face='Consolas'>{prefixo}_{ferramenta}</font>, com um "
    "prefixo fixo, único e sem sublinhado tirado do nome. O núcleo abre cada servidor stdio uma vez (sem janela, na pasta do "
    "usuário, npx resolvido para npx.cmd) e o mantém vivo; uma falha mostra as últimas linhas do stderr e é tentada de novo "
    "depois de 60 s. A chamada vai para o histórico com o nome do servidor (migração 0012, coluna source). OAuth ficou para "
    "depois. Teste real com Claude Haiku num servidor de notas em Node: a leitura rodou direto e a gravação pediu aprovação "
    "em Perguntar sempre.",
    "<b>Roteiro revisto (10/12):</b> a Fase 6 (terminais embutidos com Claude Code e Codex) saiu. Ela foi pensada quando os "
    "LLMs eram APIs; com as CLIs, todo agente da fila já roda no Claude Code ou no Codex e a fila já passa o trabalho entre "
    "eles, e um terminal interativo repetiria o chat sem dar à fila a saída estruturada de que ela precisa. O que faltava em "
    "todas as fases era o agente alterar o código: a Fase 5 virou <b>Repositório e Git</b>, com cópia isolada do repositório "
    "por execução, as ferramentas de arquivo e terminal das próprias CLIs (refazê-las no núcleo seria pior e mais caro), o "
    "modo de permissão traduzido para cada CLI e commit e push com aprovação. Tradução prevista dos modos: o Claude Code tem "
    "equivalentes diretos (manual, acceptEdits, plan, bypassPermissions) e deixa o app responder cada pedido de permissão; "
    "no Codex, Só planejar vira sandbox read-only e Aceitar edições vira workspace-write, mas Perguntar sempre não tem como "
    "ser respondido pelo app no codex exec (exigiria o app-server, ainda experimental) e precisa de solução na Fase 5. "
    "Nova ordem: 3 → 5 → 7.",
    "<b>Filas de orquestração (09/12):</b> a barra lateral deixa de listar agentes e passa a listar <b>filas</b>; clicar numa fila "
    "abre um chat com ela. O botão <i>Chat livre</i> abre um chat sem orquestração, respondido pelo Assistente (a seção do Assistente saiu). "
    "A fila <b>Padrão</b> (Planejador → Desenvolvedor → Testador → Revisor) é travada. As personalizadas escolhem quaisquer agentes, "
    "inclusive sem algum obrigatório, em qualquer ordem que faça sentido: Planejador antes do Desenvolvedor, e os dois antes de "
    "Testador e Revisor (estes em qualquer ordem entre si); agentes personalizados em qualquer posição. A regra mora no núcleo "
    "(AgentRole::stage + validate_sequence), e o editor consulta <font face='Consolas'>queues.validateOrder</font> a cada arraste. "
    "LLMs são globais por agente. Criar e editar agentes fica na aba <i>Agentes</i> das Configurações. Agente usado por alguma fila "
    "não pode ser excluído. A conversa guarda o <i>queueId</i>; desde a Fase 4 o pedido passa por todos os agentes da fila. "
    "A ordem única de versões anteriores, se tinha agentes personalizados, vira a fila \"Minha fila\". Erros de regra usam o código "
    "-32022 (RuleViolated), com mensagem pronta para o usuário.",
    "<b>Testador e LLMs por agente (09/12):</b> a fila padrão passa a ser Planejador → Desenvolvedor → <b>Testador</b> → Revisor. "
    "O Testador fica antes do Revisor porque o painel de juízes é a etapa mais cara (várias chamadas de LLM): ele só avalia o que já "
    "passou nos testes, com as evidências deles. Cada agente tem um <i>papel</i> (general, planner, developer, tester, reviewer, custom; "
    "contrato persistido) que define quantos LLMs aceita: um por agente; o <b>Revisor</b> aceita até 5 juízes, que avaliam a "
    "implementação e debatem entre si até um veredito. Com um modelo <b>Claude</b>, o Testador ganha o poder "
    "<i>visual-browser-testing</i>: testa visualmente no Chrome e anexa capturas. Papel, limite e poderes são regras do núcleo "
    "(AgentRole); a interface só exibe. Nos agentes padrão o lápis da barra lateral troca apenas o LLM; a escolha fica em "
    "<font face='Consolas'>agents.json</font> (builtInModels). A interface desabilita modelos de provedores não conectados.",
    "<b>Temas (09/12):</b> removidos Gruvbox Dark, Monokai e Solarized Dark (o Atom chegou a ser testado e foi descartado). "
    "Quem tinha um tema removido salvo volta automaticamente ao padrão (Grafite) via <font face='Consolas'>findTheme</font>.",
])
story.append(Spacer(1, 10))
story.append(Paragraph("Fim do documento.", S["center"]))


def on_page(canvas, doc):
    if doc.page == 1:
        return
    canvas.saveState()
    canvas.setFont("Segoe", 8)
    canvas.setFillColor(MUTED)
    canvas.drawString(18 * mm, 10 * mm, "Orquestra - Análise e planejamento")
    canvas.drawRightString(A4[0] - 18 * mm, 10 * mm, f"Página {doc.page}")
    canvas.setStrokeColor(ACCENT)
    canvas.setLineWidth(1.2)
    canvas.line(18 * mm, A4[1] - 12 * mm, A4[0] - 18 * mm, A4[1] - 12 * mm)
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=18 * mm, rightMargin=18 * mm,
                        topMargin=18 * mm, bottomMargin=18 * mm,
                        title="Orquestra - Análise e planejamento", author="Orquestra")
doc.build(story, onFirstPage=on_page, onLaterPages=on_page)
print("PDF gerado em", OUT)
