# Plano: provedores via CLI (assinatura) no lugar da API com chave

Decisão do usuário (10/12): o Orquestra deixa de chamar as APIs da Anthropic e da OpenAI com chave e passa a usar as
CLIs oficiais, logadas com a assinatura do usuário: **Claude Code** (`claude`, conta do claude.ai) e **Codex CLI**
(`codex`, conta do ChatGPT). O uso conta nos limites da assinatura, não em créditos da API.

## O que foi verificado antes (10/12, nesta máquina)

| | Claude Code 2.1.284 | Codex CLI 0.159.0 |
|---|---|---|
| Onde está | `%USERPROFILE%\.local\bin\claude.exe` (fora do PATH) | `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin\codex.exe` |
| Login | `claude auth status` (JSON: `loggedIn`, `authMethod`, `subscriptionType`) | `codex login status` ("Logged in using ChatGPT") |
| Chamada | `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages` | `codex exec --json -` (pedido pelo stdin) |
| Streaming | por token (`stream_event` → `text_delta`) | por mensagem (`item.completed` → `agent_message`), sem token a token |
| Prompt de sistema | `--system-prompt-file` (substitui o do Claude Code) | `-c model_instructions_file="…"` (substitui as instruções-base do Codex) |
| Esforço | `--effort low…max` | `-c model_reasoning_effort="…"` |
| Anexos | imagem e PDF como blocos base64 no JSON de entrada | imagem com `-i arquivo`; PDF não |
| Modelos | lista fixa (a CLI não lista) | `codex debug models` (os com `visibility: list`) |
| Uso de tokens | `message_start`/`message_delta` (com cache) | `turn.completed.usage` |
| Erros | `assistant.error` / `result.is_error`, código de saída ≠ 0 | eventos `error` e `turn.failed` (JSON da API dentro de `message`) |
| Isolamento | `--safe-mode` (sem CLAUDE.md, skills, hooks, MCP), `--tools ""`, `--no-session-persistence` | `--ignore-user-config`, `--ephemeral`, `--ignore-rules`, `-s read-only`; o AGENTS.md global do Codex **não** tem chave para desligar: a instrução do desenvolvedor manda ignorá-lo |

Pasta de trabalho de cada chamada: uma pasta vazia própria do Orquestra (nenhum CLAUDE.md/AGENTS.md de projeto).

## Decisões

1. **Ids persistidos não mudam** (`anthropic`, `openai`): conversas, agentes, setup.json e agents-md.json continuam
   válidos. Mudam só a implementação e os rótulos ("Claude · Claude Code", "GPT / Codex · Codex CLI").
2. **Histórico**: as CLIs recebem um pedido por chamada. O núcleo continua dono do histórico (inclusive a visão por
   agente da fila) e o envia como transcrição: turnos anteriores marcados e a mensagem atual no fim, com os anexos.
   Sem sessão da CLI (`--no-session-persistence` / `--ephemeral`).
3. **Conectar provedor** = conferir que a CLI existe e está logada (sem chave). A etapa "Provedores" da configuração
   inicial continua igual na ordem; `setup.connectProvider` passa a receber só `providerId`. O registro gravado
   (`ProviderCredential`) não muda: a conta aparece pela situação do provedor.
4. **Status do provedor** vem da CLI: encontrada + logada = pronto; senão "precisa configurar" com o motivo
   (`statusDetail`) e o comando para resolver. `requiresApiKey` vira `requiresAccount`.
5. **Chaves antigas**: o núcleo apaga do cofre do sistema as entradas `provider:anthropic` e `provider:openai` ao abrir
   (código legado marcado como tal). As chaves nos painéis da Anthropic/OpenAI o usuário apaga por lá.
6. **Modelos que saíram**: LLMs de agentes que não estão no catálogo do provedor (ex.: `gpt-5`, da época da API) não
   aparecem nem são usados (o agente pede outro). A escolha gravada não é apagada, para o caso de o modelo voltar quando a
   CLI atualizar a lista; a interface relê os agentes a cada `catalog.updated`.
7. **Ferramentas ficam desligadas** nesta etapa (`--tools ""` / sandbox só leitura numa pasta vazia): paridade com o chat
   atual. A Fase 3 decide como ligar as ferramentas das CLIs (elas já trazem leitura/edição, shell e MCP).
8. **Remoção**: saem `anthropic.rs`, `openai.rs`, `account.rs`, `http.rs`, `sse.rs`, a validação de chave e os guias de
   chave da tela.

## Implementação

- Núcleo: `providers/cli.rs` (descoberta do executável, estado da conta e dos modelos, transcrição, processo com
  cancelamento), `claude_code.rs`, `codex.rs`; `LlmProvider::refresh` confere a conta e lê os modelos;
  `ProviderInfo.statusDetail` e `requiresAccount`; `SecretStore::delete`; `SetupService::connect_provider(provider_id)`;
  filtro de LLMs fora do catálogo em `AgentService::find_in`.
- Tela: `ProviderAccountCard` (situação, conta, como instalar e fazer login, botão "Verificar"), guias em
  `config/providerAccountGuides.ts`, sem campo de chave; textos da configuração inicial e das Configurações.
- Testes: leitura dos eventos de cada CLI (linhas reais gravadas), transcrição, argumentos; teste real em esforço baixo.
