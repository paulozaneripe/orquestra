import type { LanguagePreference, Locale } from '../i18n/locales';

/**
 * Contrato do protocolo JSON-RPC com o núcleo (espelha core/src/domain e application/events).
 * Valores de enums e ids são persistidos: nunca renomear, apenas os rótulos na UI.
 */
export type ProviderStatus = 'ready' | 'needs-configuration';
export type Role = 'user' | 'assistant';
export type MessageStatus = 'streaming' | 'complete' | 'cancelled' | 'error';
/** `length`: a resposta foi cortada pelo limite de tokens de saída. */
export type FinishReason = 'stop' | 'cancelled' | 'length';
export type CoreStatus = 'connecting' | 'online' | 'offline';

export interface SystemInfo {
  name: string;
  version: string;
  protocolVersion: string;
  core: string;
}

export interface AppInfo {
  appVersion: string;
  electronVersion: string;
  chromeVersion: string;
  platform: string;
  captureMode: boolean;
}

/**
 * Esforço de raciocínio pedido ao modelo: o nome do nível na CLI ("low", "xhigh", "ultra"). Não é uma lista fechada:
 * cada modelo informa os seus níveis (`ModelInfo.effortLevels`). Chaves persistidas (núcleo, banco, agentes): não renomear.
 */
export type Effort = string;

/** Um nível da escala de esforço do núcleo, com a explicação da CLI (em inglês) quando ela dá uma. */
export interface EffortScaleLevel {
  key: Effort;
  description: string | null;
}

/** Até onde os agentes do chat agem sem perguntar. Chaves persistidas: não renomear. */
export type PermissionMode = 'ask' | 'acceptEdits' | 'plan' | 'bypassPermissions';

export interface ModelInfo {
  id: string;
  name: string;
  /** Linha do modelo, definida pelo núcleo ("Claude Fable", "GPT sol"): agrupa os modelos nos seletores. */
  family: string;
  /** Rótulo curto dentro da família ("5.2"); vazio quando o modelo é a família inteira. */
  version: string;
  /** Janela de contexto em tokens; nula quando o provedor não informa. */
  contextWindow: number | null;
  /** Níveis de esforço que o modelo aceita, do menor para o maior; vazio = sem esse controle. */
  effortLevels: Effort[];
  /** Pequeno e barato, segundo o núcleo: o chat livre novo começa no primeiro deles. */
  isSmall: boolean;
}

/** Quem está logado numa CLI e o plano, como a CLI o chama ("max", "plus"). */
export interface ProviderAccount {
  email: string | null;
  plan: string | null;
}

export interface ProviderInfo {
  id: string;
  name: string;
  vendor: string;
  status: ProviderStatus;
  /** O que falta para a conta ficar pronta (instalar a CLI, fazer login); pronta, nulo. */
  statusDetail: string | null;
  /** Conta logada, com a conta pronta e quando a CLI informa quem é. */
  account: ProviderAccount | null;
  /** Usa a conta do usuário numa CLI oficial; provedores internos (demonstração) não aparecem nas configurações. */
  requiresAccount: boolean;
  models: ModelInfo[];
}

/** Selo do ícone do agente: chave do símbolo (config/agentAppearance.ts) e cor de fundo. */
export interface AgentAppearance {
  glyph: string;
  color: string;
}

/** Papel do agente (contrato do núcleo): define fila, quantidade de LLMs e poderes extras. */
export type AgentRole = 'general' | 'planner' | 'developer' | 'tester' | 'reviewer' | 'publisher' | 'custom';

/** Poder extra derivado pelo núcleo a partir do papel e dos LLMs. */
export type AgentCapability = 'visual-browser-testing';

/** LLM atribuído a um agente. */
export interface ModelRef {
  providerId: string;
  model: string;
  /** Esforço deste modelo no agente (o núcleo ajusta ao nível aceito mais próximo). */
  effort: Effort;
}

export interface AgentProfile {
  id: string;
  name: string;
  description: string;
  systemPrompt: string;
  /** @deprecated Legado da Fase 0: o chat usa o modelo do compositor e a orquestração usa `models`. */
  providerId: string;
  /** @deprecated Ver `providerId`. */
  model: string;
  appearance: AgentAppearance;
  role: AgentRole;
  /** LLMs com que o agente atua (o global já aplicado): um por agente ou o painel de juízes do Revisor. Vazio = sem LLM. */
  models: ModelRef[];
  /** Usa o LLM global (o padrão); ausente = específico (ou o Assistente, que usa o compositor). */
  usesGlobalModel?: boolean;
  /** LLMs escolhidos para o próprio agente: o específico, ou os juízes extras do Revisor no global. */
  ownModels?: ModelRef[];
  /** Instruções do usuário somadas às do papel (só nos agentes padrão). */
  extraInstructions?: string;
  /** Limite das instruções adicionais, em caracteres; ausente nos personalizados (que editam as próprias instruções). */
  maxExtraInstructions?: number;
  /** Ausente quando o agente não tem poderes extras. */
  capabilities?: AgentCapability[];
  /** Quantos LLMs o papel aceita (definido pelo núcleo); ausente no Assistente, que usa o modelo do compositor. */
  maxModels?: number;
  /** Etapa na fila (1 planejar, 2 desenvolver, 3 verificar); ausente nos personalizados, que entram em qualquer posição. */
  stage?: number;
  /** Fase na fila de um agente personalizado; sem o campo, `free`. */
  phase?: AgentPhase;
  /** Agentes padrão não podem ser editados nem excluídos; mudam só o LLM e as instruções adicionais. */
  isBuiltIn: boolean;
  /** Participa da fila de orquestração; só o Assistente (agente geral) fica fora. */
  isOrchestrated: boolean;
}

