import { Button, Group, Paper, Stack, Text } from '@mantine/core';
import { IconCheck, IconHandStop, IconPencil, IconPlayerStop } from '@tabler/icons-react';
import { useEffect, useRef } from 'react';

import { useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { focusComposer } from '../../utils/composerFocus';

const CARD_STYLE = { borderColor: 'var(--mantine-color-yellow-6)', scrollMarginBottom: 170 } as const;

interface StepDecisionCardProps {
  /** Mensagem do resultado que a fila espera: é ela que o usuário aprova. */
  messageId: string;
  agentName: string;
  /** O resultado termina com perguntas (bloco question): a resposta a elas é o ajuste. */
  hasQuestion: boolean;
}

/**
 * Decisão sobre o resultado que a fila espera, logo abaixo dele: aprovar segue a fila, um ajuste (escrito no campo de
 * mensagem, ou a resposta às perguntas) faz o agente refazer, e encerrar cancela a execução.
 */
export function StepDecisionCard({ messageId, agentName, hasQuestion }: StepDecisionCardProps) {
  const t = useMessages().runs.stepDecision;
  const approveStep = useChatStore((s) => s.approveStep);
  const discardStep = useChatStore((s) => s.discardStep);
  const isDeciding = useChatStore((s) => s.decidingRunConversationId !== null && s.decidingRunConversationId === s.activeConversationId);
  const cardRef = useRef<HTMLDivElement>(null);
  // Aparece à vista, acima do campo de mensagem. Sem animação: uma rolagem suave ainda andando quando a conversa termina de
  // abrir pararia no meio e a lista deixaria de acompanhar o fim.
  useEffect(() => cardRef.current?.scrollIntoView({ block: 'nearest' }), []);

  return (
    <Paper
      ref={cardRef}
      p="sm"
      mt={8}
      radius="md"
      withBorder
      style={CARD_STYLE}
      data-testid="step-decision"
      role="group"
      aria-label={t.title}
    >
      <Stack gap={8}>
        <Group gap={6} wrap="nowrap" align="flex-start">
          <IconHandStop size={16} color="var(--mantine-color-yellow-6)" style={{ flexShrink: 0, marginTop: 2 }} />
          <Text size="sm">
            <b>{t.title}</b> · {hasQuestion ? t.questionHint(agentName) : t.hint(agentName)}
          </Text>
        </Group>
        <Group gap="xs">
          <Button
            size="xs"
            color="green"
            leftSection={<IconCheck size={14} />}
            loading={isDeciding}
            onClick={() => void approveStep(messageId)}
            data-testid="step-approve"
          >
            {t.approve}
          </Button>
          <Button
            size="xs"
            variant="default"
            leftSection={<IconPencil size={14} />}
            disabled={isDeciding}
            onClick={() => focusComposer()}
            data-testid="step-adjust"
          >
            {t.requestAdjustment}
          </Button>
          <Button
            size="xs"
            variant="subtle"
            color="gray"
            leftSection={<IconPlayerStop size={14} />}
            disabled={isDeciding}
            onClick={() => void discardStep()}
            data-testid="step-end"
          >
            {t.end}
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
}
