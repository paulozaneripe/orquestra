import { Box, Text } from '@mantine/core';
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';

import { CHANGES_POLL_MS } from '../../config/changes';
import { CONVERSATION_VIEW_EMPTY, conversationViews, type ConversationView } from '../../config/conversationRail';
import { queuedMessagesHold } from '../../config/queuedMessages';
import { afterRecipientFor, isWaitingForUser, messageRecipients, recipientAgentIds } from '../../config/orchestration';
import { mentionedAgent } from '../../config/mentions';
import { mentionDefault, resumeOptionsOf } from '../../config/routing';
import type { DevIaReviewChatDraft } from '../../config/task';
import type { AfterRecipient, AgentProfile, RunStatus } from '../../core/types';
import { useAttachmentDraft } from '../../hooks/useAttachmentDraft';
import { useAutoRouting } from '../../hooks/useAutoRouting';
import { useConversationMergeRequests } from '../../hooks/useConversationMergeRequests';
import { useConversationResource } from '../../hooks/useConversationResource';
import { actsOnlyOnPublish, resolveQueueAgents, splitAtPublisher, useCurrentQueue } from '../../hooks/useCurrentQueue';
import { useElementHeight } from '../../hooks/useElementHeight';
import { useFileDrop } from '../../hooks/useFileDrop';
import { useQueuedMessageSender } from '../../hooks/useQueuedMessageSender';
import { useMessages, type Messages } from '../../i18n';
import {
  selectActiveMessages,
  selectActiveOlderMessages,
  selectActiveRun,
  selectIsActiveStreaming,
  useChatStore,
} from '../../stores/useChatStore';
import { useChangesStore } from '../../stores/useChangesStore';
import { useFindStore } from '../../stores/useFindStore';
import { useCoreStore } from '../../stores/useCoreStore';
import {
  discardQueuedMessage,
  enqueueMessage,
  requestSendNow,
  takeQueuedMessage,
  type QueuedMessage,
} from '../../stores/useQueuedMessagesStore';
import { selectIsYoutrackConnected, useSetupStore } from '../../stores/useSetupStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { useTaskStore } from '../../stores/useTaskStore';
import { useUiStore } from '../../stores/useUiStore';
import { changesUnavailableReason, taskUnavailableReason } from '../../utils/conversationRail';
import { uncommittedCount } from '../../utils/diff';
import { conversationPipelineSignal } from '../../utils/mergeRequests';
import { rememberAttachmentObjectUrl } from '../../utils/attachments';
import { notifyError } from '../../utils/notify';
import { failedAgentId, interruptedAgentId } from '../../utils/runProgress';
import { ConversationRail } from '../molecules/ConversationRail';
import { FileDropOverlay } from '../molecules/FileDropOverlay';
import { AutoRoutingStrip } from '../molecules/AutoRoutingStrip';
import { QueuedMessageList } from '../molecules/QueuedMessageList';
import { QueueRail } from '../molecules/QueueRail';
import { RunActionStrip } from '../molecules/RunActionStrip';
import { WorkingDots } from '../atoms/WorkingDots';
import { ChangesPanel } from '../organisms/ChangesPanel';
import { ChatHeader } from '../organisms/ChatHeader';
import { Composer } from '../organisms/Composer';
import { ComposerControls } from '../organisms/ComposerControls';
import { EmptyState } from '../organisms/EmptyState';
import { MergeRequestsPanel } from '../organisms/MergeRequestsPanel';
import { MessageList } from '../organisms/MessageList';
import { AgentEditorModal } from '../organisms/AgentEditorModal';
import { AgentsMdEditorModal } from '../organisms/AgentsMdEditorModal';
import { ConversationSearchModal } from '../organisms/ConversationSearchModal';
import { McpServerEditorModal } from '../organisms/McpServerEditorModal';
import { QueueEditorModal } from '../organisms/QueueEditorModal';
import { RunOverviewPanel } from '../organisms/RunOverviewPanel';
import { SettingsModal } from '../organisms/SettingsModal';
import { Sidebar } from '../organisms/Sidebar';
import { TaskPanel } from '../organisms/TaskPanel';
import { AppLayout } from '../templates/AppLayout';
import classes from './ChatPage.module.css';