/** Campos de um agente personalizado. */
export interface AgentDraft {
  name: string;
  description: string;
  systemPrompt: string;
  appearance: AgentAppearance;
  /** No máximo um LLM (o específico); vazio com `modelSource` global. */
  models: ModelRef[];
  modelSource: ModelSource;
  phase: AgentPhase;
}

/** Fase de um agente personalizado na fila: só confere a posição dele (chaves persistidas de `AgentPhase` no núcleo). */
export type AgentPhase = 'free' | 'preparation' | 'development' | 'validation' | 'postDelivery';

/** O primeiro problema na ordem da fila e o agente dele (`OrderProblem` no núcleo); sem agente, um erro da fila toda. */
export interface OrderProblem {
  agentId: string | null;
  message: string;
}

/** De onde vem o LLM do agente (chaves persistidas no núcleo). */
export type ModelSource = 'global' | 'specific';

/** Edição de um agente padrão: LLM (global ou específico; no Revisor global, os juízes extras) e instruções adicionais. */
export interface BuiltInSettings {
  modelSource: ModelSource;
  models: ModelRef[];
  extraInstructions: string;
}

/** Fila de orquestração: a sequência de agentes que atua num chat. */
/** Quando a fila pede ao usuário a aprovação do plano (chaves de `PlanApproval` no núcleo). */
export type PlanApproval = 'never' | 'whenInDoubt' | 'always';

/** Como a publicação acontece depois da aprovação do trabalho (chaves de `PublicationMode` no núcleo). */
export type PublicationMode = 'automatic' | 'onClick' | 'approveEachStep';

/** Quando a fila pede ao usuário a aprovação do resultado de um agente (chaves de `ResultApproval` no núcleo). */
export type ResultApproval = 'never' | 'whenInDoubt' | 'always';

/** O que a fila faz quando um agente reprova ou bloqueia (chaves de `RecoveryMode` no núcleo). */
export type RecoveryMode = 'orchestrator' | 'askFirst';

/** Onde a fila para e espera o usuário e o que ela faz quando algo dá errado: a única parte editável da fila padrão. */
export interface QueueFlow {
  planApproval: PlanApproval;
  publication: PublicationMode;
  /** Aprovação do resultado por agente (id); sem entrada = `never`. O núcleo omite o campo quando vazio. */
  stepPolicies?: Record<string, ResultApproval>;
  /** Sem o campo = `orchestrator` (o padrão do núcleo). */
  recovery?: RecoveryMode;
  /** Voltas seguidas sem você (1 a 10) antes de a fila esperar a sua decisão; sem o campo, 3. */
  maxUnattendedReturns?: number;
}

export interface OrchestrationQueue extends QueueFlow {
  id: string;
  name: string;
  agentIds: string[];
  /** A composição da fila padrão é travada: só muda onde ela para e espera o usuário, e ela não pode ser excluída. */
  isBuiltIn: boolean;
}

export interface QueueDraft extends QueueFlow {
  name: string;
  agentIds: string[];
}

/** Tipo do anexo, reconhecido pelo núcleo a partir do conteúdo do arquivo. */
export type AttachmentKind = 'image' | 'pdf' | 'text';

export interface AttachmentInfo {
  id: string;
  name: string;
  mediaType: string;
  sizeBytes: number;
  kind: AttachmentKind;
}

export interface AttachmentContent extends AttachmentInfo {
  dataBase64: string;
}

/** Limites do núcleo; a interface os usa só para avisar antes de ler o arquivo. */
export interface AttachmentLimits {
  maxFileBytes: number;
  maxImageBytes: number;
  maxPdfBytes: number;
  maxTextBytes: number;
  maxPerMessage: number;
  maxBytesPerMessage: number;
}

export interface Message {
  id: string;
  role: Role;
  content: string;
  status: MessageStatus;
  providerId: string | null;
  model: string | null;
  createdAt: string;
  attachments: AttachmentInfo[];
  /** Agente da fila que escreveu a resposta; nulo no chat livre e nas mensagens do usuário. */
  agentId?: string | null;
  /** Execução da fila a que a resposta pertence. */
  runId?: string | null;
  step?: StepKind | null;
  /** Veredito do Testador, de um juiz ou do painel. */
  verdict?: Verdict | null;
  /** Contexto ocupado nesta resposta (entrada + saída, em tokens). */
  contextTokens?: number | null;
  /** Mensagem do usuário levada pela escolha automática: quem a atendeu e por quê. */
  routing?: RouteNote | null;
  /** Preenchido apenas no renderer quando o núcleo emite chat.error. */
  errorMessage?: string;
  /** Só na sessão: a resposta terminou cortada pelo limite de tokens de saída. */
  isTruncated?: boolean;
}

