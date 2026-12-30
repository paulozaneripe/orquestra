import { messages } from '../i18n';
import type { LanguagePreference } from '../i18n/locales';
import type {
  RouteDecision,
  RouteParams,
  OrderProblem,
  RecoveryChoice,
  RouterModel,
  AgentDraft,
  AgentProfile,
  AgentsMdSettings,
  AgentsMdSource,
  AppInfo,
  AttachmentContent,
  AttachmentInfo,
  AttachmentLimits,
  PreferencesView,
  BranchChoice,
  BuiltInSettings,
  ChangesRange,
  ConversationCursor,
  ConversationMergeRequests,
  ConversationPage,
  ConversationSearchHit,
  ConversationSummary,
  ConversationTask,
  IssueUser,
  ConversationView,
  CoreEvent,
  CoreStatus,
  EffortScaleLevel,
  GitEnvironment,
  CodeHost,
  IntegrationKind,
  JobAction,
  McpServerDraft,
  McpServerView,
  MessagePage,
  ModelRef,
  OrchestrationQueue,
  SetupConnectionCheck,
  ProviderInfo,
  QueueDraft,
  QueueFlow,
  RepositoryChanges,
  RepositoryOverview,
  Run,
  RunActivity,
  RunOverviewPage,
  SaveGitProfileParams,
  SendMessageParams,
  SendReceipt,
  SetupStatus,
  SshCheck,
  SystemInfo,
  ToolAccess,
  ToolGroup,
} from './types';

interface OrquestraBridge {
  invoke(method: string, params?: unknown): Promise<unknown>;
  onEvent(listener: (event: CoreEvent) => void): () => void;
  getStatus(): Promise<CoreStatus>;
  onStatus(listener: (status: CoreStatus) => void): () => void;
  getAppInfo(): Promise<AppInfo>;
  setTitleBarColors(colors: { color: string; symbolColor: string }): void;
  pickFolder(title: string): Promise<string | null>;
  openFolder(path: string): Promise<void>;
  linkAction(action: 'save' | 'copy', url: string): Promise<void>;
  copyImageAt(x: number, y: number): Promise<void>;
  writeClipboard(content: ClipboardContent): Promise<void>;
  showNotification(request: SystemNotificationRequest): void;
  onNotificationClick(listener: (conversationId: string) => void): () => void;
}

/** Espelha `ClipboardContent` de electron/ipc.ts. */
export interface ClipboardContent {
  text: string;
  html: string;
  imageDataUrl?: string;
}

/** Aviso do Windows (espelha `SystemNotificationRequest` de electron/ipc.ts). */
export interface SystemNotificationRequest {
  title: string;
  body: string;
  conversationId: string;
}

declare global {
  interface Window {
    orquestra?: OrquestraBridge;
  }
}

const bridge = window.orquestra;
const noop = () => undefined;

/** O Electron embrulha erros do IPC em "Error invoking remote method '…': Error: …"; a interface mostra só a mensagem do núcleo. */
const IPC_ERROR_PREFIX = /^Error invoking remote method '[^']+': (?:Error: )?/;

function invoke<T>(method: string, params?: unknown): Promise<T> {
  if (!bridge) return Promise.reject(new Error(messages().chat.coreUnavailable));
  return (bridge.invoke(method, params) as Promise<T>).catch((error: unknown) => {
    throw error instanceof Error ? new Error(error.message.replace(IPC_ERROR_PREFIX, '')) : error;
  });
}

