/** Textos das abas da conversa de fila: barra vertical, MRs, Alterações e Tarefa (ver i18n/index.ts). */
export const panels = {
  rail: {
    ariaLabel: 'Vistas da conversa',
    views: {
      chat: 'Chat',
      mergeRequests: 'MRs',
      changes: 'Alterações',
      task: 'Tarefa do YouTrack',
    },
    /** Por que a vista ainda não tem o que mostrar (tooltip do botão desabilitado). */
    empty: {
      mergeRequests: 'Nenhum MR aberto nesta conversa ainda',
      changes: 'Nenhuma alteração nas branches desta conversa ainda',
      task: 'Nenhuma tarefa do YouTrack identificada no pedido, no plano ou na branch',
    },
    taskNotFound: (keys: string) => `${keys}: não encontrada no YouTrack`,
  },
  /** Sinal da pipeline no tooltip da barra. */
  pipelineSignal: {
    running: 'pipeline rodando',
    success: 'pipeline passou',
    failed: 'pipeline falhou',
  },
  /** Nome dos status do GitLab (pipelines e jobs). */
  gitlabStatus: {
    success: 'passou',
    success_with_warnings: 'passou com avisos',
    failed: 'falhou',
    running: 'rodando',
    pending: 'na fila',
    created: 'criada',
    preparing: 'preparando',
    waiting_for_resource: 'esperando recurso',
    scheduled: 'agendada',
    manual: 'manual',
    canceled: 'cancelada',
    skipped: 'pulada',
  },
  pipeline: {
    stage: 'Estágio',
    jobActions: {
      play: 'Rodar',
      retry: 'Rodar de novo',
      cancel: 'Cancelar',
    },
    runsWithToken: (host: string) => `Roda no ${host} com o seu token.`,
    readOnly: 'Só consulta: nada a rodar neste estágio agora.',
  },
  mergeRequests: {
    title: 'Merge requests',
    autoRefresh: 'Com pipeline rodando, a lista se atualiza sozinha.',
    loading: 'Lendo os MRs...',
    empty: 'Nenhum MR aberto nas branches desta conversa. Ao clicar em Publicar, o Publicador abre os MRs.',
    /** Filtros da aba: os em andamento, os concluídos (mergeados ou fechados) e todos. */
    filters: { open: 'Abertos', done: 'Mergeados', all: 'Todos' } as Record<'open' | 'done' | 'all', string>,
    filterEmpty: { open: 'Nenhum MR aberto nas branches desta conversa.', done: 'Nenhum MR mergeado ou fechado ainda.', all: '' } as Record<
      'open' | 'done' | 'all',
      string
    >,
    /** Estado do MR (o do GitHub vem no mesmo vocabulário). */
    states: {
      opened: 'Aberto',
      merged: 'Mergeado',
      closed: 'Fechado',
      locked: 'Travado',
    },
    readiness: {
      draft: 'Rascunho',
      ready: 'Pronto',
    },
    threadKinds: {
      blockers: 'bloqueantes',
      warnings: 'avisos',
      suggestions: 'sugestões',
      others: 'outras',
    },
    openIn: (host: string) => `Abrir no ${host}`,
    noThreads: 'Nenhuma thread aberta',
    behindTarget: (count: number, target: string) => `${count} ${count === 1 ? 'commit' : 'commits'} atrás de ${target}`,
    behindTargetHint: 'A branch alvo recebeu commits que a branch da tarefa ainda não tem.',
    syncWithTarget: 'Pedir sincronização',
    syncAllWithTarget: (count: number) => `Pedir sincronização dos ${count} MRs`,
    syncAllWithTargetHint: 'Leva ao chat um pedido só, para sincronizar todas as branches atrasadas.',
    /** Pedido levado ao chat: uma linha por branch atrasada e, por fim, o que fazer em cada uma. */
    syncRequest: {
      one: 'Sincronize esta branch com a branch alvo:',
      many: 'Sincronize estas branches com as branches alvo:',
      branch: (project: string, source: string, target: string, count: number) =>
        `- ${project}: ${source} está ${count} ${count === 1 ? 'commit' : 'commits'} atrás de ${target}`,
      steps:
        'Traga os commits novos da branch alvo com um merge na branch da tarefa, resolva os conflitos se houver, confira se compila e se os testes passam, e faça o push.',
    },
    hostError: (host: string) => `Não foi possível falar com o ${host}`,
    noPipeline: 'Sem pipeline neste MR',
    noPipelineYet: 'Ainda sem pipeline neste MR',
    startPipeline: 'Iniciar pipeline',
    startPipelineError: 'Não foi possível iniciar a pipeline',
    startPipelineConfirm: (project: string, branch: string) =>
      `Inicia uma pipeline em ${project}, na branch ${branch}. Roda no GitLab com o seu token.`,
    start: 'Iniciar',
    snapshotVersion: 'Versão do snapshot',
    snapshotNotPublished: 'ainda não publicada',
    copyVersion: 'Copiar versão',
  },
  mergeRequestActions: {
    label: 'Ações do MR',
    markReady: 'Marcar como pronto',
    markDraft: 'Marcar como rascunho',
    toggleDraftError: (host: string) => `Não foi possível mudar o MR no ${host}`,
    closeMenuItem: 'Fechar MR...',
    confirmTitle: (reference: string) => `Fechar o MR ${reference}?`,
    confirmBody: (branch: string, host: string) =>
      `O MR fecha sem merge e a branch ${branch} continua no ${host}. Dá para reabrir pelo ${host}.`,
    close: 'Fechar MR',
    closeError: 'Não foi possível fechar o MR',
  },
  changes: {
    title: 'Alterações',
    autoRefresh: 'Com os agentes trabalhando, o diff se atualiza sozinho.',
    loading: 'Lendo as alterações...',
    defaultBase: 'a branch principal',
    comparedWith: (base: string) => `comparada com ${base}`,
    collapseTree: 'Recolher a árvore',
    showTree: 'Mostrar a árvore',
    filesCount: (n: number) => (n === 1 ? '1 arquivo' : `${n} arquivos`),
    uncommittedCount: (n: number) => `${n} sem commit`,
    collapseAll: 'Recolher todos',
    expandAll: 'Expandir todos',
    noChangesOnBranch: 'Nenhuma alteração nesta branch ainda.',
    noChangesInRange: 'Nenhuma alteração neste intervalo.',
    /** Selo do tipo da mudança no cabeçalho do arquivo; a alteração comum não tem selo. */
    kindBadges: {
      added: 'novo',
      deleted: 'removido',
      renamed: 'renomeado',
    },
    uncommittedBadge: 'sem commit',
    allMerged: 'As branches desta conversa já foram mergeadas: não há alterações para revisar.',
    binaryFile: 'Arquivo binário: o diff não é mostrado.',
    fileTooLarge: 'Arquivo grande demais para mostrar.',
    noContentChange: 'Sem mudança de conteúdo (só o nome ou as permissões).',
    diffTruncated: 'O diff deste arquivo é grande e foi cortado aqui.',
  },
  fileTree: {
    ariaLabel: 'Arquivos alterados',
    /** Situação do arquivo na árvore, como no GitLab. */
    status: {
      modified: 'Alterado',
      added: 'Novo',
      deleted: 'Removido',
      renamed: 'Renomeado',
    },
  },
  changesRange: {
    compare: 'Comparar',
    and: 'e',
    fromAriaLabel: 'Comparar a partir de',
    toAriaLabel: 'Comparar até',
    commitPosition: (position: number, total: number) => `commit ${position} de ${total}`,
    baseLabel: 'base da branch',
    baseDescription: 'onde a branch saiu (tudo da tarefa)',
    currentLabel: 'versão atual',
    currentWorkCopyDescription: 'a cópia da tarefa, com o que falta commitar',
    currentBranchDescription: 'o último commit da branch',
    singleCommit: 'Só este commit',
    showAll: 'Ver tudo',
  },
  task: {
    title: 'Tarefa',
    loading: 'Lendo a tarefa no YouTrack...',
    notFound: (keys: string) => `Nenhuma tarefa do YouTrack encontrada para ${keys}.`,
    thisConversation: 'esta conversa',
    requestReview: 'Pedir revisão por IA',
    /** "Comenta `/dev-ia-review` na CLOUD-1, ...": o comando fica entre as duas partes. */
    requestReviewLead: 'Comenta',
    requestReviewTail: (issueKey: string) => `na ${issueKey}, em seu nome: aciona a revisão por IA dos MRs enviados.`,
    requestReviewConfirm: 'Comentar',
    requestReviewError: 'Não foi possível comentar no YouTrack',
    openInYouTrack: 'Abrir no YouTrack',
    createdBy: (name: string) => `Criada por ${name}`,
    createdOn: (date: string) => `em ${date}`,
    updated: (relative: string) => `· atualizada ${relative}`,
    noDescription: 'Sem descrição.',
    commentsCount: (n: number) => `Comentários (${n})`,
    someone: 'Alguém',
    fullScreen: 'Ver em tela cheia',
    deleteComment: 'Apagar comentário',
    deleteCommentConfirm: 'Confirmar',
    deleteCommentHint: 'O comentário vai para a lixeira do YouTrack, de onde pode ser restaurado.',
    deleteCommentError: 'Não foi possível apagar o comentário',
    commentFullScreenAriaLabel: (author: string) => `Ver o comentário de ${author} em tela cheia`,
    scrollToEnd: 'Ir ao fim',
    scrollToTop: 'Subir ao topo',
    reviewToChat: 'Levar ao chat',
    reviewToChatHint: 'Anexa este code review ao chat como imagem, com o pedido de correção. Você revisa e envia.',
    reviewToChatImageError: 'Não foi possível gerar a imagem do comentário; ele foi para o chat como texto',
    /** Vai no campo do chat com o code review do Dev IA: em imagem anexada ou, se a imagem falhar, em texto logo acima. */
    reviewToChatRequest: (asImage: boolean) =>
      `${asImage ? 'Na imagem anexada está o code review do Dev IA.' : 'Acima está o code review do Dev IA.'} Para cada ponto ou thread:\n` +
      '1. confira no código se o apontamento procede;\n2. se proceder, corrija;\n3. se não proceder, justifique.',
    /** Nome na ficha dos campos principais (o YouTrack os chama em inglês). */
    fields: {
      state: 'Estado',
      priority: 'Prioridade',
      type: 'Tipo',
      assignee: 'Responsável',
    },
  },
};
