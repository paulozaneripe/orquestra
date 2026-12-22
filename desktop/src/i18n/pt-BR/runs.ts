/** Textos da área "runs" (ver i18n/index.ts): filas, execuções e agentes. */
export const runs = {
  removedAgent: 'Agente removido',
  deletedQueue: 'Fila excluída',
  /** Nome de quem atua quando o agente não existe mais. */
  someAgent: 'O agente',
  confirmDelete: 'Confirmar exclusão',

  /** Nome de cada etapa na tela. */
  steps: {
    plan: 'Plano',
    implementation: 'Implementação',
    test: 'Testes',
    contribution: 'Contribuição',
    judgeReview: 'Avaliação',
    judgeDebate: 'Debate',
    verdict: 'Veredito do painel',
    delivery: 'Publicação',
    blockerResolution: 'Bloqueio',
  },
  verdicts: { approved: 'Aprovado', rejected: 'Reprovado' },

  /** Situação da execução, em texto curto. */
  status: {
    running: 'Em andamento',
    awaitingPlanApproval: 'Plano aguardando aprovação',
    approved: 'Aprovada',
    rejected: 'Reprovada',
    completed: 'Concluída',
    cancelled: 'Cancelada',
    failed: 'Falhou',
    delivered: 'Publicada',
    awaitingBlockerAnswer: 'Bloqueio aguardando sua resposta',
    blocked: 'Bloqueada',
    awaitingStepApproval: 'Resultado aguardando aprovação',
    awaitingRecovery: 'Aguardando sua decisão sobre o problema',
  },
  awaitingPublication: 'Pronta para publicar',
  statusText: {
    acting: (name: string) => `${name} atuando`,
    awaitsYourAnswer: (name: string) => `${name} aguarda sua resposta`,
    awaitsYourApproval: (name: string) => `${name} aguarda sua aprovação`,
    awaitsYourDecision: 'O Orquestrador aguarda sua decisão',
  },

  /** O que cada agente fez na execução, por extenso. */
  agentProgress: {
    analyzingBlocker: 'analisando o bloqueio',
    running: 'executando',
    awaitsPlanApproval: 'aguarda a aprovação do plano',
    awaitsBlockerAnswer: 'aguarda sua resposta ao bloqueio',
    awaitsResultApproval: 'aguarda a aprovação do resultado',
    awaitsRecovery: 'aguarda sua decisão sobre quem refaz',
    stoppedAtBlocker: 'parou num bloqueio',
    failed: 'falhou',
    notReached: 'não chegou',
    stopped: 'parou',
    publicationUnfinished: 'a publicação não terminou',
    rejected: 'reprovou',
    approved: 'aprovou',
    completed: 'concluiu',
    sentBlocker: 'mandou um bloqueio',
    rejectedInRound: (round: number) => `reprovou na volta ${round}`,
    waiting: 'aguardando',
    actsOnPublish: 'atua ao publicar',
    actsAfterPublication: 'atua depois da publicação',
    outsideRequest: 'fora deste pedido',
  },

  /** Situação da cópia isolada de cada repositório. */
  workCopy: {
    pending: { label: 'Cópia a abrir', tooltip: 'A cópia isolada abre quando a fila passa do Planejador.' },
    open: { label: 'Cópia aberta', tooltip: 'Os agentes trabalham nesta cópia (git worktree), na branch da tarefa.' },
    removed: { label: 'Cópia removida', tooltip: 'Sem alterações pendentes, a cópia saiu; a branch continua no repositório.' },
    keptWithChanges: {
      label: 'Cópia mantida',
      tooltip: 'A cópia ficou porque tem alterações sem commit. A próxima execução nesta branch continua nela.',
    },
  },

  /** Filtros do painel Acompanhar execuções. */
  activityFilters: {
    all: { label: 'Todas', description: 'Todas as conversas de fila.' },
    running: { label: 'Andando', description: 'Um agente está atuando agora.' },
    waitingForUser: { label: 'Esperando você', description: 'Aprovar o plano ou um resultado, responder a um bloqueio ou publicar.' },
    done: { label: 'Concluídas', description: 'Todos os agentes terminaram (publicada, ou sem nada a publicar).' },
    stopped: { label: 'Paradas', description: 'Reprovadas, bloqueadas, canceladas ou com falha.' },
  },

  counters: {
    round: (count: number) => `volta ${count}`,
    blocker: (count: number) => `bloqueio ${count}`,
  },

  queueRail: {
    ariaLabel: 'Fila da conversa',
    roundTooltip: 'Voltas para refazer depois de uma reprovação',
    blockersTooltip: 'Bloqueios que o Desenvolvedor mandou para trás',
    openDetails: 'Ver os detalhes da fila',
    closeDetails: 'Fechar os detalhes da fila',
  },

  actionStrip: {
    changeModel: 'Trocar LLM',
    failedTitle: (name: string) => `${name} falhou`,
    failedHint: 'troque o LLM, se precisar, e continue de onde parou',
    planReady: 'Plano pronto',
    noRepository: 'sem repositório',
    repositoriesCount: (count: number) => (count === 1 ? '1 repositório' : `${count} repositórios`),
    branchesCount: (count: number) => (count === 1 ? '1 branch' : `${count} branches`),
    editBranch: 'Editar a branch e a base',
    editBranchAria: (summary: string) => `Editar a branch e a base: ${summary}`,
    emptyBranch: 'branch vazia',
    noLocalFolder: 'sem pasta local',
    discard: 'Descartar',
    blockerTitle: 'Bloqueio',
    blockerNeedsAnswer: (name: string) => `${name} precisa da sua resposta: escreva abaixo`,
    dismiss: 'Encerrar',
    retryTitle: 'A publicação não terminou',
    retryHint: 'publicar de novo retoma o commit, o push, o MR e o comentário',
    approvedTitle: 'Trabalho aprovado',
    approvedHint: 'revise as alterações na cópia antes de publicar',
    deliverTooltip: (asksApproval: boolean) =>
      `O Publicador faz commit e push da branch, abre o MR em rascunho e comenta no YouTrack (${
        asksApproval ? 'pede sua aprovação' : 'conforme o modo de permissão'
      })`,
    publish: 'Publicar',
    publishAgain: 'Publicar de novo',
  },

  overview: {
    panelVotes: (approved: number, rejected: number) => `painel ${approved} a ${rejected}`,
    tokens: (count: string) => `${count} tokens`,
    updated: (date: string) => `atualizada ${date}`,
    agentsAria: 'Agentes da execução',
    loadError: (error: string) => `Não foi possível ler as execuções: ${error}`,
    emptyAll: 'As conversas de fila aparecem aqui assim que a primeira execução começar.',
    emptyFiltered: 'Nenhuma conversa nesta situação.',
    pageSize: (size: number) => `${size} por página`,
    pageSizeAria: 'Execuções por página',
    range: (first: number, last: number, total: number) => `${first}–${last} de ${total}`,
  },

  repositories: {
    withoutFolder: 'Sem pasta local e sem pasta raiz para clonar: indique uma em Configurações > Repositórios.',
    willClone: (path: string) => `Será clonado em ${path}`,
    openCopy: 'Abrir a cópia no Explorer',
    openCopyAria: (project: string) => `Abrir a cópia de ${project}`,
    branchRequired: 'Informe a branch',
    branchAria: (project: string) => `Branch de ${project}`,
    basePlaceholder: 'Principal do remote',
    baseAria: (project: string) => `Branch base de ${project}`,
    baseDescription: 'Base, se a branch for nova',
  },

  resumeRecipient: {
    /** Como a execução segue depois do agente escolhido, no menu e na etiqueta. */
    after: {
      followQueue: { label: 'Seguir a fila', description: 'Os agentes seguintes atuam depois dele.', badge: 'segue a fila' },
      returnToPrevious: {
        label: 'Voltar a onde a fila estava',
        description: 'Só ele atua; quem já atuou não atua de novo.',
        badge: 'e volta',
      },
      resolveBlocker: {
        label: 'Resolver o bloqueio',
        description: 'Ele atua com a sua mensagem; depois o Desenvolvedor retoma a implementação.',
        badge: 'resolve o bloqueio',
      },
    },
    ariaLabel: 'Para quem vai a mensagem',
    to: (name: string, badge: string) => `Para: ${name} · ${badge}`,
    resumesAt: 'A fila retoma no agente escolhido',
    afterAgent: (name: string) => `Depois de ${name}`,
  },

  /** Escolha automática: o LLM do Orquestrador decide quem atende cada pedido. */
  autoRouting: {
    automatic: 'Automático',
    automaticDescription: 'O LLM do Orquestrador lê o pedido e escolhe quem atende.',
    withoutChangingFiles: 'sem alterar arquivos',
    identifying: 'Identificando quem deve atender…',
    chosen: (label: string) => `Escolha automática: ${label}`,
    clarifyTitle: 'Antes de começar',
    confirmTitle: (label: string) => `Escolha automática: ${label}`,
    confirmDescription: 'Este pedido altera arquivos. Começar?',
    start: 'Começar',
    failedTitle: 'A escolha automática não deu certo',
    chooseAgent: 'Escolher agente',
    retry: 'Tentar de novo',
    cancel: 'Cancelar',
  },

  /** Quem atende um pedido novo: a fila inteira ou uma parte dela (só um agente ou do início até ele). */
  requestScope: {
    newRequest: 'Pedido novo',
    wholeQueue: 'Fila inteira',
    wholeQueueDescription: 'Todos os agentes do pedido, do início ao fim.',
    to: (label: string) => `Para: ${label}`,
    toAgent: (name: string, badge: string) => `Para: ${name} · ${badge}`,
    chooseAgent: 'Ou só uma parte da fila',
    reachOf: (name: string) => `Com ${name}`,
    reach: {
      onlyAgent: {
        label: 'Só ele',
        description: 'Só ele atua (com o Planejador antes, se a conversa ainda não tem onde trabalhar). Sem commit nem publicação.',
        badge: 'só ele',
      },
      upToAgent: {
        label: 'Até ele',
        description: 'A fila anda do início até ele e para. Sem commit nem publicação.',
        badge: 'até ele',
      },
    },
  },

  queueFlow: {
    planApprovalLabel: 'Aprovação do plano',
    /** Opções de aprovação do plano: o nome e a frase de apoio. */
    planApproval: {
      never: {
        label: 'Nunca solicitar',
        description: (next: string) => `O próprio Planejador resolve as dúvidas do plano e segue para ${next}`,
      },
      whenInDoubt: {
        label: 'Solicitar se houver dúvidas',
        description: (next: string) => `Só espera você se houver dúvidas; senão, segue para ${next}`,
      },
      always: {
        label: 'Sempre solicitar',
        description: (next: string) => `Espera o seu OK antes de seguir para ${next}`,
      },
    },
    /** A aprovação do plano numa frase, para a apresentação da fila na conversa vazia. */
    planApprovalSentence: {
      never: 'O plano segue para a implementação sem a sua aprovação',
      whenInDoubt: 'Você aprova o plano só quando ele tiver dúvidas',
      always: 'Você aprova o plano antes da implementação',
    },
    publication: {
      automatic: { label: 'Automática', description: () => 'Não espera você para começar a publicar' },
      onClick: {
        label: 'Ao clicar em Publicar',
        description: () => 'Espera o seu clique antes de publicar',
      },
      approveEachStep: {
        label: 'Aprovar cada passo',
        /** Sem o YouTrack conectado não há comentário na tarefa: a frase fala só do MR. */
        description: (commentsOnTask: boolean): string =>
          commentsOnTask ? 'O MR e o comentário só saem depois do seu OK' : 'O MR só sai depois do seu OK',
      },
    },
    publicationNote: (commentsOnTask: boolean): string =>
      commentsOnTask
        ? 'Fora de "Aprovar cada passo", abrir o MR e comentar no YouTrack seguem o modo de permissão da conversa.'
        : 'Fora de "Aprovar cada passo", abrir o MR segue o modo de permissão da conversa.',
    resultApprovalNote:
      'Vale quando o agente termina bem ou com dúvidas; reprovação e bloqueio seguem "Quando der errado". As permissões das ferramentas continuam valendo.',
    /** Opções de aprovação do resultado de um agente: o nome e a frase de apoio. */
    resultApproval: {
      never: {
        label: 'Nunca solicitar',
        description: (next: string | null) =>
          next ? `Segue direto para ${next}, mesmo com dúvidas` : 'Termina a execução, mesmo com dúvidas',
      },
      whenInDoubt: {
        label: 'Solicitar se houver dúvidas',
        description: (next: string | null) =>
          next
            ? `Só espera você se houver dúvidas; senão, segue para ${next}`
            : 'Só espera você se houver dúvidas; senão, termina a execução',
      },
      always: {
        label: 'Sempre solicitar',
        description: (next: string | null) =>
          next ? `Espera o seu OK antes de seguir para ${next}` : 'Espera o seu OK antes de terminar a execução',
      },
    },
    recoveryNote:
      'Vale quando um agente reprova ou bloqueia. Quando ele termina bem ou com dúvidas, vale a aprovação do resultado de cada agente.',
    /** O que a fila faz quando algo dá errado: o nome e a frase de apoio, com um exemplo. */
    recovery: {
      orchestrator: {
        label: 'Deixar o Orquestrador resolver',
        description: 'Ele lê o motivo e escolhe quem refaz. Ex.: o Revisor reprova a arquitetura e o trabalho volta ao Planejador.',
      },
      askFirst: {
        label: 'Perguntar antes de continuar',
        description: 'Ele sugere quem refaz e a fila espera você decidir.',
      },
    },
    /** Quantas vezes o Orquestrador manda refazer sem o usuário, com a trilha até a fila esperar por ele. */
    unattendedReturns: {
      label: 'Quantas vezes refazer sem chamar você',
      description: 'Conta as reprovações e os bloqueios seguidos. Recomeça quando você participa.',
      decrease: 'Diminuir',
      increase: 'Aumentar',
      redo: 'Refaz',
      youDecide: 'Você decide',
    },
  },

  /** Cartão do problema que a fila espera ("Quando der errado"), logo abaixo da reprovação ou do bloqueio. */
  recoveryDecision: {
    title: 'Aguardando sua decisão',
    rejected: (name: string) => `${name} reprovou.`,
    blocked: (name: string) => `${name} encontrou um bloqueio.`,
    suggests: (name: string) => `O Orquestrador sugere: ${name}`,
    noSuggestion: 'O Orquestrador não sugeriu ninguém',
    followSuggestion: (name: string) => `Seguir a sugestão (${name})`,
    chooseAnother: 'Escolher outro agente',
    chooseAgent: 'Escolher quem refaz',
    end: 'Encerrar',
    hint: (name: string) => `Ou escreva abaixo para orientar ${name}.`,
  },

  /** Cartão da decisão sobre um resultado que a fila espera, logo abaixo dele na conversa. */
  stepDecision: {
    title: 'Aguardando sua decisão',
    hint: (name: string) => `o resultado de ${name} só segue com o seu OK.`,
    questionHint: (name: string) => `${name} tem uma pergunta: responda no cartão acima ou escreva abaixo.`,
    approve: 'Aprovar resultado',
    requestAdjustment: 'Solicitar ajuste',
    end: 'Encerrar execução',
  },

  /** LLMs dos agentes: o resumo da fila, os campos do editor e o catálogo. */
  models: {
    sourceGlobal: 'Global',
    sourceSpecific: 'Específico',
    sourceUseGlobal: 'Usar o global',
    modelOf: (name: string) => `LLM de ${name}`,
    changeError: (name: string) => `Não foi possível trocar o LLM de ${name}`,
    removeJudge: 'Remover juiz',
    removeJudgeAria: (index: number, name: string) => `Remover o juiz ${index} de ${name}`,
    addJudge: 'Adicionar juiz',
    judges: 'Juízes',
    globalModel: 'LLM global',
    agentsModels: (count: number) => (count === 1 ? 'LLM do agente' : `LLMs dos ${count} agentes`),
    queueAgents: 'Agentes da fila',
    globalNamed: (label: string) => `Global · ${label}`,
    noEffortAdjust: 'Sem ajuste',
    chooseModel: 'Escolha o LLM',
    effort: 'Esforço',
    globalEffortAria: 'Esforço do LLM global',
    effortOf: (name: string) => `Esforço de ${name}`,
    withGlobal: (name: string) => `${name} · global`,
    clearModel: 'Limpar LLM',
    notDefinedYet: 'Ainda não definido',
    judgePanelDescription: (maxJudges: number, hasFixedJudge: boolean) =>
      hasFixedJudge
        ? `Até ${maxJudges} modelos; o primeiro é o LLM global. Cada um avalia a implementação e depois eles debatem até um veredito.`
        : `Até ${maxJudges} modelos. Cada um avalia a implementação e depois eles debatem até um veredito.`,
    chooseJudges: 'Escolha os modelos juízes',
    fixedJudgeTooltip: 'O LLM global é o primeiro juiz; troque em Configurações › Agentes',
    model: 'Modelo',
    llm: 'LLM',
    globalSummary: (label: string) => `LLM global, ${label}.`,
    globalNotDefined: 'O LLM global ainda não foi definido: escolha em Configurações › Agentes ou use um específico.',
  },

  agents: {
    configure: 'Configurar agente',
    edit: 'Editar agente',
    /** Aviso da fila com agentes sem LLM (o mesmo texto da recusa do núcleo). */
    missingGlobal: 'Defina o LLM global dos agentes para usar esta fila.',
    missingGlobalAndSpecific: (agents: string) => `Defina o LLM global dos agentes e o LLM ${agents} para usar esta fila.`,
    missingSpecific: (agents: string) => `Defina o LLM ${agents} para usar esta fila.`,
    oneAgent: (name: string) => `do agente ${name}`,
    manyAgents: (names: string[]) => `dos agentes ${names.slice(0, -1).join(', ')} e ${names[names.length - 1]}`,
  },

  queueEditor: {
    nameAria: 'Nome da fila',
    namePlaceholder: 'Nome da fila',
    newNamePlaceholder: 'Nome da nova fila',
    lockedName: (name: string) => `Fila ${name}`,
    rename: 'Renomear fila',
    lockedNotice: 'A equipe e a ordem da fila padrão são fixas. Para mudar, duplique a fila.',
    /** Abas do editor. */
    tabs: { team: 'Equipe', stops: 'Paradas', recovery: 'Quando der errado' },
    stopsHint: 'Quando a fila espera você.',
    noStops: 'Esta fila não tem paradas: ela não tem Planejador, agentes com resultado para aprovar nem Publicador.',
    duplicate: 'Duplicar fila',
    copyName: (name: string) => `${name} (cópia)`,
    hint: 'Arraste para ordenar. O Publicador só atua ao publicar, e quem vem depois dele, só com o MR confirmado.',
    addAgent: 'Adicionar agente',
    allAgentsInQueue: 'Todos os agentes já estão na fila',
    createAgent: 'Criar agente',
    deleteQueue: 'Excluir fila',
    createQueue: 'Criar fila',
    editAria: (name: string) => `Editar fila ${name}`,
    createAria: 'Criar fila de orquestração',
    describeBanner: 'Prefere descrever? A IA monta a fila e os agentes pelo chat livre.',
    describeOpen: 'Abrir chat livre',
    /** Começo do pedido no chat livre: o usuário completa com o propósito da fila. */
    describePrompt: 'Crie uma fila de orquestração para ',
    moveAria: (name: string) => `Mover ${name}. Arraste ou use as setas.`,
    removeFromQueue: 'Remover da fila',
    removeFromQueueAria: (name: string) => `Remover ${name} da fila`,
    previewBanner: 'Prévia do Assistente: nada foi criado ainda. Ajuste o que quiser e aprove.',
    previewAria: (name: string) => `Prévia da fila ${name}`,
    approveCreation: 'Aprovar criação',
    previewGone: 'O Assistente não espera mais esta aprovação: a fila não foi criada.',
  },

  agentEditor: {
    name: 'Nome',
    namePlaceholder: 'Documentador',
    description: 'Descrição',
    descriptionPlaceholder: 'Documenta o que foi implementado',
    phase: 'Fase',
    phaseDescription: 'Só confere a posição na fila; o que o agente faz vem das instruções.',
    phases: {
      free: { label: 'Livre', description: 'Em qualquer lugar da fila' },
      preparation: { label: 'Preparação', description: 'Antes do desenvolvimento, como o Planejador' },
      development: { label: 'Desenvolvimento', description: 'Tudo que envolve implementação' },
      validation: { label: 'Validação', description: 'Tudo que confere o que foi implementado' },
      postDelivery: { label: 'Pós-entrega', description: 'Depois do Publicador, com o MR confirmado' },
    },
    instructions: 'Instruções',
    instructionsDescription: 'O que o agente faz e como deve agir. Vira a instrução de sistema enviada ao modelo.',
    instructionsPlaceholder: 'Você é um redator técnico: documente o que foi implementado, com exemplos de uso e impactos.',
    icon: 'Ícone',
    color: 'Cor de fundo',
    deleteAgent: 'Excluir agente',
    createAgent: 'Criar agente',
    editTitle: (name: string) => `Editar ${name}`,
    builtInBadge: 'Agente padrão',
    singleJudge: 'Com um só juiz não há debate: a revisão vira a opinião de um modelo.',
    singleJudgeAddOne: 'Adicione mais um juiz para haver debate.',
    singleJudgeChooseMore: 'Escolha dois ou mais.',
    /** Aviso do Testador, em volta do nome "Claude" em negrito. */
    testerVisualBefore: 'Com um modelo ',
    testerVisualAfter:
      ', o Testador ganha o teste visual: abre o Chrome, navega pelo que foi implementado e anexa capturas como evidência para os juízes do Revisor.',
    extraInstructions: 'Instruções adicionais',
    extraInstructionsDescription: 'Somadas às instruções padrão do agente, que continuam valendo.',
    extraInstructionsPlaceholder: 'Ex.: escreva os planos em tópicos curtos e sempre cite os arquivos afetados.',
    maxCharacters: (max: number) => `No máximo ${max} caracteres.`,
    showRoleInstructions: 'Ver as instruções padrão',
    hideRoleInstructions: 'Ocultar as instruções padrão',
  },

  /** Rótulos dos símbolos e das cores do selo dos agentes (as chaves são as persistidas). */
  agentAppearance: {
    glyphs: {
      message: 'Conversa',
      check: 'Planejamento',
      code: 'Código',
      search: 'Revisão',
      'chart-bar': 'Análise',
      'test-pipe': 'Testes',
      bug: 'Bugs',
      terminal: 'Terminal',
      'git-merge': 'Git e MRs',
      database: 'Banco de dados',
      'shield-check': 'Segurança',
      lock: 'Acesso',
      'list-check': 'Tarefas',
      calendar: 'Agenda',
      'file-text': 'Documentação',
      book: 'Conhecimento',
      pencil: 'Escrita',
      language: 'Tradução',
      brush: 'Design',
      bulb: 'Ideias',
      users: 'Equipe',
      cloud: 'Infra e nuvem',
      rocket: 'Deploy',
      bolt: 'Automação',
    },
    colors: {
      blue: 'Azul',
      darkBlue: 'Azul escuro',
      teal: 'Petróleo',
      green: 'Verde',
      amber: 'Âmbar',
      orange: 'Laranja',
      terracotta: 'Terracota',
      red: 'Vermelho',
      magenta: 'Magenta',
      purple: 'Roxo',
      graphite: 'Grafite',
      gray: 'Cinza',
    },
  },
};