/** Fonte única de acesso ao núcleo. Componentes e stores nunca chamam a ponte diretamente. */
export const coreClient = {
  isAvailable: Boolean(bridge),

  systemInfo: () => invoke<SystemInfo>('system.info'),
  getPreferences: () => invoke<PreferencesView>('preferences.get'),
  setLanguage: (language: LanguagePreference) => invoke<PreferencesView>('preferences.setLanguage', { language }),
  listProviders: () => invoke<ProviderInfo[]>('providers.list'),
  /** Todos os níveis de esforço, do menor para o maior: os conhecidos e os que as CLIs informam. */
  effortScale: () => invoke<EffortScaleLevel[]>('providers.effortScale'),
  listAgents: () => invoke<AgentProfile[]>('agents.list'),
  /** Página de conversas, das mais recentes para as mais antigas; `after` = último item da página anterior. */
  listConversations: (after?: ConversationCursor) => invoke<ConversationPage>('conversations.list', after ? { after } : undefined),
  searchConversations: (query: string) => invoke<ConversationSearchHit[]>('conversations.search', { query }),
  renameConversation: (id: string, title: string) => invoke<ConversationSummary>('conversations.rename', { id, title }),
  getConversation: (id: string) => invoke<ConversationView>('conversations.get', { id }),
  olderMessages: (conversationId: string, beforeMessageId: string) =>
    invoke<MessagePage>('conversations.olderMessages', { conversationId, beforeMessageId }),
  /** Página do painel Acompanhar execuções: `limit` conversas depois das `offset` primeiras do filtro. */
  runOverview: (activity: RunActivity | null, limit: number, offset: number) =>
    invoke<RunOverviewPage>('runs.overview', { activity, limit, offset }),
  attachmentLimits: () => invoke<AttachmentLimits>('attachments.limits'),
  addAttachment: (name: string, dataBase64: string) => invoke<AttachmentInfo>('attachments.add', { name, dataBase64 }),
  getAttachment: (id: string) => invoke<AttachmentContent>('attachments.get', { id }),
  discardAttachment: (id: string) => invoke<{ ok: boolean }>('attachments.discard', { id }),
  deleteConversation: (id: string) => invoke<{ ok: boolean }>('conversations.delete', { id }),
  sendMessage: (params: SendMessageParams) => invoke<SendReceipt>('chat.send', params),
  cancel: (conversationId: string) => invoke<{ ok: boolean }>('chat.cancel', { conversationId }),
  /** Escolha automática: quem atende o pedido, sem executar nada. */
  route: (params: RouteParams) => invoke<RouteDecision>('orchestration.route', params),
  cancelRoute: (requestId: string) => invoke<{ ok: boolean }>('orchestration.cancelRoute', { requestId }),
  /** Os modelos pequenos e baratos que podem ser o LLM do Orquestrador, com o padrão marcado. */
  routerModels: () => invoke<RouterModel[]>('orchestration.routerModels'),
  /** Plano aprovado, com as branches escolhidas no cartão: a fila segue do agente depois do Planejador. */
  approvePlan: (conversationId: string, repositories: BranchChoice[]) =>
    invoke<Run>('orchestration.approvePlan', { conversationId, repositories }),
  /** Publicação depois da aprovação: o Publicador faz commit, push, abre o MR de cada repositório e comenta no YouTrack. */
  /** "Continuar" depois de uma falha: o agente que falhou atua de novo, com o contexto da execução. */
  resumeRun: (conversationId: string) => invoke<Run>('orchestration.resume', { conversationId }),
  deliver: (conversationId: string) => invoke<Run>('orchestration.deliver', { conversationId }),
  /** MRs que saem das branches da conversa, com threads, pipelines e snapshot. */
  listMergeRequests: (conversationId: string) => invoke<ConversationMergeRequests>('mergeRequests.list', { conversationId }),
  /** Dispara, roda de novo ou cancela um job da última pipeline do MR; devolve os MRs atualizados. */
  runMergeRequestJob: (conversationId: string, project: string, iid: number, jobId: number, action: JobAction) =>
    invoke<ConversationMergeRequests>('mergeRequests.runJob', { conversationId, project, iid, jobId, action }),
  /** Pipeline nova no MR que ainda não tem nenhuma; devolve os MRs atualizados. */
  startMergeRequestPipeline: (conversationId: string, project: string, iid: number) =>
    invoke<ConversationMergeRequests>('mergeRequests.startPipeline', { conversationId, project, iid }),
  /** Marca ou desmarca o rascunho de um MR aberto da conversa; devolve os MRs atualizados. */
  setMergeRequestDraft: (conversationId: string, project: string, iid: number, draft: boolean) =>
    invoke<ConversationMergeRequests>('mergeRequests.setDraft', { conversationId, project, iid, draft }),
  /** Fecha sem merge um MR aberto da conversa; devolve os MRs atualizados. */
  closeMergeRequest: (conversationId: string, project: string, iid: number) =>
    invoke<ConversationMergeRequests>('mergeRequests.close', { conversationId, project, iid }),
  /** Aba Alterações: o diff de cada repositório da última execução, no intervalo escolhido em cada projeto (sem ele, da base até a versão atual). */
  listChanges: (conversationId: string, ranges: Record<string, ChangesRange>) =>
    invoke<RepositoryChanges[]>('changes.list', { conversationId, ranges }),
  /** Aba Tarefa: a tarefa do YouTrack achada nas branches, no plano ou no pedido. */
  findTask: (conversationId: string) => invoke<ConversationTask>('task.find', { conversationId }),
  /** Comenta `/dev-ia-review` na tarefa (revisão dos MRs por IA na empresa) e devolve a tarefa atualizada. */
  requestTaskReview: (conversationId: string) => invoke<ConversationTask>('task.requestReview', { conversationId }),
  addTaskComment: (conversationId: string, text: string) => invoke<ConversationTask>('task.addComment', { conversationId, text }),
  editTaskComment: (conversationId: string, commentId: string, text: string) =>
    invoke<ConversationTask>('task.editComment', { conversationId, commentId, text }),
  searchTaskUsers: (query: string) => invoke<IssueUser[]>('task.searchUsers', { query }),
  deleteTaskComment: (conversationId: string, commentId: string) =>
    invoke<ConversationTask>('task.deleteComment', { conversationId, commentId }),
  /** Plano descartado: a execução termina cancelada; a próxima mensagem começa outra. */
  discardPlan: (conversationId: string) => invoke<Run>('orchestration.discardPlan', { conversationId }),
  /** Encerra a execução parada à espera da resposta sobre um bloqueio (termina cancelada). */
  dismissBlocker: (conversationId: string) => invoke<Run>('orchestration.dismissBlocker', { conversationId }),
  /** Aprova o resultado que a fila espera (`messageId` é a mensagem dele; outra é recusada): a fila segue do agente seguinte. */
  approveStep: (conversationId: string, messageId: string) => invoke<Run>('orchestration.approveStep', { conversationId, messageId }),
  /** Encerra a execução parada à espera da aprovação de um resultado (termina cancelada). */
  discardStep: (conversationId: string) => invoke<Run>('orchestration.discardStep', { conversationId }),
  resolveRecovery: (conversationId: string, choice: RecoveryChoice) =>
    invoke<Run>('orchestration.resolveRecovery', { conversationId, choice }),

  createAgent: (draft: AgentDraft) => invoke<AgentProfile[]>('agents.create', draft),
  updateAgent: (id: string, draft: AgentDraft) => invoke<AgentProfile[]>('agents.update', { id, ...draft }),
  setAgentModels: (id: string, models: ModelRef[]) => invoke<AgentProfile[]>('agents.setModels', { id, models }),
  configureBuiltInAgent: (id: string, settings: BuiltInSettings) => invoke<AgentProfile[]>('agents.configureBuiltIn', { id, ...settings }),
  getGlobalModel: () => invoke<ModelRef | null>('agents.globalModel'),
  /** Devolve os agentes com o global aplicado. */
  setGlobalModel: (model: ModelRef | null) => invoke<AgentProfile[]>('agents.setGlobalModel', { model }),
  deleteAgent: (id: string) => invoke<AgentProfile[]>('agents.delete', { id }),
  listQueues: () => invoke<OrchestrationQueue[]>('queues.list'),
  /** Rejeita com a mensagem do núcleo quando a ordem não faz sentido. */
  validateQueueOrder: (agentIds: string[]) => invoke<OrderProblem | null>('queues.validateOrder', { agentIds }),
  createQueue: (draft: QueueDraft) => invoke<OrchestrationQueue[]>('queues.create', draft),
  updateQueue: (id: string, draft: QueueDraft) => invoke<OrchestrationQueue[]>('queues.update', { id, ...draft }),
  /** Onde a fila para e espera o usuário; vale também para a fila padrão. */
  setQueueFlow: (id: string, flow: QueueFlow) => invoke<OrchestrationQueue[]>('queues.setFlow', { id, ...flow }),
  deleteQueue: (id: string) => invoke<OrchestrationQueue[]>('queues.delete', { id }),

  getAgentsMd: () => invoke<AgentsMdSettings>('agentsMd.get'),
  setGlobalAgentsMd: (content: string) => invoke<AgentsMdSettings>('agentsMd.setGlobal', { content }),
  setProviderAgentsMd: (providerId: string, source: AgentsMdSource, content: string) =>
    invoke<AgentsMdSettings>('agentsMd.setProvider', { providerId, source, content }),

  setupStatus: () => invoke<SetupStatus>('setup.status'),
  detectGit: () => invoke<GitEnvironment>('setup.detectGit'),
  testSsh: (kind: CodeHost, sshPublicKeyPath: string) => invoke<SshCheck>('setup.testSsh', { kind, sshPublicKeyPath }),
  /** Nome de quem usa o Orquestra e a cor do avatar (etapa 1; a cor também muda pela barra lateral). */
  saveUserProfile: (name: string, avatarColor: string) => invoke<SetupStatus>('setup.saveUserProfile', { name, avatarColor }),
  saveGitProfile: (params: SaveGitProfileParams) => invoke<SetupStatus>('setup.saveGitProfile', params),
  /** Conclui a etapa opcional das pastas dos repositórios (com pastas indicadas ou pulando). */
  finishRepositoriesStep: () => invoke<SetupStatus>('setup.finishRepositories'),
  githubOwnerToken: (owner: string, action: 'add' | 'replace' | 'test' | 'remove', token?: string) =>
    invoke<SetupStatus>('setup.githubOwnerToken', { owner, action, token }),
  connectIntegration: (kind: IntegrationKind, baseUrl: string, token: string) =>
    invoke<SetupStatus>('setup.connectIntegration', { kind, baseUrl, token }),
  testIntegration: (kind: IntegrationKind) => invoke<SetupConnectionCheck>('setup.testIntegration', { kind }),
  removeIntegration: (kind: IntegrationKind) => invoke<SetupStatus>('setup.removeIntegration', { kind }),
  testProvider: (providerId: string) => invoke<SetupConnectionCheck>('setup.testProvider', { providerId }),
  /** `null` = login cancelado (nada mudou). */
  signInProvider: (providerId: string) => invoke<SetupConnectionCheck | null>('setup.signInProvider', { providerId }),
  cancelSignIn: (providerId: string) => invoke<SetupStatus>('setup.cancelSignIn', { providerId }),

  /** Ferramentas que cada integração oferece aos agentes. */
  toolCatalog: () => invoke<ToolGroup[]>('tools.catalog'),
  /** Servidores MCP personalizados; conecta os ligados que ainda não conectaram. */
  listMcpServers: () => invoke<McpServerView[]>('mcpServers.list'),
  saveMcpServer: (draft: McpServerDraft) => invoke<McpServerView>('mcpServers.save', { draft }),
  removeMcpServer: (id: string) => invoke<{ ok: boolean }>('mcpServers.remove', { id }),
  setMcpServerEnabled: (id: string, enabled: boolean) => invoke<McpServerView>('mcpServers.setEnabled', { id, enabled }),
  setMcpToolAccess: (id: string, tool: string, access: ToolAccess) =>
    invoke<McpServerView>('mcpServers.setToolAccess', { id, tool, access }),
  reconnectMcpServer: (id: string) => invoke<McpServerView>('mcpServers.reconnect', { id }),
  /** Lê o bloco `mcpServers` (Claude Code, Claude Desktop, VS Code) e devolve os cadastros preenchidos. */
  parseMcpServers: (text: string) => invoke<McpServerDraft[]>('mcpServers.parse', { text }),
  repositoryOverview: () => invoke<RepositoryOverview>('repositories.overview'),
  rescanRepositories: () => invoke<RepositoryOverview>('repositories.rescan'),
  setRepositoryRoots: (roots: string[]) => invoke<RepositoryOverview>('repositories.setRoots', { roots }),
  /** Resposta à aprovação de uma ação; `ok` falso = a chamada já não esperava (resposta encerrada). `args`: aprovada com o que o
   * usuário ajustou (a fila revisada no editor, só em create_queue). */
  resolveToolApproval: (callId: string, approved: boolean, args?: unknown) =>
    invoke<{ ok: boolean }>('tools.resolveApproval', { callId, approved, arguments: args }),

  getStatus: (): Promise<CoreStatus> => bridge?.getStatus() ?? Promise.resolve('offline'),
  onStatus: (listener: (status: CoreStatus) => void) => bridge?.onStatus(listener) ?? noop,
  onEvent: (listener: (event: CoreEvent) => void) => bridge?.onEvent(listener) ?? noop,
  getAppInfo: () => bridge?.getAppInfo() ?? Promise.resolve(null),
  /** Seletor de pasta do sistema; `null` quando o usuário cancela. */
  pickFolder: (title: string) => bridge?.pickFolder(title) ?? Promise.resolve(null),
  /** Abre a pasta no Explorer (ex.: a cópia isolada de um repositório). */
  openFolder: (path: string) => bridge?.openFolder(path) ?? Promise.resolve(),
  /** Copia para a área de transferência a imagem que está nesse ponto da janela. */
  /** Texto, HTML e uma imagem na área de transferência, de uma vez. */
  writeClipboard: (content: ClipboardContent) =>
    bridge?.writeClipboard(content) ?? Promise.reject(new Error(messages().chat.coreUnavailable)),
  linkAction: (action: 'save' | 'copy', url: string) =>
    bridge?.linkAction(action, url) ?? Promise.reject(new Error(messages().chat.coreUnavailable)),
  copyImageAt: (x: number, y: number) => bridge?.copyImageAt(x, y) ?? Promise.reject(new Error(messages().chat.coreUnavailable)),
  /** Aviso do Windows (só aparece com a janela fora de foco). */
  showNotification: (request: SystemNotificationRequest) => bridge?.showNotification(request),
  onNotificationClick: (listener: (conversationId: string) => void) => bridge?.onNotificationClick(listener) ?? noop,
  setTitleBarColors: (color: string, symbolColor: string) => bridge?.setTitleBarColors({ color, symbolColor }),
};
