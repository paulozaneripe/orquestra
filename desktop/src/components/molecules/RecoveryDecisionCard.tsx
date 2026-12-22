import { Button, Group, Menu, Paper, Stack, Text } from '@mantine/core';
import { IconChevronDown, IconLifebuoy, IconPlayerStop, IconSparkles } from '@tabler/icons-react';
import { useEffect, useRef } from 'react';

import type { PendingRecovery } from '../../core/types';
import { useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { AgentIcon } from '../atoms/AgentIcon';

const CARD_STYLE = { borderColor: 'var(--mantine-color-yellow-6)', scrollMarginBottom: 170 } as const;

/**
 * O problema que a fila espera ("Quando der errado"), logo abaixo da reprovação ou do bloqueio: o que deu errado, o que o
 * Orquestrador sugere e por quê, e as saídas (a sugestão, outro agente ou encerrar). Uma mensagem no campo orienta quem
 * refaz.
 */
export function RecoveryDecisionCard({ pending }: { pending: PendingRecovery }) {
  const m = useMessages();
  const t = m.runs.recoveryDecision;
  const agents = useCoreStore((s) => s.agents);
  const resolveRecovery = useChatStore((s) => s.resolveRecovery);
  const isDeciding = useChatStore((s) => s.decidingRunConversationId !== null && s.decidingRunConversationId === s.activeConversationId);
  const cardRef = useRef<HTMLDivElement>(null);
  // Aparece à vista, acima do campo de mensagem (sem animação, como o cartão do resultado).
  useEffect(() => cardRef.current?.scrollIntoView({ block: 'nearest' }), []);

  const nameOf = (agentId: string) => agents.find((a) => a.id === agentId)?.name ?? m.runs.someAgent;
  const troubled = nameOf(pending.agentId);
  const suggested = pending.suggestion && nameOf(pending.suggestion.agentId);
  const others = pending.candidateIds.flatMap((id) => agents.find((a) => a.id === id && id !== pending.suggestion?.agentId) ?? []);
  const messageTarget = pending.suggestion?.agentId ?? pending.fallbackAgentId;
  // O motivo da parada só aparece à parte quando não é o da sugestão (as voltas seguidas, a falha do Orquestrador).
  const pauseReason = pending.reason && pending.reason !== pending.suggestion?.reason ? pending.reason : null;

  return (
    <Paper
      ref={cardRef}
      p="sm"
      mt={8}
      radius="md"
      withBorder
      style={CARD_STYLE}
      data-testid="recovery-decision"
      data-trouble={pending.trouble}
      role="group"
      aria-label={t.title}
    >
      <Stack gap={8}>
        <Group gap={6} wrap="nowrap" align="flex-start">
          <IconLifebuoy size={16} color="var(--mantine-color-yellow-6)" style={{ flexShrink: 0, marginTop: 2 }} />
          <Text size="sm">
            <b>{t.title}</b> · {pending.trouble === 'rejected' ? t.rejected(troubled) : t.blocked(troubled)}
          </Text>
        </Group>
        <Group gap={6} wrap="nowrap" align="flex-start" data-testid="recovery-suggestion">
          <IconSparkles size={16} color="var(--mantine-color-grape-5)" style={{ flexShrink: 0, marginTop: 2 }} />
          <Text size="sm">
            {suggested ? <b>{t.suggests(suggested)}</b> : t.noSuggestion}
            {pending.suggestion?.reason && ` · ${pending.suggestion.reason}`}
          </Text>
        </Group>
        {pauseReason && (
          <Text size="xs" c="dimmed" data-testid="recovery-reason">
            {pauseReason}
          </Text>
        )}
        <Group gap="xs">
          {pending.suggestion && suggested && (
            <Button
              size="xs"
              color="grape"
              leftSection={<IconSparkles size={14} />}
              loading={isDeciding}
              onClick={() => pending.suggestion && void resolveRecovery({ kind: 'sendTo', agentId: pending.suggestion.agentId })}
              data-testid="recovery-follow-suggestion"
            >
              {t.followSuggestion(suggested)}
            </Button>
          )}
          {others.length > 0 && (
            <Menu position="bottom-start" withinPortal>
              <Menu.Target>
                <Button
                  size="xs"
                  variant="default"
                  rightSection={<IconChevronDown size={14} />}
                  disabled={isDeciding}
                  data-testid="recovery-choose-agent"
                >
                  {suggested ? t.chooseAnother : t.chooseAgent}
                </Button>
              </Menu.Target>
              <Menu.Dropdown>
                {others.map((agent) => (
                  <Menu.Item
                    key={agent.id}
                    leftSection={<AgentIcon appearance={agent.appearance} size={18} />}
                    onClick={() => void resolveRecovery({ kind: 'sendTo', agentId: agent.id })}
                    data-testid={`recovery-send-to-${agent.id}`}
                  >
                    {agent.name}
                  </Menu.Item>
                ))}
              </Menu.Dropdown>
            </Menu>
          )}
          <Button
            size="xs"
            variant="subtle"
            color="gray"
            leftSection={<IconPlayerStop size={14} />}
            disabled={isDeciding}
            onClick={() => void resolveRecovery({ kind: 'end' })}
            data-testid="recovery-end"
          >
            {t.end}
          </Button>
        </Group>
        {messageTarget && (
          <Text size="xs" c="dimmed">
            {t.hint(nameOf(messageTarget))}
          </Text>
        )}
      </Stack>
    </Paper>
  );
}