export interface ConversationSummary {
  id: string;
  title: string;
  agentId: string;
  /** Fila de orquestração do chat; nulo = chat livre. */
  queueId: string | null;
  providerId: string;
  model: string;
  effort: Effort;
  permissionMode: PermissionMode;
  /** Contexto ocupado depois da última resposta, em tokens; nulo antes da primeira. */
  contextTokens: number | null;
  updatedAt: string;
}

/** Posição na lista de conversas; a próxima página começa depois dela. */
export interface ConversationCursor {
  updatedAt: string;
  id: string;
}

export interface ConversationPage {
  items: ConversationSummary[];
  /** Nulo = não há mais conversas. */
  nextCursor: ConversationCursor | null;
}

/** Trecho de mensagem da busca; `matched` marca os termos pesquisados. */
export interface SnippetPart {
  text: string;
  matched: boolean;
}

export interface ConversationSearchHit {
  conversationId: string;
  title: string;
  updatedAt: string;
  /** Nulo quando a conversa foi encontrada só pelo título. */
  snippet: SnippetPart[] | null;
}

/** Origem do título: provisório (primeira mensagem) ou resumo gerado pelo LLM. Valores do núcleo: não renomear. */
export type TitleSource = 'derived' | 'generated' | 'manual';

export interface Conversation extends ConversationSummary {
  titleSource: TitleSource;
  createdAt: string;
  /** Execução mais recente da fila; nula no chat livre. */
  run: Run | null;
  messages: Message[];
}

/** Estado da execução da fila. Chaves persistidas no núcleo: não renomear. */
export type RunStatus =
  | 'running'
  | 'awaitingPlanApproval'
  | 'approved'
  | 'rejected'
  | 'completed'
  | 'cancelled'
  | 'failed'
  | 'delivered'
  | 'awaitingBlockerAnswer'
  | 'blocked'
  | 'awaitingStepApproval'
  | 'awaitingRecovery';
/** Para que serve a execução: o pedido pela fila ou a entrega (commit, push e MR). Chaves persistidas: não renomear. */
export type RunKind = 'task' | 'delivery';
/** O que a resposta de um agente representa na execução. Chaves persistidas: não renomear. */
export type StepKind =
  'plan' | 'implementation' | 'test' | 'contribution' | 'judgeReview' | 'judgeDebate' | 'verdict' | 'delivery' | 'blockerResolution';
export type Verdict = 'approved' | 'rejected';

/** Situação da cópia isolada de um repositório da execução (chaves persistidas no núcleo). */
export type WorkCopyState = 'pending' | 'open' | 'removed' | 'keptWithChanges';

/** Repositório da tarefa numa execução: escolhido no plano (ou herdado da anterior), com a cópia isolada. */
export interface RunRepository {
  /** Caminho do projeto no GitLab (`grupo/projeto`). */
  project: string;
  branch: string;
  baseBranch: string | null;
  /** Pasta do repositório local ou, com `needsClone`, onde ele será clonado; null = sem pasta raiz para clonar. */
  localPath: string | null;
  needsClone: boolean;
  workCopy: string | null;
  copyState: WorkCopyState;
}

/** Branch escolhida no cartão do plano, enviada ao aprovar. */
export interface BranchChoice {
  project: string;
  branch: string;
  baseBranch: string | null;
}

/** Uma passagem do pedido pela fila (espelha domain/orchestration.rs). */
/** Onde a execução estava antes da mensagem a um agente com volta. */
export interface RunReturnPoint {
  nextIndex: number;
  status: RunStatus;
}

/** Depois do agente que recebe a mensagem: a fila segue dele em diante; só ele atua e ela volta a onde estava; ou, com o
 * pedido parado num bloqueio do Desenvolvedor, ele resolve o bloqueio e o Desenvolvedor retoma. Chaves do contrato com o
 * núcleo (`AfterRecipient`). */
export type AfterRecipient = 'followQueue' | 'returnToPrevious' | 'resolveBlocker';

/** Até onde vai um pedido novo com escopo: só o agente (com o Planejador antes, se a conversa ainda não tem onde trabalhar), a
 * fila do início até ele ou dele em diante. Chaves do contrato com o núcleo (`RequestReach`). */
export type RequestReach = 'onlyAgent' | 'upToAgent' | 'fromAgent';

/** Pedido novo para uma parte da fila: não faz commit nem publica. */
export interface RequestScope {
  agentId: string;
  reach: RequestReach;
}

/** Tipo de destino da escolha automática (`RouteKind` no núcleo). */
export type RouteKind = 'wholeQueue' | 'onlyAgent' | 'upToAgent' | 'fromAgent' | 'resume';

