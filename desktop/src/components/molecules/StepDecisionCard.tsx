import { Button, Group, Paper, Stack, Text } from '@mantine/core';
import { IconCheck, IconHandStop, IconPencil, IconPlayerStop } from '@tabler/icons-react';
import { DecisionHeading } from './Decision';
import decision from './Decision.module.css';

import { useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { focusComposer } from '../../utils/composerFocus';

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

  return (
    <div className={decision.section}>
      <DecisionHeading title={t.title} />
      <Paper className={decision.panel} data-testid="step-decision" role="group" aria-label={t.title}>
        <Stack gap={8}>
          <Group gap={6} wrap="nowrap" align="flex-start">
            <IconHandStop size={16} color="var(--o-accent)" style={{ flexShrink: 0, marginTop: 2 }} />
            <Text size="sm">{hasQuestion ? t.questionHint(agentName) : t.hint(agentName)}</Text>
          </Group>
          <Group gap="xs">
            <Button
              size="xs"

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
    </div>
  );
}
