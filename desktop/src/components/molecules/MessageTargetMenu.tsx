import { Badge, Menu, Text } from '@mantine/core';
import {
  IconArrowBackUp,
  IconArrowForwardUp,
  IconCheck,
  IconChevronDown,
  IconLifebuoy,
  IconListNumbers,
  IconPlayerTrackNext,
  IconSparkles,
  IconUser,
} from '@tabler/icons-react';

import { afterRecipientFor, type MessageRecipient } from '../../config/orchestration';
import { REQUEST_REACH_ORDER } from '../../config/requestScope';
import type { AfterRecipient, AgentProfile, RequestReach, RequestScope } from '../../core/types';
import { useMessages } from '../../i18n';
import { AgentIcon } from '../atoms/AgentIcon';

interface MessageTargetMenuProps {
  /** Quem pode receber a mensagem com a execução parada, na ordem dela, e em que modos (`messageRecipients`). */
  recipients: MessageRecipient[];
  agents: AgentProfile[];
  /** O agente da execução parada que recebe a mensagem; nulo: um pedido novo. */
  recipientId: string | null;
  after: AfterRecipient;
  onRecipientChange: (agentId: string, after: AfterRecipient) => void;
  /** Os agentes que podem atender um pedido novo (a fila antes do Publicador); vazio: o pedido novo vai à fila inteira. */
  requestAgents: AgentProfile[];
  /** A parte da fila que atende o pedido novo; nula: a fila inteira. */
  scope: RequestScope | null;
  /** Escolheu um pedido novo: a fila inteira (nulo) ou uma parte dela. */
  onNewRequest: (scope: RequestScope | null) => void;
  /** A escolha automática está ligada nas Configurações e cabe agora (o item Automático aparece). */
  canAutoRoute: boolean;
  /** O LLM do Orquestrador escolhe quem atende (o padrão, sem outra escolha). */
  isAuto: boolean;
  onAuto: () => void;
  /** Pedido novo só de consulta: sem alterar arquivos nem publicar. */
  /** Aberto de fora (ex.: "Escolher agente" depois de a escolha automática falhar). */
  opened: boolean;
  onOpenedChange: (opened: boolean) => void;
}

/** Como a execução segue depois do agente escolhido, na ordem do menu (textos em `runs.resumeRecipient.after`). */
const AFTER_RECIPIENT_ORDER: AfterRecipient[] = ['resolveBlocker', 'followQueue', 'returnToPrevious'];
const AFTER_RECIPIENT_ICON: Record<AfterRecipient, typeof IconListNumbers> = {
  resolveBlocker: IconLifebuoy,
  followQueue: IconListNumbers,
  returnToPrevious: IconArrowBackUp,
};
const REACH_ICON: Record<RequestReach, typeof IconUser> = { onlyAgent: IconUser, upToAgent: IconPlayerTrackNext };

/**
 * O "Para:" do compositor numa fila: continuar a execução parada com um agente dela (e, depois dele, seguir a fila ou
 * voltar a onde estava) ou um pedido novo, pela fila inteira ou só por uma parte dela (só um agente ou do início até ele).
 */