/** Um destino da mensagem, como a escolha automática o devolve (`RouteChoice` no núcleo). */
export interface RouteChoice {
  kind: RouteKind;
  agentId?: string | null;
  /** Ao continuar a execução parada: como ela segue depois do agente. */
  after?: AfterRecipient | null;
  /** Pedido novo só de consulta: sem alterar arquivos nem publicar. */
  readOnly: boolean;
}

export interface RouteOption {
  label: string;
  choice: RouteChoice;
}

/** O que o LLM do Orquestrador decidiu: quem atende (com o motivo) ou uma pergunta, com nada começado. */
export type RouteDecision =
  { decision: 'route'; choice: RouteChoice; reason: string } | { decision: 'clarify'; question: string; options: RouteOption[] };

/** A escolha automática registrada na mensagem do usuário. */
export interface RouteNote {
  choice: RouteChoice;
  reason: string;
  turns?: RouteTurn[];
  manual?: boolean;
}

export interface RouteTurn {
  question: string;
  options: string[];
  answer: string;
  clarification: boolean;
}

/** Com quem a execução parada pode continuar e em que modos. */
export interface ResumeOption {
  agentId: string;
  modes: AfterRecipient[];
}

/** Um modelo que pode ser o LLM do Orquestrador: só os pequenos e baratos das contas prontas. */
export interface RouterModel {
  providerId: string;
  providerName: string;
  model: string;
  name: string;
  effortLevels: Effort[];
  /** O padrão: o modelo pequeno do provedor do LLM global. */
  isDefault: boolean;
}

export interface RouteParams {
  requestId: string;
  conversationId?: string;
  queueId?: string | null;
  content: string;
  resume: ResumeOption[];
  /** Agente chamado com @: ele atende, e esta escolha vale se o texto não disser o que vem depois (ou se o LLM falhar). */
  mentionDefault?: RouteChoice;
  model?: { providerId: string; model: string } | null;
  effort?: Effort | null;
}

export interface Run {
  id: string;
  kind: RunKind;
  status: RunStatus;
  /** Agentes do início da execução, na ordem de atuação. */
  agentIds: string[];
  /** Posição do próximo agente a atuar (= agentIds.length quando todos atuaram). */
  nextIndex: number;
  /** Quantas vezes uma reprovação já fez alguém refazer o trabalho. */
  developerReturns: number;
  /** Bloqueios que o Desenvolvedor mandou para trás (contagem própria, não gasta as voltas). */
  blockerReturns: number;
  /** Quem costuma resolver os bloqueios nesta execução. */
  blockerResolverId: string | null;
  /** Há um bloqueio em análise por quem resolve. */
  hasOpenBlocker: boolean;
  /** Quem o usuário escolheu para resolver o bloqueio em análise, no lugar de `blockerResolverId`; pode estar fora do pedido
   * (o Publicador ou quem vem depois dele), e aí atua sem ocupar a vez do Desenvolvedor. */
  chosenResolverId: string | null;
  repositories: RunRepository[];
  /** Na publicação: o MR de cada repositório foi confirmado depois do Publicador (a vez passa a quem vem depois dele). */
  isPublished: boolean;
  /** Mensagem a um agente com volta: onde a execução estava (ela volta para cá depois dele). */
  returnPoint: RunReturnPoint | null;
  /** A fila tinha o Publicador no início: o trabalho aprovado pode ser publicado. Sem ele, a fila termina no último agente. */
  publishes: boolean;
  /** No pedido: a publicação confirmada que veio antes dele (espelha `PreviousPublication` no núcleo). */
  previousPublication: PreviousPublication | null;
  /** Onde a fila para e espera o usuário, como estava no início da execução (editar a fila vale para a próxima). */
  flow: QueueFlow;
  /** O resultado que espera a aprovação do usuário (`awaitingStepApproval`); a vez continua no agente dele. */
  awaitingStep: AwaitingStep | null;
  /** O pedido foi para uma parte da fila (não faz commit nem publica); nulo = a fila inteira. */
  scope: RequestScope | null;
  /** Pedido só de consulta: os agentes não alteram arquivos nem publicam. */
  readOnly: boolean;
  /** O problema que espera o usuário decidir quem refaz (`awaitingRecovery`). */
  pendingRecovery: PendingRecovery | null;
  createdAt: string;
  updatedAt: string;
}

/** Resultado que espera a aprovação do usuário: de quem é e a mensagem que o traz (espelha `AwaitingStep` no núcleo). */
export interface AwaitingStep {
  agentId: string;
  messageId: string;
}

/** Publicação confirmada antes de um pedido: com o pedido parado antes de mudar algo, os agentes dela ainda recebem. */
export interface PreviousPublication {
  runId: string;
  /** Agentes daquela publicação, na ordem (os do pedido, o Publicador e os que vêm depois dele). */
  agentIds: string[];
}

/** Em que pé a execução está, no painel Acompanhar execuções (regra `Run::activity` do núcleo). */
export type RunActivity = 'running' | 'waitingForUser' | 'done' | 'stopped';

/** Resposta de um agente numa execução, sem o texto: basta para o progresso de cada agente e os votos do painel. */
export interface RunStep {
  agentId: string;
  runId: string;
  step: StepKind | null;
  verdict: Verdict | null;
  status: MessageStatus;
}

