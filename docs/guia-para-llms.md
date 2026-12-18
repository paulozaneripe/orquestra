# Guia para outras LLMs

> **Para quem é este documento:** para modelos de IA (Codex, Gemini, Claude em outra ferramenta, etc.) que forem
> continuar o desenvolvimento do Orquestra. Ele resume o que normalmente fica só na memória de quem já trabalhou no
> projeto: onde está cada coisa, as regras que o dono do projeto espera, como testar e como publicar uma versão.
> Leia inteiro antes da primeira alteração. Pessoas também podem usá-lo, mas o [README](../README.md) é a porta de
> entrada para elas.

## Sumário

1. [O projeto em poucas linhas](#1-o-projeto-em-poucas-linhas)
2. [Mapa do código](#2-mapa-do-código)
3. [Regras que não podem ser quebradas](#3-regras-que-não-podem-ser-quebradas)
4. [Estilo de código](#4-estilo-de-código)
5. [Como rodar e testar](#5-como-rodar-e-testar)
6. [Commits](#6-commits)
7. [Publicar uma versão (release no GitHub)](#7-publicar-uma-versão-release-no-github)
8. [Armadilhas conhecidas](#8-armadilhas-conhecidas)
9. [Checklist antes de entregar](#9-checklist-antes-de-entregar)

---

## 1. O projeto em poucas linhas

- **O que é:** um app desktop para Windows que orquestra agentes de IA como uma equipe (Planejador, Desenvolvedor,
  Testador, Revisor com painel de juízes e Publicador), além de um chat livre. Os LLMs são as CLIs do **Claude Code** e
  do **Codex**, com a assinatura do usuário.
- **Duas partes:** `desktop/` (Electron 33 + React 18 + Mantine 7 + Zustand + Vite) e `core/` (Rust, arquitetura
  hexagonal). Elas conversam por **JSON-RPC 2.0 em NDJSON sobre stdin/stdout**.
- **O núcleo é a fonte da verdade.** Regras de negócio, ordem da fila, validações e cálculos ficam no Rust. A tela só
  apresenta e chama o núcleo.
- **Repositório público:** `github.com/paulozaneripe/orquestra`. Nada de nomes de projetos, clientes ou dados do
  trabalho do dono em código, testes, exemplos ou documentação: use nomes genéricos (`cloud/caixa`, `ana/pessoal`).
- **Idiomas:** o app existe em português (pt-BR) e inglês (en), escolhido pelo idioma do Windows ou pela troca nas
  configurações. Todo texto visível e todo prompt dos agentes existe nos dois idiomas.
- **Dados do usuário:** `%APPDATA%\Orquestra` (o banco `orquestra.db` em SQLite, JSONs de agentes, filas, preferências,
  a pasta `codex` que é o `CODEX_HOME` próprio do app). Segredos ficam no Gerenciador de Credenciais do Windows.

Para o contexto completo (requisitos, protocolo, decisões): [`docs/analise-orquestra.pdf`](analise-orquestra.pdf).

---

## 2. Mapa do código

### Núcleo (`core/src`)

| Pasta | Papel | Onde olhar primeiro |
|---|---|---|
| `domain/` | Regras puras, sem I/O | `orchestration.rs` (execução da fila, estados da `Run`), `conversation.rs`, `repository.rs` (bloco ```` ```repositories ```` do plano), `locale.rs` (`tr`, `locale()`) |
| `application/` | Casos de uso e **portas** (traits em `ports.rs`) | `chat_service.rs` e `chat_service/orchestration.rs` (motor da fila), `orchestration_prompt.rs` (prompts de cada etapa), `repository_service.rs` (cópias isoladas), `merge_request_service.rs` |
| `adapters/inbound/` | Entradas | `jsonrpc.rs` (todos os métodos: `"agents.list"`, `"runs.overview"`...), `mcp_http.rs` (servidor MCP local das ferramentas dos agentes), `cli_hooks.rs` |
| `adapters/outbound/` | Implementações das portas | `providers/` (Claude Code, Codex, `demo.rs` = provedor Eco dos testes), `storage/` (SQLite e JSONs), `tools/` (GitLab, GitHub, YouTrack, MCP personalizados), `git_workspace.rs` (worktrees), `secrets.rs` |
| `main.rs` | Composição | cria os adaptadores e injeta nos serviços |

A dependência aponta sempre para dentro: `adapters → application → domain`.

Os testes do núcleo ficam no próprio arquivo (`#[cfg(test)] mod tests`). O provedor de teste `Judges`, em
`chat_service.rs`, responde conforme o nome do modelo (`"aprova"`, `"bloqueia"`, `"planeja"`...): é o jeito de simular a
fila inteira sem LLM real.

### Desktop (`desktop/`)

| Pasta | Papel |
|---|---|
| `electron/` | Processo principal: `main.ts` (janela, núcleo, IPC), `preload.ts` (ponte `window.orquestra`), `ipc.ts` (nomes dos canais) |
| `src/core/coreClient.ts` | **Único** ponto de chamada ao núcleo. `src/core/types.ts` espelha os tipos do domínio Rust (camelCase) |
| `src/components/` | Atomic design: `atoms` (só props), `molecules`, `organisms` (leem stores), `templates`, `pages` |
| `src/stores/` | Zustand. Preferências persistidas em `useSettingsStore.ts` (`partialize`) |
| `src/config/` | Constantes e regras de apresentação centralizadas (ex.: `orchestration.ts` decide quem aparece no "Para:") |
| `src/i18n/` | Textos: `pt-BR/` e `en/` com os mesmos arquivos e as mesmas chaves |
| `src/changelog.json` | Histórico de versões: fonte da janela de novidades e das notas da Release |
| `e2e/` | Testes Playwright no app real. Helpers em `e2e/app.ts` |
| `scripts/` | `build-core.mjs`, `install-local.mjs`, `release-notes.mjs`, `ensure-app-closed.mjs` |

---

## 3. Regras que não podem ser quebradas

1. **Nunca renomeie chaves ou identificadores persistidos**: ids de provedor (o Codex usa `"openai"`), ids de agentes e
   filas, valores de enums gravados no banco ou nos JSONs, nomes de campos serializados. Mude só o texto exibido (label).
2. **Sem migração "para quem já usa".** O dono é o único usuário; não escreva herança de dados antigos, a menos que
   ele peça.
3. **Fonte única da verdade.** Constantes, conjuntos e regras ficam num lugar só (domain/application no núcleo,
   `src/config` na tela) e são reutilizados. Não duplique regra do núcleo na tela.
4. **Todo texto nos dois idiomas.** Na tela, a mesma chave em `src/i18n/pt-BR/*.ts` e `src/i18n/en/*.ts`. No núcleo,
   `match locale() { Locale::PtBr => ..., Locale::En => ... }` ou `tr("pt", "en")`. Prompts dos agentes também.
5. **Arquivos em UTF-8 sem BOM, com quebra de linha LF.** Não use `sed` (nem ferramentas que não entendem UTF-8) em
   arquivos com acentos: edite com um editor de texto ou com Python (`io.open(..., encoding='utf-8', newline='\n')`).
6. **Sem segredos no repositório nem na saída.** Nunca copie o `auth.json` das pastas do Codex ou do Claude, nunca
   imprima tokens.
7. **Não feche o app do usuário** para testar. Para saber se ele está aberto: `tasklist /FI "IMAGENAME eq Orquestra.exe"`.
8. **Escopo restrito.** Mexa só no que foi pedido; se encontrar outro problema, avise em vez de corrigir junto.

---

## 4. Estilo de código

### Rust

- **Não rode `cargo fmt`** (não há `rustfmt.toml`, e o formato do projeto é manual). Formate à mão, com linhas de até
  cerca de **140 colunas**.
- `cargo clippy` deve continuar sem avisos novos.
- Comentários de documentação (`///`) em português, explicando o porquê da regra.

### TypeScript

- Prettier com as opções de `desktop/.prettierrc.json` (aspas simples, 140 colunas). Formate só os arquivos que mudou:
  `npx prettier --write <arquivos>`. A CI roda `npm run format:check`.
- `if` curto sem chaves, na mesma linha: `if (!run) return;`
- Componentes novos seguem o nível certo do atomic design; chamadas ao núcleo só pelo `coreClient`.
- Elementos que os testes usam ganham `data-testid`.

---

## 5. Como rodar e testar

Pré-requisitos: Windows, Node (via nvm) com npm 11, Rust estável com toolchain MSVC. Comandos dentro de `desktop/`,
salvo indicação.

| Objetivo | Comando |
|---|---|
| Instalar dependências | `npm install` |
| Compilar o núcleo e copiá-lo para `resources/core` | `npm run core:build` (= `node scripts/build-core.mjs`) |
| Desenvolver com recarga | `npm run dev` |
| Tipos | `npx tsc --noEmit` |
| Formato | `npm run -s format:check` |
| Testes do núcleo | `cargo test` (em `core/`) |
| Clippy | `cargo clippy` (em `core/`) |
| E2E | `npm run core:build`, depois `npm run -s build`, depois `npx playwright test [arquivo]` |
| Instalador local | `npm run dist` (com o app **fechado**; gera e instala `release/Orquestra-Setup-<versão>.exe`) |

Sobre os testes E2E:

- Cada teste abre o app de verdade com uma pasta de dados própria (`ORQUESTRA_E2E_DATA_DIR`) e o provedor de
  demonstração **Eco** (`demo`), sem gastar tokens nem tocar em GitLab ou YouTrack.
- **Sempre rode `npm run core:build` antes do E2E quando o núcleo mudou**: o teste usa o binário em `resources/core`.
- Helpers úteis em `e2e/app.ts`: `launchOrquestra`, `skipSetup`, `useDemoForAgents`, `sendMessage`, `invokeCore`.
- Espere a resposta do Eco terminar antes de fechar o app no teste.
- Testes com LLM real (quando necessários) usam **esforço baixo**.

---

## 6. Commits

- **Só faça commit ou push quando o dono pedir.**
- Direto na `main`, sem branch nem PR (o projeto não usa o fluxo de tarefas do trabalho do dono).
- Mensagem em português, uma frase que diz o que mudou para quem usa, sem prefixos nem emojis. Exemplos reais:
  - `Aba Alterações busca a versão mais nova da branch alvo antes de comparar`
  - `Fila de mensagens: o que é enviado durante a resposta sai quando ela termina, ou na hora com Enviar agora`
- Um commit por conjunto lógico de mudança. Evite `--amend`.
- Commits **assinados**: `git commit -S` (a chave GPG já está configurada na máquina do dono). Nunca altere a
  configuração global do git.
- **Sem** linha `Co-Authored-By`.

---

## 7. Publicar uma versão (release no GitHub)

A publicação é disparada por uma **tag assinada `vX.Y.Z`**. O workflow `.github/workflows/release.yml` confere se a tag
bate com `desktop/package.json`, compila o núcleo, gera o instalador e publica a Release com o `latest.yml`, que é o
que os apps instalados leem para se atualizar sozinhos.

Pré-requisitos: `gh` (GitHub CLI) autenticado na conta do repositório e a chave GPG do dono configurada no git.

Passo a passo (exemplo com `0.1.13`; troque pela versão nova):

1. **Changelog.** Acrescente a entrada **no topo** de `desktop/src/changelog.json`, com `version`, `date` (AAAA-MM-DD)
   e as seções que tiverem itens: `features`, `improvements`, `fixes`. Cada item tem `pt-BR` e `en`, escritos para
   quem usa o app (o que mudou para ele, não como foi feito). É a fonte da janela de novidades e das notas da Release.
2. **Versão do desktop** (em `desktop/`):
   ```
   npm version 0.1.13 --no-git-tag-version
   ```
3. **Versão do núcleo:** troque `version = "..."` em `core/Cargo.toml` (com Python ou editor, sem `sed`) e rode
   `cargo build` em `core/` para atualizar o `Cargo.lock`.
4. **Commits assinados:** primeiro as mudanças da versão (se ainda não commitadas), depois o commit da versão:
   ```
   git add desktop/package.json desktop/package-lock.json core/Cargo.toml core/Cargo.lock desktop/src/changelog.json
   git commit -S -m "Versão 0.1.13"
   git push
   ```
5. **CI da main:** pegue o id com `gh run list --branch main --limit 1` e acompanhe com
   `gh run watch <id> --exit-status`. Só siga com a CI verde.
6. **(Opcional) instalar localmente:** com o app fechado, `npm run dist` em `desktop/`. Termina quando imprime
   `[instalar] Orquestra 0.1.13 instalado`.
7. **Tag assinada:**
   ```
   git tag -s v0.1.13 -m "Orquestra 0.1.13"
   git push origin v0.1.13
   ```
   Acompanhe o workflow **Release** com `gh run list --workflow release.yml --limit 1` e `gh run watch <id> --exit-status`.
8. **Notas e título da Release** (em `desktop/`):
   ```
   node scripts/release-notes.mjs 0.1.13 > notas-0.1.13.md
   gh release edit v0.1.13 --title "Orquestra 0.1.13" --notes-file notas-0.1.13.md
   ```
   Gere o arquivo de notas fora do repositório (ou apague-o depois): ele não deve ser commitado.
9. **Confira o feed de atualização:**
   ```
   curl -sL https://github.com/paulozaneripe/orquestra/releases/latest/download/latest.yml | head -1
   ```
   Deve mostrar `version: 0.1.13`.

Se a tag não bater com `desktop/package.json`, o workflow falha logo no começo: corrija a versão, apague a tag
(`git tag -d` e `git push origin :refs/tags/v0.1.13`) e crie de novo.

---

## 8. Armadilhas conhecidas

- **`npm run dist` precisa do app fechado** (o instalador substitui o executável em uso). O script
  `ensure-app-closed.mjs` aborta se ele estiver aberto.
- **CI usa Node 22**: com o Node 26, a extração do binário do Electron no `npm ci` sai incompleta.
- **Área de transferência no Electron:** `navigator.clipboard.write` trava ou falha em silêncio. Use o IPC do processo
  principal (`clipboard.write` e `webContents.copyImageAt`, expostos em `coreClient`).
- **E2E com o núcleo antigo:** se um teste novo falha por um método ou campo "inexistente", provavelmente faltou
  `npm run core:build`.
- **Estado "respondendo" no E2E:** em conversas de fila, o rótulo "Respondendo" só aparece na barra lateral; use a
  visibilidade do `stop-button`.
- **Modelos do Codex:** a lista vem de `codex debug models` com o `CODEX_HOME` do app. O servidor da OpenAI só entrega
  os modelos novos para CLIs novas: se faltar modelo, atualize a CLI do Codex antes de procurar bug no app.
- **Cópias isoladas:** os agentes depois do Planejador trabalham em worktrees (`.orquestra/...`) abertas a partir do
  bloco ```` ```repositories ```` do plano (ou da resolução de um bloqueio). Um repositório fora desse bloco não ganha
  cópia.
- **Windows segura pastas:** processos (build, terminal, Explorer) podem prender a pasta de uma cópia; o fechamento
  já trata a pasta que o git removeu, mas evite criar testes que dependam de apagar pastas em uso.

---

## 9. Checklist antes de entregar

- [ ] `cargo test` e `cargo clippy` em `core/` sem falhas nem avisos novos
- [ ] Linhas novas do Rust com até ~140 colunas
- [ ] `npx tsc --noEmit` e `npm run -s format:check` em `desktop/`
- [ ] E2E dos fluxos tocados (depois de `npm run core:build` e `npm run -s build`), e um teste novo para o
      comportamento novo
- [ ] Textos novos em pt-BR e en
- [ ] Nenhuma chave persistida renomeada; nada do trabalho do dono no repositório
- [ ] Entrada no `desktop/src/changelog.json` quando a mudança for para a próxima versão
- [ ] Commit só com o pedido do dono