/** O que o campo de mensagem sugere enquanto a execução espera o usuário (ou depois de uma falha, a quem vai a mensagem). */
function composerPlaceholder(
  status: RunStatus | undefined,
  recipient: AgentProfile | undefined,
  after: AfterRecipient,
  canMention: boolean,
  texts: Messages['chat']['page']['placeholder'],
): string | undefined {
  if (status === 'awaitingPlanApproval') return texts.planApproval;
  if (status === 'awaitingBlockerAnswer') return texts.blockerAnswer;
  if (status === 'awaitingStepApproval') return texts.stepApproval;
  if (status === 'awaitingRecovery') return texts.recovery;
  if (recipient && after === 'returnToPrevious') return texts.recipientReturns(recipient.name);
  if (recipient) return texts.recipientFollows(recipient.name);
  return canMention ? texts.queue : undefined;
}

export function ChatPage() {
  const m = useMessages();
  const [draft, setDraft] = useState('');
  // Altura do campo flutuante (cresce com os anexos e o texto): a conversa reserva esse espaço no fim.
  const { ref: composerDockRef, height: composerDockHeight, element: composerDock } = useElementHeight<HTMLDivElement>();
  // Do fim do campo de mensagem ao fim da janela (controles e aviso embaixo dele): onde a barra de rolagem do chat termina.
  const composerSlotRef = useRef<HTMLDivElement>(null);
  const [inputBottomInset, setInputBottomInset] = useState(0);
  useLayoutEffect(() => {
    const slot = composerSlotRef.current;
    if (composerDock && slot)
      setInputBottomInset(Math.round(composerDock.getBoundingClientRect().bottom - slot.getBoundingClientRect().bottom));
  }, [composerDockHeight, composerDock]);
  const messages = useChatStore(selectActiveMessages);
  const isStreaming = useChatStore(selectIsActiveStreaming);
  const activeConversationId = useChatStore((s) => s.activeConversationId);
  const olderMessages = useChatStore(selectActiveOlderMessages);
  const lastError = useChatStore((s) => s.lastError);
  const { sendMessage, cancelActive, approvePlan, discardPlan, dismissBlocker, resumeRun, deliver, loadOlderMessages, clearError } =
    useChatStore.getState();
  const run = useChatStore(selectActiveRun);
  const agents = useCoreStore((s) => s.agents);
  // O painel Acompanhar execuções cobre a conversa, que fica montada por baixo (rolagem e rascunho intactos).
  const isRunOverviewOpen = useUiStore((s) => s.mainView === 'runOverview');
  const isSidebarOpen = useSettingsStore((s) => s.isSidebarOpen);
  const sidebarWidth = useSettingsStore((s) => s.sidebarWidth);
  const setSidebarWidth = useSettingsStore((s) => s.setSidebarWidth);
  const isCoreOnline = useCoreStore((s) => s.status === 'online');
  const attachments = useAttachmentDraft();
  const { queue, lockedReason } = useCurrentQueue();
  // Fila e agentes vêm das lojas (mesma referência entre renderizações): a lista só muda quando eles mudam.
  const { requestAgents, publishAgentIds } = useMemo(() => {
    if (!queue) return { requestAgents: [], publishAgentIds: [] };
    const { requestAgents, publicationAgents } = splitAtPublisher(resolveQueueAgents(queue, agents));
    return { requestAgents, publishAgentIds: publicationAgents.map((agent) => agent.id) };
  }, [queue, agents]);
  const isDecidingRun = useChatStore((s) => s.decidingRunConversationId !== null);
  // Com a execução parada: quem pode receber a mensagem (seguindo a fila ou com volta) e quem falhou (a mensagem vai para
  // ele, salvo um @ no texto). Sem falha nem @, o LLM do Orquestrador escolhe quem atende.
  const recipients = useMemo(() => (run ? messageRecipients(run, agents, publishAgentIds) : []), [run, agents, publishAgentIds]);
  const resumable = run ? recipientAgentIds(run, agents, 'followQueue', publishAgentIds) : [];
  const failedAgent = run ? failedAgentId(run, messages, resumable) : null;
  // Interrompido (parar ou "Enviar agora"), a mensagem continua com o agente da vez, e não volta ao início da fila.
  const interruptedAgent = run ? interruptedAgentId(run, messages, resumable) : null;
  const stoppedAgent = failedAgent ?? interruptedAgent;
  const recipientEntry = recipients.find((entry) => entry.agentId === stoppedAgent);
  const recipient = recipientEntry && agents.find((agent) => agent.id === recipientEntry.agentId);
  // Uma falha durante uma mensagem com volta continua voltando.
  const defaultAfter: AfterRecipient = run?.returnPoint ? 'returnToPrevious' : 'followQueue';
  const after: AfterRecipient = recipientEntry ? afterRecipientFor(recipientEntry, defaultAfter) : 'followQueue';
  // Quem o @ pode chamar: os agentes de um pedido novo e, com a execução parada, também os que só atuam nela (o Publicador e
  // quem vem depois dele, com algo publicado ou pronto para publicar). Com uma decisão esperando, a mensagem é a resposta.
  const mentionables = useMemo(() => {
    if (isWaitingForUser(run)) return [];
    const onlyInRun = recipients.flatMap(({ agentId }) => agents.find((agent) => agent.id === agentId) ?? []);
    const publisher = !run?.repositories.length ? agents.filter((a) => a.role === 'publisher' && publishAgentIds.includes(a.id)) : [];
    return [...new Set([...requestAgents, ...onlyInRun, ...publisher])];
  }, [run, requestAgents, recipients, agents, publishAgentIds]);
  // Quem atende: o agente chamado com @, o agente em que a execução parou ou quem o LLM do Orquestrador escolher.
  const canAutoRoute = requestAgents.length > 0 && !isWaitingForUser(run);
  const mentionDefaultOf = (text: string) => {
    const agent = mentionedAgent(text, mentionables);
    if (!agent) return undefined;
    return mentionDefault(agent.id, {
      recipients,
      stopped: recipient ? { agentId: recipient.id, after } : null,
    });
  };
  const routesAutomatically = (text: string) => mentionDefaultOf(text) !== undefined || (canAutoRoute && !recipient && text.trim() !== '');
  const newChatQueueId = useChatStore((s) => s.newChatQueueId);
  const resumeOptions = useMemo(() => resumeOptionsOf(recipients), [recipients]);
  const autoRouting = useAutoRouting({
    conversationId: activeConversationId,
    queueId: newChatQueueId,
    resume: resumeOptions,
    send: sendMessage,
  });
  const isDraggingFiles = useFileDrop(attachments.addFiles, isCoreOnline && lockedReason === null);
  // A vista escolhida vale para a conversa em que foi escolhida; outra conversa abre no chat.
  const [viewChoice, setViewChoice] = useState<{ conversationId: string | null; view: ConversationView }>({
    conversationId: null,
    view: 'chat',
  });
  // Barra só em conversa de fila com contexto: o plano já declarou os repositórios.
  const railConversationId = run && run.repositories.length > 0 ? activeConversationId : null;
  const railViews = conversationViews(useSetupStore(selectIsYoutrackConnected));
  const isChoiceAvailable = viewChoice.conversationId === railConversationId && railViews.includes(viewChoice.view);
  const view = railConversationId && isChoiceAvailable ? viewChoice.view : 'chat';
  const mergeRequests = useConversationMergeRequests(railConversationId, run, view === 'mergeRequests');
  const openMergeRequests = mergeRequests.result?.mergeRequests ?? [];
  const isRunRunning = run?.status === 'running';
  // O diff muda a cada agente (e, com a aba aberta, enquanto eles trabalham); a tarefa, quando a execução muda de situação.
  const changes = useConversationResource(useChangesStore, railConversationId, {
    refreshKey: run ? `${run.id}:${run.status}:${run.nextIndex}` : null,
    isPanelOpen: view === 'changes',
    pollMs: isRunRunning ? CHANGES_POLL_MS : null,
  });
  // Sem o YouTrack não há a aba Tarefa: nada a ler.
  const task = useConversationResource(useTaskStore, railViews.includes('task') ? railConversationId : null, {
    refreshKey: run ? `${run.id}:${run.status}` : null,
    isPanelOpen: view === 'task',
    pollMs: null,
  });

  // Localizar (Ctrl+F) acha o que foi dito lá atrás: com a busca aberta, as mensagens anteriores vão sendo carregadas.
  const isFinding = useFindStore((s) => s.isOpen);
  useEffect(() => {
    if (isFinding && activeConversationId && olderMessages.hasOlder && !olderMessages.isLoading)
      void loadOlderMessages(activeConversationId);
  }, [isFinding, activeConversationId, olderMessages, loadOlderMessages]);

  // Recusas do núcleo (envio, mensagens anteriores) aparecem como aviso.
  useEffect(() => {
    if (!lastError) return;
    notifyError(m.chat.page.actionFailed, lastError);
    clearError();
  }, [lastError, clearError, m]);

  // Cursor no fim do campo (depois do texto que entrou nele), para o usuário continuar escrevendo.
  const focusComposerEnd = () =>
    requestAnimationFrame(() => {
      const textarea = composerSlotRef.current?.querySelector('textarea');
      if (!textarea) return;
      textarea.focus();
      textarea.setSelectionRange(textarea.value.length, textarea.value.length);
      textarea.scrollTop = textarea.scrollHeight;
    });

  // Vindo de uma aba (ex.: o code review da tarefa): o texto entra no campo, abaixo do que já estava escrito, e a imagem como
  // anexo, sem enviar; o chat volta à frente com o cursor no fim do campo, para o usuário revisar e enviar.
  const draftToChat = ({ text, image }: DevIaReviewChatDraft) => {
    if (image) attachments.addFiles([image]);
    setDraft((current) => (current.trim() ? `${current.trimEnd()}\n\n${text}` : text));
    setViewChoice({ conversationId: railConversationId, view: 'chat' });
    focusComposerEnd();
  };

  // Pedido de manutenção do MR (ex.: sincronizar a branch com a alvo): chama o Publicador, com volta, se ele pode receber
  // (depois da publicação confirmada é assim que ele recebe, como para tratar as threads do MR).
  const draftToPublisher = (text: string) => {
    const publisher = agents.find(
      (agent) =>
        actsOnlyOnPublish(agent) && recipients.some(({ agentId, modes }) => agentId === agent.id && modes.includes('returnToPrevious')),
    );
    draftToChat({ text: publisher ? `@${publisher.name} ${text}` : text, image: null });
  };

  // Chat livre aberto com o pedido começado (ex.: "Descrever no chat livre" das filas): o texto ocupa o campo, sem enviar.
  const composerPrefill = useUiStore((s) => s.composerPrefill);
  useEffect(() => {
    if (composerPrefill === null) return;
    setDraft(composerPrefill);
    useUiStore.getState().clearComposerPrefill();
    focusComposerEnd();
  }, [composerPrefill]);

  // Mensagens escritas enquanto a IA trabalha: saem quando a resposta termina, como se o usuário enviasse naquela hora
  // O texto volta para o campo, abaixo do que já estava escrito.
  const returnToComposer = (text: string) => {
    setDraft((current) => (current.trim() ? `${current.trimEnd()}\n\n${text}` : text));
    focusComposerEnd();
  };
  // (para quem a fila aponta então), ou na hora com "Enviar agora", que interrompe a resposta.
  const queuedHold = autoRouting.flow ? 'decision' : queuedMessagesHold(isStreaming, run?.status, messages.at(-1));
  const sendQueued = async (queued: QueuedMessage) => {
    const infos = queued.attachments.flatMap((attachment) => (attachment.info ? [attachment.info] : []));
    const rememberPreviews = () => {
      for (const attachment of queued.attachments) {
        if (attachment.info && attachment.previewUrl) rememberAttachmentObjectUrl(attachment.info.id, attachment.previewUrl);
      }
    };
    // Com a escolha automática, ela decide na hora do envio; uma pergunta ou um erro deixam a mensagem no cartão.
    if (!queued.isNewRequest && routesAutomatically(queued.text) && !autoRouting.flow)
      return autoRouting.start({
        content: queued.text,
        attachments: infos,
        mentionDefault: mentionDefaultOf(queued.text),
        onSent: rememberPreviews,
        onReturn: (restored) => {
          returnToComposer(restored);
          attachments.restore(queued.attachments);
        },
        onSendFailed: () => undefined,
      });
    // Como pedido novo: a fila inteira, do início.
    const target = queued.isNewRequest ? undefined : recipient;
    const isSent = await sendMessage(queued.text, infos, { resumeAgentId: target?.id, afterRecipient: target && after });
    if (isSent) rememberPreviews();
    return isSent;
  };
  // Parar leva um instante (os comandos do agente são encerrados e a cópia de trabalho, fechada): o botão avisa até lá.
  const [stoppingConversationId, setStoppingConversationId] = useState<string | null>(null);
  const isStopping = isStreaming && stoppingConversationId === activeConversationId;
  useEffect(() => {
    if (!isStreaming) setStoppingConversationId((stopping) => (stopping === activeConversationId ? null : stopping));
  }, [isStreaming, activeConversationId]);
  const stopActive = async () => {
    setStoppingConversationId(activeConversationId);
    const isCancelled = await cancelActive().catch(() => false);
    if (!isCancelled) setStoppingConversationId(null);
  };
  const { queued } = useQueuedMessageSender({
    conversationId: activeConversationId,
    hold: queuedHold,
    paused: Boolean(autoRouting.flow || autoRouting.preview),
    send: sendQueued,
    cancel: stopActive,
  });
  // Editar: o texto volta para o campo (abaixo do que já estava escrito) e os anexos também.
  const editQueued = (id: string) => {
    if (!activeConversationId) return;
    const message = takeQueuedMessage(activeConversationId, id);
    if (!message) return;
    setDraft((current) => (current.trim() ? `${current.trimEnd()}\n\n${message.text}` : message.text));
    attachments.restore(message.attachments);
    focusComposerEnd();
  };

  // O texto sai do compositor na hora; se o núcleo recusar, volta (e os anexos ficam até o envio dar certo).
  // Durante a resposta, a mensagem vai para a fila com os anexos.
  const submit = async () => {
    if (autoRouting.flow) {
      if (autoRouting.flow.phase === 'clarify' && draft.trim()) {
        autoRouting.reply(draft);
        setDraft('');
      }
      return;
    }
    if (isStreaming && activeConversationId) {
      enqueueMessage(activeConversationId, draft.trim(), attachments.takeAll());
      setDraft('');
      return;
    }
    const content = draft;
    const sent = attachments.readyAttachments;
    setDraft('');
    const markSent = () => attachments.markSent(sent);
    // Escolha automática: os anexos ficam no campo até a mensagem sair; cancelada, o texto volta.
    if (routesAutomatically(content)) {
      void autoRouting.start({
        content,
        attachments: sent,
        mentionDefault: mentionDefaultOf(content),
        onSent: markSent,
        onReturn: returnToComposer,
        onSendFailed: returnToComposer,
      });
      return;
    }
    const isSent = await sendMessage(content, sent, {
      resumeAgentId: recipient?.id,
      afterRecipient: recipient && after,
    });
    if (!isSent) {
      setDraft((current) => current || content);
      return;
    }
    markSent();
  };
  const visibleMessages = useMemo(() => {
    const preview = autoRouting.preview;
    return preview && preview.lastId === messages.at(-1)?.id ? [...messages, preview.message] : messages;
  }, [messages, autoRouting.preview]);
  const hasMessages = visibleMessages.length > 0;
  const isRouting = autoRouting.flow?.phase === 'routing';
  const isClarifying = autoRouting.flow?.phase === 'clarify';
  const decisions = (
    <>
      {!autoRouting.flow && !autoRouting.preview && run && (
        <RunActionStrip
          run={run}
          agents={agents}
          isDecidingRun={isDecidingRun}
          onApprovePlan={(choices) => void approvePlan(choices)}
          onDiscardPlan={() => void discardPlan()}
          onDeliver={() => void deliver()}
          onDismissBlocker={() => void dismissBlocker()}
          failedAgentId={failedAgent}
          onResume={() => void resumeRun()}
        />
      )}
      {autoRouting.flow && autoRouting.flow.phase !== 'routing' && (
        <AutoRoutingStrip
          flow={autoRouting.flow}
          agents={agents}
          onCancel={autoRouting.cancel}
          onRetry={autoRouting.retry}
          onChoose={autoRouting.choose}
          onConfirm={autoRouting.confirm}
          onSendToWholeQueue={autoRouting.sendToWholeQueue}
        />
      )}
    </>
  );
  const composer = (
    <>
      {activeConversationId && (
        <QueuedMessageList
          messages={queued}
          hold={queuedHold}
          onSendNow={(id, isNewRequest) => requestSendNow(activeConversationId, id, isNewRequest)}
          canSendAsNewRequest={Boolean(run)}
          onEdit={editQueued}
          onRemove={(id) => discardQueuedMessage(activeConversationId, id)}
        />
      )}
      <div ref={composerSlotRef} className={hasMessages ? classes.composerSlot : undefined}>
        {isRouting && (
          <div className={classes.routingStatus} role="status" data-testid="auto-routing" data-phase="routing">
            <WorkingDots />
            {m.runs.autoRouting.identifying}
          </div>
        )}
        <Composer
          key={activeConversationId ?? 'new'}
          value={draft}
          onChange={setDraft}
          onSubmit={() => void submit()}
          onStop={() => void stopActive()}
          onCancelRouting={isRouting ? autoRouting.cancel : undefined}
          isStopping={isStopping}
          isStreaming={isStreaming}
          autoFocus
          attachments={attachments.items}
          isAttachmentBlocked={attachments.isBlocked || Boolean(autoRouting.flow && (!isClarifying || !draft.trim()))}
          onAddFiles={attachments.addFiles}
          onRemoveAttachment={attachments.remove}
          lockedReason={lockedReason}
          placeholder={
            isClarifying
              ? m.runs.decision.placeholder
              : autoRouting.flow && !isRouting
                ? m.runs.decision.choose
                : composerPlaceholder(run?.status, recipient, after, mentionables.length > 0, m.chat.page.placeholder)
          }
          mentionables={autoRouting.flow ? [] : mentionables}
        />
      </div>
      <ComposerControls />
    </>
  );

  return (
    <AppLayout sidebar={<Sidebar />} isSidebarOpen={isSidebarOpen} sidebarWidth={sidebarWidth} onSidebarResize={setSidebarWidth}>
      <ChatHeader />
      {isRunOverviewOpen && <RunOverviewPanel />}
      {hasMessages && run && !isRunOverviewOpen && (
        <QueueRail
          run={run}
          agents={agents}
          messages={messages}
          queueName={queue?.name ?? null}
          publishAgentIds={publishAgentIds}
          queueAgentIds={queue?.agentIds ?? []}
        />
      )}
      {hasMessages ? (
        <Box
          className={classes.body}
          data-rail={railConversationId ? true : undefined}
          data-queue-rail={run ? true : undefined}
          data-covered={isRunOverviewOpen || undefined}
          {...(isRunOverviewOpen && { inert: '' })}
        >
          {/* Fora do chat, ele continua montado (rolagem, fila e rascunho intactos), só escondido. */}
          {/* `inert` sem tipo no React 18: vai como atributo, e o chat escondido não recebe foco nem teclado. */}
          <Box className={classes.chat} data-hidden={view !== 'chat' || undefined} {...(view !== 'chat' && { inert: '' })}>
            <MessageList
              key={activeConversationId ?? 'new'}
              messages={visibleMessages}
              decisions={decisions}
              hasOlderMessages={olderMessages.hasOlder}
              isLoadingOlder={olderMessages.isLoading}
              onLoadOlder={() => activeConversationId && void loadOlderMessages(activeConversationId)}
              bottomInset={composerDockHeight}
              scrollbarBottomInset={inputBottomInset}
              isResponding={isStreaming}
            />
            <div ref={composerDockRef} className={classes.composerDock}>
              <Box px={24} pb={10} maw={828} w="100%" mx="auto" className={classes.composerColumn}>
                {composer}
                <Text size="xs" c="dimmed" ta="center" mt={8}>
                  {m.chat.page.disclaimer}
                </Text>
              </Box>
            </div>
          </Box>
          {railConversationId && view === 'mergeRequests' && (
            <MergeRequestsPanel conversationId={railConversationId} entry={mergeRequests} onDraftToChat={draftToPublisher} />
          )}
          {railConversationId && view === 'changes' && (
            <ChangesPanel conversationId={railConversationId} entry={changes} isRunning={isRunRunning} mergeRequests={openMergeRequests} />
          )}
          {railConversationId && view === 'task' && (
            <TaskPanel conversationId={railConversationId} entry={task} onDraftToChat={draftToChat} />
          )}
          {railConversationId && (
            <ConversationRail
              views={railViews}
              view={view}
              onChange={(chosen) => setViewChoice({ conversationId: railConversationId, view: chosen })}
              unavailable={{
                mergeRequests: openMergeRequests.length > 0 ? undefined : (mergeRequests.error ?? CONVERSATION_VIEW_EMPTY.mergeRequests),
                changes: changesUnavailableReason(changes),
                task: taskUnavailableReason(task),
              }}
              pipelineSignal={conversationPipelineSignal(openMergeRequests)}
              pendingChanges={uncommittedCount(changes.result ?? [])}
            />
          )}
        </Box>
      ) : (
        !isRunOverviewOpen && <EmptyState composer={composer} />
      )}
      <SettingsModal />
      <QueueEditorModal />
      {/* Por último: o editor de agente abre por cima das configurações e do editor de fila. */}
      <AgentEditorModal />
      <AgentsMdEditorModal />
      <McpServerEditorModal />
      <ConversationSearchModal />
      {isDraggingFiles && <FileDropOverlay />}
    </AppLayout>
  );
}