/** Conversa de fila no painel Acompanhar execuções: a execução mais recente e os totais de todas as execuções dela. */
export interface RunOverview {
  conversationId: string;
  title: string;
  queueId: string | null;
  run: Run;
  activity: RunActivity;
  /** Tokens das respostas dos agentes (entrada e saída de cada uma). */
  tokens: number;
  /** Tempo de todas as execuções, do início à última atualização de cada uma. */
  elapsedMs: number;
  steps: RunStep[];
}

/** Conversas em cada situação (sempre de todas, qualquer que seja o filtro). */
export type RunActivityCounts = Record<RunActivity, number>;

export interface RunOverviewPage {
  items: RunOverview[];
  counts: RunActivityCounts;
  /** Conversas no filtro pedido, em todas as páginas. */
  total: number;
}

/** Threads abertas de um MR, pelo tipo do primeiro comentário. */
export interface ThreadCounts {
  blockers: number;
  warnings: number;
  suggestions: number;
  others: number;
}

/** Job de uma pipeline; `status` é o do GitLab (success, failed, running, manual...). */
/** O que o clique num job faz no GitLab (chaves do núcleo). */
export type JobAction = 'play' | 'retry' | 'cancel';

export interface PipelineJob {
  id: number;
  name: string;
  stage: string;
  status: string;
  /** Job que publica o snapshot (o núcleo decide pelo nome). */
  isSnapshot: boolean;
  /** Nulo: só consulta (pipeline antiga, MR fechado ou job esperando os estágios anteriores). */
  action: JobAction | null;
  /** Pode falhar (ou esperar o clique) sem segurar a pipeline; o resumo do estágio o ignora, como o GitLab. */
  allowFailure: boolean;
}

/** Um estágio da pipeline: um círculo no trilho, com o estado resumido dos jobs (calculado no núcleo). */
export interface PipelineStage {
  name: string;
  status: string;
  hasSnapshot: boolean;
  jobs: PipelineJob[];
}

export interface PipelineSummary {
  id: number;
  status: string;
  source: string | null;
  url: string;
  createdAt: string;
  stages: PipelineStage[];
}

/** Snapshot do MR: estado do job mais recente e a última versão publicada. */
export interface SnapshotBuild {
  pipelineId: number;
  jobId: number;
  status: string;
  version: string | null;
}

/** Sinal da última pipeline do MR (calculado no núcleo); nulo: cancelada, pulada, manual ou sem pipeline. */
export type PipelineSignal = 'running' | 'success' | 'failed';

/** Um MR da conversa, como a aba MRs mostra (espelha domain/merge_request.rs). */
export interface MergeRequestOverview {
  project: string;
  /** GitLab (merge request, `!123`) ou GitHub (pull request, `#123`). */
  codeHost: CodeHost;
  iid: number;
  title: string;
  url: string;
  state: string;
  draft: boolean;
  sourceBranch: string;
  targetBranch: string;
  threads: ThreadCounts;
  /** Da mais recente para a mais antiga. */
  pipelines: PipelineSummary[];
  snapshot: SnapshotBuild | null;
  /** MR aberto ainda sem pipeline: cabe iniciar uma (com pipeline, os jobs dela têm as ações). */
  canStartPipeline: boolean;
  pipelineSignal: PipelineSignal | null;
  /** MR aberto: commits da branch alvo que faltam na da tarefa (ela está atrás). Nulo: o GitLab não informou. */
  behindTargetCommits: number | null;
}

export interface ConversationMergeRequests {
  mergeRequests: MergeRequestOverview[];
  /** Repositórios cuja consulta falhou (os outros aparecem). */
  errors: string[];
}

export type FileChangeKind = 'added' | 'modified' | 'deleted' | 'renamed';

/** Um arquivo alterado na branch, comparado com a base. */
export interface ChangedFile {
  path: string;
  /** Caminho anterior, quando o arquivo foi renomeado. */
  oldPath: string | null;
  kind: FileChangeKind;
  additions: number;
  deletions: number;
  binary: boolean;
  /** Ainda sem commit na cópia isolada. */
  uncommitted: boolean;
  /** Só os trechos `@@` do diff unificado. */
  patch: string;
  /** Patch grande demais: chegou cortado. */
  truncated: boolean;
}

/** De onde saíram as alterações: a cópia isolada, a branch no repositório local ou nenhum dos dois. */
export type ChangesSource = 'workCopy' | 'branch' | 'branchBeforeCopy' | 'unavailable';

/** Um commit da branch da tarefa, desde onde ela saiu da base. */
export interface BranchCommit {
  hash: string;
  shortHash: string;
  subject: string;
  author: string;
  /** ISO 8601. */
  committedAt: string;
}

/** Intervalo do diff por hash: `from` nulo é onde a branch saiu da base; `to` nulo, a versão atual. */
export interface ChangesRange {
  from: string | null;
  to: string | null;
}

