import { Alert, Badge, Box, Group, Text, Tooltip } from '@mantine/core';
import { IconAlertTriangle, IconSparkles } from '@tabler/icons-react';
import { memo, useMemo } from 'react';

import { mentionedAgent } from '../../config/mentions';
import { stepLabel, VERDICT_COLOR, verdictLabel } from '../../config/orchestration';
import { routeChoiceLabel } from '../../config/routing';
import type { Message, RouteNote } from '../../core/types';
import { useMessages } from '../../i18n';
import { selectActiveRun, selectIsActiveStreaming, useChatStore } from '../../stores/useChatStore';
import { findModelName, useCoreStore } from '../../stores/useCoreStore';
import { AgentIcon } from '../atoms/AgentIcon';
import { MentionedText } from '../atoms/MentionedText';
import { ProviderIcon } from '../atoms/ProviderIcon';
import { MarkdownContent } from '../molecules/MarkdownContent';
import { MessageAttachments } from '../molecules/MessageAttachments';
import { MessageActions } from '../molecules/MessageActions';
import { DecisionRecord } from '../molecules/Decision';
import { RecoveryDecisionCard } from '../molecules/RecoveryDecisionCard';
import { StepDecisionCard } from '../molecules/StepDecisionCard';
import { ToolCallList } from '../molecules/ToolCallList';
import { RichBlockContext } from '../molecules/rich/RichBlockContext';
import { WorkingStatusLine } from '../molecules/WorkingStatusLine';
import classes from './MessageItem.module.css';

/** A escolha automática que levou a mensagem, discreta abaixo dela; o motivo aparece ao passar o mouse. */
function RoutingLine({ routing, content }: { routing: RouteNote; content: string }) {
  const m = useMessages().runs;
  const agents = useCoreStore((s) => s.agents);
  // Conversas antigas também gravavam a escolha em chamadas diretas.
  if (routing.manual || (routing.choice.agentId && mentionedAgent(content, agents)?.id === routing.choice.agentId)) return null;
  return (
    <Tooltip label={routing.reason} disabled={!routing.reason} openDelay={300} multiline maw={360} withinPortal>
      <Group gap={4} wrap="nowrap" className={classes.routingLine} data-testid="message-routing">
        <IconSparkles size={12} />
        <Text size="xs" c="dimmed" truncate>
          {m.autoRouting.chosen(routeChoiceLabel(routing.choice, agents, m))}
        </Text>
      </Group>
    </Tooltip>
  );
}

function UserMessage({ message }: { message: Message }) {
  const turns = message.routing?.turns ?? [];
  const suffix = turns
    .filter((t) => t.clarification)
    .map((t) => '\n\n' + t.question + '\n' + t.answer)
    .join('');
  const original = suffix && message.content.endsWith(suffix) ? message.content.slice(0, -suffix.length) : message.content;
  return (
    <>
      <Box className={classes.userRow} data-testid="user-message">
        {message.attachments.length > 0 && <MessageAttachments attachments={message.attachments} />}
        {original && (
          <Box className={classes.userBubble}>
            <MentionedText text={original} />
          </Box>
        )}
        {!turns.length && message.routing && <RoutingLine routing={message.routing} content={message.content} />}
        <Box className={classes.userActions}>
          <MessageActions content={original} attachments={message.attachments} />
        </Box>
      </Box>
      {turns.map((turn, i) => (
        <DecisionRecord key={i} turn={turn}>
          {i === turns.length - 1 && message.routing && <RoutingLine routing={message.routing} content={original} />}
        </DecisionRecord>
      ))}
    </>
  );
}

/** Quem respondeu: no chat de fila o agente (com a etapa, o modelo e o veredito); no chat livre o modelo. */
function AuthorLine({ message }: { message: Message }) {
  const m = useMessages();
  const providers = useCoreStore((s) => s.providers);
  const agent = useCoreStore((s) => s.agents.find((a) => a.id === message.agentId));
  const modelName = message.model ? findModelName(providers, message.providerId, message.model) : null;
  if (!message.agentId) {
    return (
      <Group gap={8} mb={6}>
        <ProviderIcon providerId={message.providerId} size={28} />
        <Text size="xs" c="dimmed">
          {modelName}
        </Text>
      </Group>
    );
  }
  return (
    <Group gap={8} mb={6} wrap="nowrap" data-testid="message-agent">
      {agent ? <AgentIcon appearance={agent.appearance} size={28} /> : <ProviderIcon providerId={message.providerId} size={28} />}
      <Text size="sm" fw={600} c="var(--o-text)">
        {agent?.name ?? m.chat.message.removedAgent}
      </Text>
      {message.step && (
        <Text size="xs" c="dimmed" style={{ flexShrink: 0 }}>
          {stepLabel(message.step)}
          {modelName && ' ·'}
        </Text>
      )}
      {modelName && (
        <Group gap={5} wrap="nowrap" miw={0} data-testid="message-agent-model">
          <ProviderIcon providerId={message.providerId} size={16} />
          <Text size="xs" c="dimmed" truncate="end">
            {modelName}
          </Text>
        </Group>
      )}
      {message.verdict && (
        <Badge size="sm" variant="light" color={VERDICT_COLOR[message.verdict]} data-testid="message-verdict">
          {verdictLabel(message.verdict)}
        </Badge>
      )}
    </Group>
  );
}