export function MessageTargetMenu({
  recipients,
  agents,
  recipientId,
  after,
  onRecipientChange,
  requestAgents,
  scope,
  onNewRequest,
  canAutoRoute,
  isAuto,
  onAuto,
  opened,
  onOpenedChange,
}: MessageTargetMenuProps) {
  const m = useMessages().runs;
  const t = m.resumeRecipient;
  const ts = m.requestScope;
  const ta = m.autoRouting;
  const options = recipients.flatMap((entry) => {
    const agent = agents.find((candidate) => candidate.id === entry.agentId);
    return agent ? [{ agent, entry }] : [];
  });
  const chosen = options.find(({ agent }) => agent.id === recipientId);
  const recipient = chosen?.agent;
  // Só os modos que cabem nesta execução (resolver o bloqueio, só com o pedido parado num bloqueio do Desenvolvedor).
  const afterOptions = AFTER_RECIPIENT_ORDER.filter((option) => recipients.some((entry) => entry.modes.includes(option)));
  const scopeAgent = !isAuto && !recipient && scope ? requestAgents.find((agent) => agent.id === scope.agentId) : undefined;
  const target = recipient
    ? t.to(recipient.name, t.after[after].badge)
    : isAuto
      ? ts.to(ta.automatic)
      : scopeAgent && scope
        ? ts.toAgent(scopeAgent.name, ts.reach[scope.reach].badge)
        : ts.to(ts.wholeQueue);
  const isWholeQueue = !isAuto && !recipient && !scopeAgent;
  return (
    <Menu position="top-start" shadow="lg" withinPortal opened={opened} onChange={onOpenedChange}>
      <Menu.Target>
        <Badge
          component="button"
          type="button"
          variant="light"
          color={isAuto ? 'violet' : recipient || scopeAgent ? 'blue' : 'gray'}
          data-auto={isAuto || undefined}
          radius="xl"
          size="lg"
          tt="none"
          fw={500}
          style={{ cursor: 'pointer' }}
          leftSection={<IconArrowForwardUp size={14} />}
          rightSection={<IconChevronDown size={12} />}
          aria-label={t.ariaLabel}
          data-testid="message-target"
        >
          {target}
        </Badge>
      </Menu.Target>
      <Menu.Dropdown miw={280} maw={360}>
        {canAutoRoute && (
          <>
            <Menu.Item
              leftSection={<IconSparkles size={16} />}
              rightSection={isAuto ? <IconCheck size={14} /> : null}
              onClick={onAuto}
              data-testid="message-target-auto"
            >
              <Text size="sm">{ta.automatic}</Text>
              <Text size="xs" c="dimmed">
                {ta.automaticDescription}
              </Text>
            </Menu.Item>
            <Menu.Divider />
          </>
        )}
        {options.length > 0 && (
          <>
            <Menu.Label>{t.resumesAt}</Menu.Label>
            {options.map(({ agent, entry }) => (
              <Menu.Item
                key={agent.id}
                leftSection={<AgentIcon appearance={agent.appearance} size={16} />}
                rightSection={!isAuto && agent.id === recipientId ? <IconCheck size={14} /> : null}
                closeMenuOnClick={false}
                onClick={() => onRecipientChange(agent.id, afterRecipientFor(entry, after))}
                data-testid={`resume-recipient-${agent.id}`}
              >
                {agent.name}
              </Menu.Item>
            ))}
            {chosen && recipient && (
              <>
                <Menu.Label>{t.afterAgent(recipient.name)}</Menu.Label>
                {afterOptions.map((option) => {
                  const OptionIcon = AFTER_RECIPIENT_ICON[option];
                  return (
                    <Menu.Item
                      key={option}
                      leftSection={<OptionIcon size={16} />}
                      rightSection={option === after ? <IconCheck size={14} /> : null}
                      disabled={!chosen.entry.modes.includes(option)}
                      onClick={() => onRecipientChange(recipient.id, option)}
                      data-testid={`resume-after-${option}`}
                    >
                      <Text size="sm">{t.after[option].label}</Text>
                      <Text size="xs" c="dimmed">
                        {t.after[option].description}
                      </Text>
                    </Menu.Item>
                  );
                })}
              </>
            )}
            <Menu.Divider />
          </>
        )}
        <Menu.Label>{ts.newRequest}</Menu.Label>
        <Menu.Item
          leftSection={<IconListNumbers size={16} />}
          rightSection={isWholeQueue ? <IconCheck size={14} /> : null}
          onClick={() => onNewRequest(null)}
          data-testid="request-scope-whole"
        >
          <Text size="sm">{ts.wholeQueue}</Text>
          <Text size="xs" c="dimmed">
            {ts.wholeQueueDescription}
          </Text>
        </Menu.Item>
        {requestAgents.length > 0 && (
          <>
            <Menu.Label>{ts.chooseAgent}</Menu.Label>
            {requestAgents.map((agent) => (
              <Menu.Item
                key={agent.id}
                leftSection={<AgentIcon appearance={agent.appearance} size={16} />}
                rightSection={agent.id === scopeAgent?.id ? <IconCheck size={14} /> : null}
                closeMenuOnClick={false}
                onClick={() => onNewRequest({ agentId: agent.id, reach: scope?.reach ?? 'onlyAgent' })}
                data-testid={`request-scope-${agent.id}`}
              >
                {agent.name}
              </Menu.Item>
            ))}
          </>
        )}
        {scopeAgent && scope && (
          <>
            <Menu.Label>{ts.reachOf(scopeAgent.name)}</Menu.Label>
            {REQUEST_REACH_ORDER.map((reach) => {
              const ReachIcon = REACH_ICON[reach];
              return (
                <Menu.Item
                  key={reach}
                  leftSection={<ReachIcon size={16} />}
                  rightSection={reach === scope.reach ? <IconCheck size={14} /> : null}
                  onClick={() => onNewRequest({ agentId: scopeAgent.id, reach })}
                  data-testid={`request-scope-reach-${reach}`}
                >
                  <Text size="sm">{ts.reach[reach].label}</Text>
                  <Text size="xs" c="dimmed">
                    {ts.reach[reach].description}
                  </Text>
                </Menu.Item>
              );
            })}
          </>
        )}
      </Menu.Dropdown>
    </Menu>
  );
}