export interface RepositoryChanges {
  project: string;
  branch: string;
  baseBranch: string | null;
  source: ChangesSource;
  files: ChangedFile[];
  error: string | null;
  /** Do mais novo ao mais antigo. */
  commits: BranchCommit[];
  /** O intervalo que o diff mostra (o pedido, se valeu para a branch; senão, o padrão). */
  range: ChangesRange;
}

export type IssueFieldKind = 'state' | 'priority' | 'type' | 'assignee' | 'other';

export interface IssueField {
  name: string;
  value: string;
  kind: IssueFieldKind;
  /** Cores do valor no YouTrack. */
  color: { background: string; foreground: string } | null;
}

export interface IssueUser {
  login: string;
  name: string;
}

export interface IssueComment {
  /** Identificador no YouTrack (para apagar). */
  id: string;
  author: IssueUser | null;
  /** Escrito pelo usuário do token: só esses ganham o botão de apagar. */
  isMine: boolean;
  /** Markdown do YouTrack. */
  text: string;
  createdAt: string | null;
}

/** A tarefa do YouTrack como a aba mostra. */
export interface IssueDetails {
  key: string;
  summary: string;
  description: string | null;
  url: string;
  reporter: IssueUser | null;
  createdAt: string | null;
  updatedAt: string | null;
  fields: IssueField[];
  tags: string[];
  comments: IssueComment[];
}

/** Chaves achadas nas branches, no plano e no pedido, e a primeira que existe no YouTrack. */
export interface ConversationTask {
  keys: string[];
  issue: IssueDetails | null;
  /** Algum comentário cita um MR da tarefa: cabe pedir a revisão por IA (`/dev-ia-review`). Regra do núcleo. */
  canRequestReview: boolean;
}

/** Conversa aberta: só as mensagens mais recentes; as anteriores vêm por página ao rolar para cima. */
export interface ConversationView extends Conversation {
  hasOlderMessages: boolean;
  /** Chamadas de ferramenta das mensagens carregadas, gravadas no histórico (na ordem em que começaram). */
  toolCalls: ToolActivity[];
}

export interface MessagePage {
  messages: Message[];
  hasOlderMessages: boolean;
  /** Chamadas de ferramenta dessas mensagens, gravadas no histórico. */
  toolCalls: ToolActivity[];
}

/** O que deu errado na vez de um agente (chaves de `Trouble` no núcleo). */
export type Trouble = 'rejected' | 'blocked';

/** O problema que espera o usuário decidir quem refaz ("Quando der errado"): espelha `PendingRecovery` no núcleo. */
export interface PendingRecovery {
  trouble: Trouble;
  /** Quem reprovou ou bloqueou. */
  agentId: string;
  /** A mensagem da reprovação ou do bloqueio: o cartão aparece logo abaixo dela. */
  messageId: string;
  /** Nula: o Orquestrador não sugeriu ninguém (pediu você, ou não respondeu). */
  suggestion: { agentId: string; reason: string } | null;
  /** Por que a fila parou: o motivo do Orquestrador, as voltas seguidas sem você ou a falha dele. */
  reason: string;
  /** Quem você pode escolher para refazer, na ordem da fila. */
  candidateIds: string[];
  /** Sem sugestão, quem recebe a sua mensagem. */
  fallbackAgentId: string | null;
}

/** O que o usuário escolhe no cartão do problema (chaves de `RecoveryChoice` no núcleo). */
export type RecoveryChoice = { kind: 'sendTo'; agentId: string } | { kind: 'end' };

/** O LLM do Orquestrador do pedido, como está nas Configurações (sem modelo = o padrão). */
export interface OrchestratorLlm {
  model: { providerId: string; model: string } | null;
  effort: Effort;
}

export interface SendMessageParams {
  directMention?: boolean;
  conversationId?: string;
  /** Fila do chat novo; nulo = chat livre. */
  queueId: string | null;
  providerId: string;
  model: string;
  content: string;
  /** Anexos já enviados ao núcleo por attachments.add, na ordem do compositor. */
  attachmentIds: string[];
  effort: Effort;
  permissionMode: PermissionMode;
  /** Chat de fila com a execução parada: o agente que recebe a mensagem (a execução retoma nele). */
  resumeAgentId?: string;
  /** Depois dele (padrão: seguir a fila). */
  afterRecipient?: AfterRecipient;
  /** Pedido novo para uma parte da fila; sem ele, a fila inteira. */
  scope?: RequestScope;
  /** Pedido novo só de consulta: os agentes não alteram arquivos nem publicam. */
  readOnly?: boolean;
  /** A escolha automática que levou a mensagem (só registro). */
  routing?: RouteNote;
  /** Chat de fila: o LLM do Orquestrador, que decide quando algo dá errado. */
  orchestrator?: OrchestratorLlm;
}

export interface SendReceipt {
  conversationId: string;
  userMessageId: string;
  /** Resposta que começa já (chat livre); nula no chat de fila, cujas respostas chegam por message.created. */
  assistantMessageId: string | null;
}