/** Bloco de perguntas na resposta (o cartão de opções): a resposta do usuário a ele é o ajuste. */
const QUESTION_BLOCK = /```question\b/;

/** O resultado desta mensagem espera a aprovação do usuário: o cartão da decisão vem logo abaixo dele. */
function AwaitingStepDecision({ message }: { message: Message }) {
  const m = useMessages();
  const awaitingStep = useChatStore((s) => {
    const run = selectActiveRun(s);
    return run?.status === 'awaitingStepApproval' ? run.awaitingStep : null;
  });
  const agentName = useCoreStore((s) => s.agents.find((a) => a.id === awaitingStep?.agentId)?.name);
  if (awaitingStep?.messageId !== message.id) return null;
  return (
    <StepDecisionCard messageId={message.id} agentName={agentName ?? m.runs.someAgent} hasQuestion={QUESTION_BLOCK.test(message.content)} />
  );
}

/** A reprovação ou o bloqueio desta mensagem espera a decisão do usuário ("Quando der errado"): o cartão vem logo abaixo. */
function AwaitingRecoveryDecision({ message }: { message: Message }) {
  const pending = useChatStore((s) => {
    const run = selectActiveRun(s);
    return run?.status === 'awaitingRecovery' ? run.pendingRecovery : null;
  });
  if (pending?.messageId !== message.id) return null;
  return <RecoveryDecisionCard pending={pending} />;
}

function AssistantMessage({ message, isLatest, savedAnswer }: { message: Message; isLatest: boolean; savedAnswer?: string }) {
  const m = useMessages();
  const sendMessage = useChatStore((s) => s.sendMessage);
  const agents = useCoreStore((s) => s.agents);
  // Na fila, os juízes terminam fora de ordem: a última mensagem pode estar completa com a execução ainda andando.
  const isConversationBusy = useChatStore(selectIsActiveStreaming);
  const isStreaming = message.status === 'streaming';
  const richBlocks = useMemo(
    () => ({
      isStreaming,
      canAnswer: isLatest && message.status === 'complete' && !isConversationBusy,
      savedAnswer,
      onAnswer: (content: string) => sendMessage(content),
    }),
    [isStreaming, isLatest, message.status, isConversationBusy, sendMessage, savedAnswer],
  );

  return (
    <Box className={classes.assistantRow}>
      <AuthorLine message={message} />
      <ToolCallList messageId={message.id} />
      {message.content && (
        <Box className={isStreaming ? classes.streaming : undefined}>
          <RichBlockContext.Provider value={richBlocks}>
            <MarkdownContent content={message.content} mentionAgents={agents} />
          </RichBlockContext.Provider>
        </Box>
      )}
      {isStreaming && <WorkingStatusLine messageId={message.id} startedAt={message.createdAt} />}
      {message.status === 'cancelled' && (
        <Text size="xs" c="dimmed" mt={6}>
          {m.chat.message.cancelled}
        </Text>
      )}
      {message.isTruncated && (
        <Text size="xs" c="yellow" mt={6}>
          {m.chat.message.truncated}
        </Text>
      )}
      {message.status === 'error' && (
        <Alert mt={8} color="red" variant="light" icon={<IconAlertTriangle size={18} />} title={m.chat.message.failed}>
          {message.errorMessage ?? m.chat.message.unknownError}
        </Alert>
      )}
      {!isStreaming && message.content && (
        <Box className={classes.actions}>
          <MessageActions content={message.content} />
        </Box>
      )}
      {message.runId && <AwaitingStepDecision message={message} />}
      {message.runId && <AwaitingRecoveryDecision message={message} />}
    </Box>
  );
}

/** isLatest: última mensagem da conversa (só nela uma pergunta do modelo pode ser respondida). */
export const MessageItem = memo(function MessageItem({
  message,
  isLatest,
  savedAnswer,
}: {
  message: Message;
  isLatest: boolean;
  savedAnswer?: string;
}) {
  return message.role === 'user' ? (
    <UserMessage message={message} />
  ) : (
    <AssistantMessage message={message} isLatest={isLatest} savedAnswer={savedAnswer} />
  );
});
