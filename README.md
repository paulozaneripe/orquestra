<div align="center">

# 🎼 Orquestra

**Um app desktop que orquestra agentes de IA como uma equipe de desenvolvimento.**

Você descreve a tarefa; um Planejador divide o trabalho, um Desenvolvedor implementa, um Testador confere, um painel
de juízes com LLMs diferentes debate até chegar a um veredito e um Publicador faz o commit, o push e abre o MR.

![Electron](https://img.shields.io/badge/Electron-33-47848F?logo=electron&logoColor=white)
![React](https://img.shields.io/badge/React-18-61DAFB?logo=react&logoColor=black)
![Mantine](https://img.shields.io/badge/Mantine-7-339AF0?logo=mantine&logoColor=white)
![TypeScript](https://img.shields.io/badge/TypeScript-5.7-3178C6?logo=typescript&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2021-000000?logo=rust&logoColor=white)
![SQLite](https://img.shields.io/badge/SQLite-FTS5-003B57?logo=sqlite&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-11-0078D4?logo=windows&logoColor=white)
[![Release](https://img.shields.io/github/v/release/paulozaneripe/orquestra?label=vers%C3%A3o)](https://github.com/paulozaneripe/orquestra/releases/latest)
[![CI](https://github.com/paulozaneripe/orquestra/actions/workflows/ci.yml/badge.svg)](https://github.com/paulozaneripe/orquestra/actions/workflows/ci.yml)

<img src="docs/screenshots/fila-em-andamento.png" alt="Fila de agentes em andamento no chat, com o painel da fila aberto" width="900">

**[⬇️ Baixar o instalador para Windows](https://github.com/paulozaneripe/orquestra/releases/latest)**

<sub>🇺🇸 The app is available in English (it follows the Windows language). This README is in Portuguese.</sub>

</div>

---

## Sumário

- [O que é o Orquestra](#o-que-é-o-orquestra)
- [Funcionalidades](#funcionalidades)
- [Arquitetura](#arquitetura)
- [Tecnologias](#tecnologias)
- [Instalação](#instalação)
- [Como rodar](#como-rodar)
- [Roteiro](#roteiro)
- [Documentação](#documentação)

---

## O que é o Orquestra

Assistentes de IA costumam ser **uma conversa com um modelo só**. O Orquestra trata a IA como uma **equipe**: cada
agente tem um papel, um modelo e um nível de esforço próprios, e o trabalho passa de um para o outro numa
**fila de orquestração**, com você aprovando os pontos importantes.

```mermaid
flowchart TD
    U([Você]) --> P[🧭 Planejador]
    P -->|plano| A{Você aprova?}
    A -->|ajuste| P
    A -->|sim| D[💻 Desenvolvedor]
    D -->|bloqueio| P
    D --> T[🧪 Testador]
    T -->|reprovou| D
    T --> R[⚖️ Revisor<br/>painel de juízes]
    R -->|reprovou| D
    R -->|aprovou| B{Publicar?}
    B -->|sim| PB[🚀 Publicador<br/>commit, push e MR]
    PB --> F([✅ Publicada])
```

- **Sem chave de API:** os modelos rodam pelas **CLIs oficiais** (Claude Code e Codex CLI), com a **assinatura** que
  você já tem do Claude ou do ChatGPT. Cada CLI tem um login só do Orquestra, separado do terminal: nas configurações
  aparece a conta conectada (e-mail e plano) e dá para trocar de conta sem mexer no login de lá.
- **Vários LLMs juntos:** um agente pode usar Claude e outro GPT. No painel de juízes, até 5 modelos diferentes
  avaliam a mesma entrega e **debatem entre si**.
- **Feito para o dia a dia de desenvolvimento:** os agentes leem a tarefa no YouTrack, alteram o código numa cópia
  isolada do repositório, rodam os testes e publicam (commit assinado, push, MR no GitLab ou pull request no GitHub e
  comentário na tarefa), com
  a sua aprovação onde você quiser.

> [!NOTE]
> As capturas abaixo foram feitas com o **Eco (local)**, um provedor de demonstração que responde sem rede e sem gastar
> nada. Ele só existe no modo de teste (capturas e testes E2E); quem usa o app conversa com o Claude e o GPT pelas CLIs.
> A captura da aprovação de ferramenta é de uma conversa real com o Claude Haiku.

---

## Funcionalidades

### 🎼 Filas de orquestração

| Plano aguardando sua aprovação | Veredito do painel de juízes |
|:---:|:---:|
| <img src="docs/screenshots/plano-aguardando-aprovacao.png" alt="Plano aguardando aprovação"> | <img src="docs/screenshots/veredito-do-painel.png" alt="Veredito do painel"> |
| **Bloqueio aguardando sua resposta** | **Acompanhar execuções** |
| <img src="docs/screenshots/bloqueio-aguardando.png" alt="Bloqueio aguardando resposta"> | <img src="docs/screenshots/acompanhar-execucoes.png" alt="Painel Acompanhar execuções"> |

- **Fila Padrão:** Planejador → Desenvolvedor → Testador → Revisor → Publicador. A composição dela é travada; dá para
  mudar só como ela anda.
- **Como a fila anda**, escolhido em cada fila:
  - **Aprovação do plano:** nunca, só se o Planejador tiver dúvidas, ou sempre. Com a parada, você aprova, pede um
    ajuste ou descarta.
  - **Publicação:** automática, ao clicar em **Publicar**, ou aprovando cada passo (o MR e o comentário na tarefa).
- **Voltas ao Desenvolvedor:** se o Testador ou o painel reprovar, o trabalho volta com o motivo, no máximo 2 vezes.
- **Bloqueios:** se o Desenvolvedor descobre algo que impede concluir, ele não entrega pela metade: o bloqueio volta ao
  agente logo antes dele (na fila Padrão, o Planejador), que decide sozinho ou pergunta a você, e a fila volta ao
  Desenvolvedor. São no máximo 2 bloqueios por execução, sem gastar as voltas.
- **Painel de juízes:** até 5 LLMs avaliam a entrega, debatem e votam. O veredito final mostra o voto de cada um.
- **Chamada direta com @** — por padrão, só o agente chamado responde. Com “@Testador rode os testes e depois siga a fila”,
  o Testador começa e os agentes seguintes continuam até o Publicador, respeitando as aprovações da aba **Paradas**.
  Os agentes posteriores ao Publicador só atuam após a confirmação da publicação.
- **Publicador:** faz o commit, o push e abre o MR em rascunho, atribuído a você, e comenta na tarefa do YouTrack. Quem
  vem depois dele na fila só atua com o MR confirmado; sem MR, a publicação vira falha, com o botão **Publicar de novo**.
  Sem repositório vinculado, o Publicador avisa que não há nada a publicar e encerra a fila. Para criar um
  repositório privado, peça ao **@Publicador** no chat e confirme a operação da integração GitHub ou GitLab.
  A criação não envia os arquivos da tarefa nem abre um MR.
- **Retomada:** se um agente falha, **Continuar** refaz a parte dele (dá para trocar o LLM ali mesmo). Com a fila
  parada, **Para:** manda a mensagem a um agente, que segue a fila ou volta para onde ela estava. A escolha fica gravada
  na conversa e vale nas próximas mensagens, até escolher outro agente ou o pedido novo.
- **Fila à esquerda da conversa:** os agentes em círculos, com a borda dizendo como cada um está (concluiu, reprovou,
  atuando, esperando você, parado). O painel ao lado mostra o resultado de cada um e os repositórios.
- **Decisões no chat** — o Orquestrador mostra perguntas, aprovações, bloqueios e opções de recuperação na conversa.
  Para esclarecer um pedido, clique em uma opção ou escreva a resposta. Com uma opção em foco, use as setas e Enter.
  As confirmações de início e publicação têm botões próprios. As decisões anteriores ficam no histórico sem controles ativos.
- **Acompanhar execuções:** um painel com todas as conversas de fila, uma por linha, com os agentes da execução mais
  recente, a situação e os números da conversa inteira (voltas, bloqueios, votos do painel, tokens e duração). Filtra
  por Andando, Esperando você, Concluídas e Paradas; clicar na linha abre a conversa.
- **Notificações:** som e aviso do Windows quando um agente conclui ou falha, quando a fila inteira termina e quando o
  chat livre responde, cada um com o seu som.

### 🤖 Agentes e filas personalizados

| Criar uma fila | Juízes do Revisor |
|:---:|:---:|
| <img src="docs/screenshots/criar-fila.png" alt="Criar fila" width="420"> | <img src="docs/screenshots/painel-de-juizes.png" alt="Painel de juízes" width="420"> |
| **LLM global dos agentes** | **Instruções adicionais** |
| <img src="docs/screenshots/llm-global.png" alt="LLM global" width="420"> | <img src="docs/screenshots/instrucoes-adicionais.png" alt="Instruções adicionais" width="420"> |

- **Agentes padrão:** Assistente (chat livre), Planejador, Desenvolvedor, Testador, Revisor e Publicador.
- Crie agentes com nome, descrição, instruções (system prompt), ícone e cor.
- Monte filas arrastando os agentes, com as paradas (aprovação do plano e publicação) entre eles, numa linha do tempo. O
  núcleo valida a ordem (Planejador e Desenvolvedor vêm antes de Testador e Revisor).
- **Ou descreva no chat livre:** o **+** das filas e o aviso no **Criar fila** abrem o chat livre com o pedido começado.
  O Assistente consulta os agentes e as filas, cria os agentes que faltam e monta a fila, e também cadastra servidores
  MCP em **Integrações MCP**. As criações seguem o modo de permissão da conversa (*Ignorar permissões* cria direto, *Só
  planejar* recusa), e o cartão de aprovação mostra tudo o que vai ser criado (instruções, ordem dos agentes, comando do
  servidor). O LLM nunca recebe tokens: um servidor que precisa de um
  entra desligado, e você informa o valor e liga o servidor na tela. Essas ferramentas só existem no chat livre.
- **LLM global:** um LLM e esforço padrão para todos os agentes. Cada agente usa o global ou um específico; no Revisor, o
  global é o primeiro juiz e dá para somar juízes extras. Na conversa, **LLMs dos agentes** troca o de cada um ali mesmo.
- **Instruções adicionais** nos agentes padrão, somadas às instruções de cada um, que continuam valendo. Todo agente pode
  usar qualquer ferramenta; para limitar, escreva isso nas instruções adicionais.
- **AGENTS.md** global ou por provedor, com editor e pré-visualização.

### 🧠 Provedores, modelos e esforço

| Modelos e níveis de esforço | Conexão pelas CLIs |
|:---:|:---:|
| <img src="docs/screenshots/seletor-de-modelo.png" alt="Seletor de modelo e esforço" width="400"> | <img src="docs/screenshots/provedores.png" alt="Provedores" width="480"> |

- **Claude Code** e **Codex CLI** rodando sem tela, com saída estruturada e cancelamento.
- **Entrar** e **Testar conexão** direto do app. O Codex usa um login próprio, separado do seu terminal.
- **Esforço descoberto automaticamente:** os níveis de cada modelo são lidos das próprias CLIs. Se um LLM ganhar
  um nível novo amanhã, ele aparece sem mudar o código.
- Ao fechar o app, nenhum processo das CLIs fica para trás (Job Object do Windows).

### 💬 Chat completo

| Formatos ricos | Anexos |
|:---:|:---:|
| <img src="docs/screenshots/formatos-do-chat.png" alt="Formatos do chat"> | <img src="docs/screenshots/anexos.png" alt="Anexos"> |

- Markdown com tabelas, **fórmulas** entre `$$` (KaTeX), **código** com destaque (Shiki), **diagramas** (Mermaid e Graphviz),
  **gráficos** (ECharts) e cartões de pergunta que o agente envia para você responder.
- **Anexos** de imagens, PDFs e arquivos de texto, inclusive arrastando para a janela.
- **Histórico** em SQLite: busca de texto completo, renomear, excluir e conversas longas carregadas aos poucos.
- Streaming das respostas e botão de parar. Embaixo da resposta em andamento, uma linha mostra há quanto tempo a IA trabalha, os tokens gerados (no Claude Code) e o que ela está fazendo (pensando, lendo um arquivo, rodando um comando).
- **Fila de mensagens:** o que você envia enquanto a IA trabalha (no chat livre ou numa fila de agentes) fica numa fila
  acima do campo e sai sozinho quando a resposta termina, uma mensagem por vez. **Enviar agora** interrompe a resposta e
  manda na hora; editar devolve o texto ao campo. Se a resposta for interrompida, falhar ou a execução parar esperando você
  (plano, bloqueio), a fila só sai com Enviar agora.

### 🔌 Ferramentas e aprovações

<img src="docs/screenshots/aprovacao-de-ferramenta.png" alt="Aprovação de um comando no chat" width="760">

- O núcleo é a **central de MCP**: sobe um servidor MCP local e o entrega ao Claude Code e ao Codex a cada resposta,
  com um token que vale só enquanto a resposta dura.
- **GitLab:** ferramentas próprias sobre a API REST v4 (projetos, merge requests, diff, threads, pipelines e arquivos
  do repositório). **GitHub** (github.com ou Enterprise Server): as mesmas ferramentas, com o prefixo `github_`, sobre a
  API REST e o GraphQL (pull requests, threads de revisão, execuções do Actions e arquivos). **YouTrack:** as
  ferramentas do servidor MCP do próprio YouTrack.
- **Tokens do GitHub por proprietário.** Em Configurações → Integrações → GitHub, mantenha a conexão padrão
  e use **Adicionar token** para cadastrar uma conta ou organização. Para `empresa/app`, o Orquestra procura
  `empresa` sem diferenciar maiúsculas de minúsculas. Projetos sem um proprietário cadastrado e consultas gerais
  usam o token padrão. O teste confirma a autenticação do token. O acesso a cada repositório e a autorização
  para abrir PRs dependem das permissões no GitHub. Os tokens ficam no cofre do sistema.
- **Links no chat.** A prévia usa o texto e o endereço do link sem visitar o site. O clique abre o navegador
  padrão. O menu de contexto permite abrir o link no navegador padrão, copiar o endereço ou salvar o recurso.
- **Servidores MCP personalizados:** na aba **Integrações MCP**, qualquer servidor MCP entra pelo formulário (programa
  local por stdio, com comando, argumentos e variáveis, ou endereço HTTP streamable com cabeçalhos) ou colando o bloco
  `mcpServers` do Claude Code, do Claude Desktop ou do VS Code; com vários servidores no texto, dá para adicionar todos
  de uma vez. Os valores das variáveis e dos cabeçalhos vão para o Gerenciador de Credenciais do Windows. As ferramentas
  chegam a todos os agentes e ao chat livre como `{prefixo}_{ferramenta}`; as que o servidor marca como só leitura rodam
  direto e as demais seguem o modo da conversa como os comandos. Cada ferramenta pode ser trocada entre Leitura e Ação.
- **Arquivos e terminal:** os agentes usam as ferramentas das próprias CLIs (ler, editar, rodar comandos). Um hook nas
  duas CLIs manda cada uso para a mesma central antes de rodar, e o cartão de aprovação mostra o comando inteiro ou o diff.
- **Modo de permissão da conversa:** leituras nunca perguntam; edições, comandos, ações dos servidores personalizados e
  escritas no GitLab, no GitHub e no YouTrack seguem o modo (*Perguntar sempre*, *Aceitar edições*, *Ignorar permissões*); *Só planejar* recusa o que altera algo.
  Numa fila que publica aprovando cada passo, o MR e o comentário na tarefa pedem aprovação em qualquer modo.
- Cada chamada aparece na resposta do agente e fica no histórico: ao reabrir a conversa, as chamadas de cada resposta
  continuam lá, com o comando, o diff e o resultado. Na aba **Integrações MCP** o cartão de cada integração lista as
  ferramentas dela, com o selo Leitura ou Escrita.

### 🌿 Repositório, Git e MRs

- **Repositórios:** no passo a passo inicial (etapa opcional) ou na aba **Repositórios** das Configurações você indica
  as pastas onde estão os seus projetos; o núcleo acha os repositórios git nelas e liga cada um ao projeto do GitLab
  ou do GitHub conectado pelo remote.
- **WSL** — adicione a pasta pelo caminho do Windows, por exemplo `\\wsl.localhost\Debian\home\usuario\Projetos`
  ou `\\wsl$\Debian\home\usuario\Projetos`. O núcleo usa o Git da distribuição para localizar projetos, clonar,
  atualizar branches, montar cópias isoladas e consultar alterações. Os agentes recebem o comando WSL da pasta.
  Configure Git, acesso ao remoto e assinatura de commits na própria distribuição. O Orquestra não copia chaves
  do Windows para o Linux nem cria exceções em `safe.directory`.
- **Cópia isolada:** o Planejador escolhe no plano o(s) projeto(s) do GitLab ou do GitHub e a branch de cada um; o cartão do plano
  deixa editar a branch e a base antes de aprovar, e um projeto sem pasta local é clonado. Ao aprovar, cada projeto
  ganha uma cópia isolada (git worktree) na pasta oculta `.orquestra`, ao lado do repositório, já na branch. A próxima
  mensagem da conversa continua na mesma branch e na mesma cópia.
- **Perfil git do Orquestra:** cada host conectado tem a sua identidade (nome, e-mail, chave SSH e assinatura GPG),
  escolhida na configuração inicial. Os commits dos agentes usam a do host do remote do repositório, sem tocar no seu
  `~/.gitconfig`. Commit, título e descrição do MR seguem o padrão do seu AGENTS.md; sem padrão lá, o commit segue o
  histórico do repositório.
- **Barra da conversa:** em conversas de fila com repositórios, uma barra vertical à direita alterna entre o chat e:
  - **MRs:** os MRs (e, no GitHub, os pull requests) das branches da conversa, com threads abertas por tipo
    (bloqueantes, avisos, sugestões), a pipeline (no GitHub, as execuções do Actions) em estágios clicáveis como no GitLab, a versão do snapshot (copiável), rodar a pipeline ou o snapshot manual e
    marcar como rascunho, pronto ou fechar o MR. O ponto na barra indica a pipeline (azul rodando, verde passou,
    vermelho falhou). Se a branch da tarefa está atrás da branch alvo, o cartão diz quantos commits e **Pedir
    sincronização** leva o pedido ao chat, para o Publicador (com volta); com mais de um MR atrasado, um botão pede todos.
  - **Alterações:** o diff da cópia (ou da branch), arquivo após arquivo, com a árvore de arquivos, os selos "sem
    commit" e "novo" e a comparação entre commits. A comparação é com a versão mais nova da branch alvo, buscada no remote
    ao ler a aba (no máximo a cada 30 segundos): depois do merge do MR, sobra só o que ainda não foi commitado.
  - **Tarefa:** a ficha da tarefa do YouTrack (campos com as cores do YouTrack, descrição e comentários), com a seta que
    desce até o fim e o pedido de revisão por IA dos MRs enviados. O comentário com o resultado da revisão ("Dev IA — Code
    Review Concluído") tem o botão **Levar ao chat**: ele anexa o review ao chat como imagem, com a formatação, e põe o
    pedido de correção no campo, sem enviar.

### 🎨 Aparência e configuração inicial

| Configuração inicial | Menu de tema |
|:---:|:---:|
| <img src="docs/screenshots/configuracao-inicial.png" alt="Configuração inicial"> | <img src="docs/screenshots/temas.png" alt="Menu de tema" width="320"> |

- **8 temas:** Claro, Grafite, Dracula, One Dark, Nord, Tokyo Night, Catppuccin Mocha e GitHub Dark, trocados pelo menu
  do cabeçalho, com miniaturas.
- **Configuração inicial obrigatória**, validada pelo núcleo:
  1. **Você:** nome e cor do avatar.
  2. **Integrações:** o YouTrack e o GitLab ou o GitHub (pelo menos um dos dois), com tokens validados nas APIs e
     guardados no Gerenciador de Credenciais do Windows.
  3. **Git:** um cartão por host conectado, com nome e e-mail dos commits, chave SSH (testada no host) e GPG opcional.
     O seu `~/.gitconfig` não é alterado.
  4. **Repositórios** (opcional): as pastas dos seus projetos.
  5. **Pelo menos um LLM** conectado pela CLI.

  No cabeçalho da configuração já dá para procurar e instalar uma versão nova, trocar o idioma e trocar o tema.

### 🌐 Idioma, atalhos e atualizações

| Troca de idioma no cabeçalho | Lista de atalhos (`Ctrl+/`) |
|:---:|:---:|
| <img src="docs/screenshots/idioma.png" alt="Menu de idioma com as bandeiras do Brasil e dos Estados Unidos" width="340"> | <img src="docs/screenshots/atalhos-de-teclado.png" alt="Lista de atalhos de teclado" width="400"> |

- **Português (Brasil) e inglês:** telas, mensagens do núcleo, prompts internos e descrições das ferramentas. Os agentes
  respondem no idioma escolhido. O padrão segue o Windows (Windows em português abre em português, os demais em inglês),
  e a troca fica no botão de bandeira do cabeçalho, em Configurações > Geral e no topo da configuração inicial. O que já
  foi salvo continua no idioma em que foi escrito.
- **Atalhos de teclado:** `Ctrl+N` (nova conversa no mesmo modo), `Ctrl+Shift+O` (chat livre), `Ctrl+1…9` (filas da
  barra lateral), `Alt+↑/↓` (conversa anterior/próxima), `Ctrl+K` (busca), `Ctrl+L` (campo de mensagem),
  `Ctrl+Shift+E` (Acompanhar execuções), `Ctrl+B` (barra lateral), `Ctrl+,` (configurações) e `Ctrl+/` (lista de atalhos).
- **Instalador e atualização automática:** instalador NSIS por usuário, sem pedir administrador. O app instalado procura
  versões novas nas Releases do GitHub ao abrir e a cada 4 horas, baixa em segundo plano e oferece
  **Reiniciar e atualizar** (ou instala ao fechar). A situação aparece em Configurações > Sobre.
- **Novidades depois de atualizar:** a primeira abertura de uma versão nova mostra o que veio nela (e nas versões
  puladas), separado em novas funcionalidades, melhorias e correções. O histórico fica em Configurações > Sobre >
  **Ver novidades**.

---

## Arquitetura

O app tem duas partes que conversam por **JSON-RPC 2.0 sobre stdin/stdout**: a interface em Electron e um
**núcleo em Rust**, que é a fonte da verdade de todas as regras.

```mermaid
flowchart TB
    subgraph Desktop["🖥️ desktop/ (Electron)"]
        direction LR
        R[Renderer<br/>React + Mantine + Zustand] -->|preload<br/>contextBridge| M[Main process]
    end
    M <-->|JSON-RPC 2.0<br/>stdin / stdout| C
    subgraph Core["🦀 core/ (Rust)"]
        direction LR
        C[adapters/inbound<br/>servidor JSON-RPC] --> S[application<br/>serviços e portas]
        S --> D[domain<br/>regras puras]
        S --> O[adapters/outbound]
    end
    O --> CLI[Claude Code · Codex CLI]
    CLI -->|MCP local<br/>127.0.0.1| H[adapters/inbound<br/>servidor MCP]
    H --> S
    O --> DB[(SQLite + FTS5)]
    O --> K[Cofre do Windows]
    O --> G[git · ssh · gpg]
    O --> API[GitLab REST · MCP do YouTrack]
```

### Núcleo Rust: hexagonal pragmático

| Camada | O que faz | Exemplos |
|---|---|---|
| **domain** | Regras puras, sem dependências | conversa, agente, fila, esforço, regra de ordem das etapas |
| **application** | Casos de uso e **portas** (traits) | chat, motor da fila, central de ferramentas, catálogo de modelos, configuração inicial |
| **adapters** | Implementam as portas | servidores JSON-RPC e MCP, CLIs dos LLMs, ferramentas do GitLab e YouTrack, SQLite, cofre, git |
| **main.rs** | Composição | cria os adaptadores e injeta nos serviços |

A dependência sempre aponta para dentro: `adapters → application → domain`. Trocar um provedor ou o banco não mexe
nas regras.

### Desktop: atomic design

| Nível | Papel |
|---|---|
| **atoms** | Peças pequenas que só recebem props (ícones, selos, nome do esforço) |
| **molecules** | Combinam atoms (seletor de modelo, cartão de provedor, compositor) |
| **organisms** | Leem stores e disparam ações (barra lateral, lista de mensagens, configurações) |
| **templates / pages** | Layout e telas (chat, configuração inicial) |

Toda chamada ao núcleo passa por um único ponto, `desktop/src/core/coreClient.ts`, com os tipos espelhando o domínio Rust.

---

## Tecnologias

| Área | Tecnologias |
|---|---|
| **Interface** | Electron 33, React 18, TypeScript 5.7, Vite 5, Mantine 7, Zustand 5, Tabler Icons |
| **Conteúdo do chat** | react-markdown, Shiki, KaTeX, Mermaid, Graphviz (viz-js), ECharts, DOMPurify |
| **Núcleo** | Rust (edição 2021), Tokio, Serde, async-trait, reqwest |
| **Dados** | SQLite embutido (rusqlite, com busca FTS5), keyring (Gerenciador de Credenciais do Windows) |
| **LLMs** | Claude Code CLI (Anthropic) e Codex CLI (OpenAI), com a assinatura do usuário |
| **Empacotamento** | electron-builder (instalador NSIS) e electron-updater (Releases do GitHub) |
| **Testes** | cargo test, Playwright (E2E no Electron) e GitHub Actions (Windows) |

---

## Instalação

1. Baixe o `Orquestra-Setup-<versão>.exe` na [última Release](https://github.com/paulozaneripe/orquestra/releases/latest).
2. Rode o instalador. Ele instala só para o seu usuário, sem pedir administrador, e cria os atalhos na Área de Trabalho e
   no Menu Iniciar.
3. O instalador não tem assinatura digital, então o Windows pode mostrar **"O Windows protegeu o computador"**: clique
   em **Mais informações** e depois em **Executar assim mesmo**.
4. Na primeira abertura, a configuração inicial pede o Git, as integrações e pelo menos um LLM. Para os LLMs, instale
   a CLI do [Claude Code](https://docs.anthropic.com/en/docs/claude-code) ou do [Codex](https://github.com/openai/codex)
   e clique em **Entrar**: o login abre no navegador e fica só no Orquestra.

As versões seguintes chegam sozinhas pela atualização automática.

---

## Como rodar

### Pré-requisitos

- **Windows 10/11**
- **Node 26 LTS** (via nvm) e **npm 11**. O npm 11 bloqueia scripts de instalação; `electron` e `esbuild` já estão liberados em `allowScripts`.
- **Rust estável** (`rustup`) com a toolchain **MSVC**
- Para respostas reais, pelo menos uma CLI logada:
  [Claude Code](https://docs.anthropic.com/en/docs/claude-code) ou [Codex CLI](https://github.com/openai/codex)

### Comandos (dentro de `desktop/`)

| Comando | O que faz |
|---|---|
| `npm install` | Instala as dependências |
| `npm run core:build` | Compila o núcleo Rust e copia para `resources/core` |
| `npm run dev` | Vite com recarga automática + Electron |
| `npm start` | Build de produção e abre o app |
| `npm run dist` | Com o app fechado: gera `release/Orquestra-Setup-<versão>.exe` e o instala em silêncio (atalhos na Área de Trabalho e no Menu Iniciar) |
| `npm run release` | Gera o instalador e publica na Release do GitHub (usado pela CI, com `GH_TOKEN`) |
| `npm run format` / `format:check` | Formata ou confere o código com o prettier (opções em `.prettierrc.json`; a CI confere) |
| `npm run test:e2e` | Testes E2E do app de verdade (depois de `core:build` e `build`) |
| `npm run screenshots` | Refaz as imagens deste README em `docs/screenshots` (a da aprovação de ferramenta usa o Claude Haiku) |

### Testes

- **Núcleo:** `cargo test` dentro de `core/`.
- **E2E:** o Playwright abre o app (Electron + núcleo) com uma pasta de dados própria por teste e o provedor de demonstração,
  sem gastar tokens nem tocar no GitLab e no YouTrack. Cobrem a primeira abertura, o chat livre reaberto depois de fechar o
  app, a busca, a fila Padrão até a aprovação e a reprovação até o limite, as duas no painel Acompanhar execuções, o
  idioma (Windows em inglês e a troca gravada), os atalhos de teclado, os servidores MCP personalizados e os caminhos
  do **+** das filas e do **Criar fila** para o chat livre.
- **CI:** o GitHub Actions roda os testes do núcleo e, com o binário dele, o build e os testes E2E, a cada push na `main` e
  em pull requests, no Windows.

### Publicar uma versão

1. Escreva o que a versão traz em `desktop/src/changelog.json` (em português e inglês): é a fonte da janela de novidades
   e das notas da Release.
2. Suba a versão em `desktop/package.json` (ex.: `0.2.0`) e faça o commit.
3. Crie e envie a tag: `git tag v0.2.0` e `git push origin v0.2.0`.
4. O workflow **Release** confere a tag com a versão, gera o instalador e publica a Release no GitHub. Os apps instalados
   encontram a versão nova sozinhos.
5. As notas da Release saem do changelog: `node scripts/release-notes.mjs 0.2.0` (na pasta `desktop`).

---

## Roteiro

| Fase | Entrega | Situação |
|---|---|:---:|
| 0 · Fundação | Monorepo, núcleo Rust com JSON-RPC, interface, temas, executável | ✅ |
| Configuração inicial | Git, GitLab, YouTrack e LLM validados antes do primeiro uso | ✅ |
| 1 · Provedores reais | Claude Code e Codex pelas CLIs, modelos e esforços descobertos | ✅ |
| 2 · Persistência | Histórico em SQLite, busca, anexos e conversas longas | ✅ |
| 4 · Orquestração | Filas, aprovação do plano, voltas e painel de juízes | ✅ |
| 3 · MCP | GitLab e YouTrack como ferramentas, com aprovação de ações | ✅ |
| 5 · Repositório e Git | Agentes editam o código e rodam testes numa cópia isolada; commit, push e MR aprovados; chamadas no histórico | ✅ |
| 7 · Acabamento | Painel Acompanhar execuções, CI e testes E2E, instalador, atualização automática, atalhos e inglês | ✅ |
| Depois da 7 | Servidores MCP personalizados (stdio e HTTP com token); OAuth fica para depois | ✅ |

A ordem de execução é **1 → 2 → 4 → 3 → 5 → 7**. A antiga Fase 6 (terminais embutidos) saiu do roteiro:
os agentes já rodam nas CLIs, e trabalhar no repositório passou para a Fase 5.

---

## Documentação

A análise completa (requisitos, arquitetura, protocolo JSON-RPC, riscos, roteiro e o diário de decisões) está em
[`docs/analise-orquestra.pdf`](docs/analise-orquestra.pdf). Ela é gerada por
[`docs/gerar_analise.py`](docs/gerar_analise.py).

Para continuar o desenvolvimento com outra IA (Codex, Gemini...), o [`docs/guia-para-llms.md`](docs/guia-para-llms.md)
reúne o mapa do código, as regras do projeto, os testes e o passo a passo para publicar uma versão.

```
orquestra/
├── core/        núcleo Rust (domain, application, adapters)
├── desktop/     app Electron + React (atomic design)
└── docs/        análise em PDF e capturas de tela
```