/** Etapas do passo a passo obrigatório, na ordem (espelha domain/setup.rs). */
export type SetupStep = 'profile' | 'integrations' | 'git' | 'repositories' | 'providers' | 'done';
/** Hosts de código: pelo menos um conectado, cada um com a sua chave SSH. */
export type CodeHost = 'gitlab' | 'github';
export type IntegrationKind = CodeHost | 'youtrack';

/** Chave SSH dos agentes num host de código conectado. */
/** Identidade git dos agentes num host de código: nome, e-mail, chave SSH e assinatura GPG próprios. */
export interface HostGitIdentity {
  kind: CodeHost;
  /** Host SSH, tirado da URL da integração. */
  host: string;
  userName: string;
  userEmail: string;
  publicKeyPath: string;
  /** Conta que o host reconheceu pela chave ao salvar (`@ana`); ausente em identidades salvas antes de 18/12. */
  sshAccount?: string | null;
  signing: GpgSigning | null;
}

export interface GpgSigning {
  keyId: string;
  program: string;
}

/** Quem usa o Orquestra (primeira etapa da configuração). */
export interface UserProfile {
  name: string;
  /** Cor de fundo do avatar, `#RRGGBB`. */
  avatarColor: string;
}

/** Identidade git própria do Orquestra, usada só nos comandos dos agentes. */
export interface GitProfile {
  /** Uma por host de código conectado. */
  identities: HostGitIdentity[];
  verifiedAt: string;
}

export interface IntegrationConnection {
  kind: IntegrationKind;
  baseUrl: string;
  username: string;
  verifiedAt: string;
}

export interface ProviderCredential {
  providerId: string;
  verifiedAt: string;
}

export interface SetupStatus {
  completed: boolean;
  currentStep: SetupStep;
  /** Integrações que o "Remover" aceita agora: um host de código enquanto o outro continua conectado. */
  removableIntegrations: IntegrationKind[];
  /** Ausente nas configurações gravadas antes de a etapa do nome existir. */
  user: UserProfile | null;
  git: GitProfile | null;
  integrations: IntegrationConnection[];
  githubOwners?: string[];
  providers: ProviderCredential[];
  /** Pastas onde o núcleo procura os repositórios dos projetos. */
  repositoryRoots: string[];
}

/** Pasta raiz e se ela existe. */
export interface RepositoryRoot {
  path: string;
  found: boolean;
}

/** Repositório git achado numa pasta raiz. */
export interface LocalRepository {
  name: string;
  path: string;
  remoteUrl: string | null;
  /** Projeto no host de código (grupo/projeto); null quando o remote é de um servidor não conectado. */
  project: string | null;
  codeHost: CodeHost | null;
}

export interface RepositoryOverview {
  roots: RepositoryRoot[];
  repositories: LocalRepository[];
}

export interface SshKeyInfo {
  publicKeyPath: string;
  keyType: string;
  comment: string;
  fingerprint: string | null;
  hasPrivateKey: boolean;
}

export interface GpgKeyInfo {
  keyId: string;
  userId: string;
}

export interface GitEnvironment {
  gitVersion: string | null;
  suggestedUserName: string | null;
  suggestedUserEmail: string | null;
  sshKeys: SshKeyInfo[];
  gpgProgram: string | null;
  gpgKeys: GpgKeyInfo[];
}

/** Resultado de um "Testar conexão": deu certo ou não e a frase para a tela. */
export interface ConnectionCheck {
  ok: boolean;
  message: string;
}

/** Teste da chave SSH num host: com a conta que o host reconheceu (`@ana` no GitLab, `ana` no GitHub). */
export interface SshCheck extends ConnectionCheck {
  account?: string | null;
}

/** "Testar conexão" de um provedor de LLM: o resultado e a configuração depois do teste. */
export interface SetupConnectionCheck extends ConnectionCheck {
  setup: SetupStatus;
}

export interface SaveGitProfileParams {
  identities: { kind: CodeHost; userName: string; userEmail: string; publicKeyPath: string; signingKeyId: string | null }[];
}

/** O que o modelo está fazendo durante a resposta (espelha ActivityKind do núcleo). */
export type ActivityKind = 'thinking' | 'writing' | 'reading' | 'editing' | 'running' | 'searching' | 'browsing' | 'delegating' | 'tool';

export interface ChatActivity {
  kind: ActivityKind;
  /** Arquivo, comando ou busca em questão; no tipo `tool`, o nome da ferramenta. */
  detail: string | null;
}

/** Andamento de uma resposta: a atividade atual e os tokens de saída até aqui (nulos enquanto o provedor não informa). */
export interface ChatProgress {
  activity: ChatActivity | null;
  outputTokens: number | null;
}

export type CoreEvent =
  | { method: 'chat.delta'; params: { conversationId: string; messageId: string; delta: string } }
  | { method: 'chat.progress'; params: { conversationId: string; messageId: string } & ChatProgress }
  | {
      method: 'chat.done';
      params: {
        conversationId: string;
        messageId: string;
        finishReason: FinishReason;
        verdict?: Verdict | null;
        contextTokens?: number | null;
      };
    }
  | { method: 'chat.error'; params: { conversationId: string; messageId: string; message: string } }
  | { method: 'conversation.updated'; params: ConversationSummary }
  | { method: 'message.created'; params: { conversationId: string; message: Message } }
  | { method: 'run.updated'; params: { conversationId: string; run: Run } }
  | { method: 'catalog.updated'; params: ProviderInfo[] }
  | { method: 'tool.activity'; params: ToolActivity }
  | { method: 'configuration.changed'; params: { area: ConfigurationArea } };

/** O que a ferramenta faz (espelha domain/tools.rs): consulta, escreve num serviço, edita arquivos ou roda um comando. */
export type ToolAccess = 'read' | 'write' | 'edit' | 'command';

/** Grupo da ferramenta (espelha domain/tools.rs). Valores do núcleo: não renomear. */
export type ToolFamily = 'files' | 'terminal' | 'git' | 'gitlab' | 'github' | 'youtrack' | 'browser' | 'mcp' | 'orquestra';

/** Parte da configuração que o chat livre mudou (espelha `ConfigurationArea` no núcleo). Valores do núcleo: não renomear. */
export type ConfigurationArea = 'agents' | 'queues' | 'mcpServers';

/** Como mostrar o conteúdo de uma chamada das CLIs. */
export type PreviewFormat = 'command' | 'diff' | 'text';

/** Resumo pronto para ler de uma chamada das CLIs: o comando, o arquivo e o diff. */
export interface ToolPreview {
  summary: string;
  content: string | null;
  format: PreviewFormat;
}

/** Andamento de uma chamada de ferramenta. Valores do núcleo: não renomear. */
export type ToolCallStatus = 'awaitingApproval' | 'running' | 'done' | 'failed' | 'denied';

/** Chamada de ferramenta de um agente, ligada à resposta dele; a última situação de cada uma fica no histórico. */
export interface ToolActivity {
  conversationId: string;
  messageId: string;
  callId: string;
  family: ToolFamily;
  /** Servidor MCP personalizado que respondeu (família `mcp`); nas demais, `null`. */
  source: string | null;
  /** Nome da ferramenta no serviço (sem o prefixo) ou na CLI (Bash, Edit, apply_patch...). */
  tool: string;
  access: ToolAccess;
  status: ToolCallStatus;
  /** O que a chamada vai fazer: o usuário vê antes de aprovar. */
  arguments: unknown;
  /** Só nas ferramentas das CLIs: o comando, o arquivo e o diff. */
  preview: ToolPreview | null;
  detail: string | null;
}

export interface ToolSummary {
  name: string;
  description: string;
  access: ToolAccess;
}

/** Ferramentas que uma integração oferece aos agentes. */
export interface ToolGroup {
  integration: IntegrationKind;
  label: string;
  connected: boolean;
  /** Por que a lista não veio (serviço fora do ar, token recusado...). */
  error: string | null;
  tools: ToolSummary[];
}

/** Como o Orquestra fala com um servidor MCP personalizado; variáveis e cabeçalhos vêm só com os nomes. */
export type McpTransport =
  { type: 'stdio'; command: string; args: string[]; env: string[] } | { type: 'http'; url: string; headers: string[] };

/** Situação do servidor (espelha McpServerStatus no núcleo). */
export type McpServerStatus = 'connected' | 'failed' | 'disabled' | 'pending';

export interface McpToolView {
  name: string;
  description: string;
  /** Leitura roda direto; ação (`command`) segue o modo de permissão da conversa. */
  access: ToolAccess;
  /** O que o servidor marca; escolher de novo apaga a escolha do usuário. */
  defaultAccess: ToolAccess;
}

export interface McpServerView {
  id: string;
  name: string;
  /** Começo do nome das ferramentas para os agentes (`{prefixo}_{ferramenta}`). */
  prefix: string;
  enabled: boolean;
  transport: McpTransport;
  status: McpServerStatus;
  error: string | null;
  tools: McpToolView[];
}

/** Variável ou cabeçalho no cadastro; `value` nulo ao editar = manter o valor guardado no cofre. */
export interface McpSecretEntry {
  name: string;
  value: string | null;
}

export type McpTransportDraft =
  { type: 'stdio'; command: string; args: string[]; env: McpSecretEntry[] } | { type: 'http'; url: string; headers: McpSecretEntry[] };

export interface McpServerDraft {
  id?: string;
  name: string;
  transport: McpTransportDraft;
}

/** Origem do AGENTS.md de um provedor. Chaves persistidas no núcleo: não renomear. */
export type AgentsMdSource = 'global' | 'custom';

export interface ProviderAgentsMd {
  source: AgentsMdSource;
  /** Texto específico; fica guardado mesmo quando o provedor usa o global. */
  content: string;
}

/** AGENTS.md global e escolhas por provedor; o limite de tamanho vem do núcleo. */
export interface AgentsMdSettings {
  global: string;
  providers: Record<string, ProviderAgentsMd>;
  maxChars: number;
}

/** Idioma: a escolha do usuário, o efetivo e o do Windows (preferences.get). */
export interface PreferencesView {
  language: LanguagePreference;
  locale: Locale;
  systemLocale: Locale;
}
