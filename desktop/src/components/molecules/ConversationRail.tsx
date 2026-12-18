import { Box, Indicator, Tooltip, UnstyledButton } from '@mantine/core';
import { IconFileDiff, IconGitPullRequest, IconMessage, IconSubtask } from '@tabler/icons-react';
import type { ReactNode } from 'react';

import type { ConversationView } from '../../config/conversationRail';
import { PIPELINE_SIGNAL_COLOR } from '../../config/mergeRequests';
import type { PipelineSignal } from '../../core/types';
import { useMessages } from '../../i18n';
import classes from './ConversationRail.module.css';

const ICONS: Record<ConversationView, ReactNode> = {
  chat: <IconMessage size={18} />,
  mergeRequests: <IconGitPullRequest size={18} />,
  changes: <IconFileDiff size={18} />,
  task: <IconSubtask size={18} />,
};

interface ConversationRailProps {
  /** Vistas na ordem da barra (`conversationViews`). */
  views: ConversationView[];
  view: ConversationView;
  onChange: (view: ConversationView) => void;
  /** Vistas sem o que mostrar: o motivo vai no tooltip do botão desabilitado. */
  unavailable: Partial<Record<ConversationView, string>>;
  /** Ponto colorido no botão dos MRs: estado da pipeline. */
  pipelineSignal: PipelineSignal | null;
  /** Contador no botão das alterações: arquivos sem commit. */
  pendingChanges: number;
}

/** Barra vertical flutuante da conversa de fila: só ícones, o nome no tooltip. */
export function ConversationRail({ views, view, onChange, unavailable, pipelineSignal, pendingChanges }: ConversationRailProps) {
  const m = useMessages().panels;
  return (
    <Box className={classes.rail} role="tablist" aria-orientation="vertical" aria-label={m.rail.ariaLabel} data-testid="conversation-rail">
      {views.map((item) => {
        const reason = unavailable[item];
        const signal =
          item === 'mergeRequests' && !reason && pipelineSignal
            ? { color: PIPELINE_SIGNAL_COLOR[pipelineSignal], label: m.pipelineSignal[pipelineSignal] }
            : null;
        const count = item === 'changes' && !reason ? pendingChanges : 0;
        const viewLabel = m.rail.views[item];
        const label = reason ?? (signal ? `${viewLabel} · ${signal.label}` : viewLabel);
        return (
          <Tooltip key={item} label={label} position="left" openDelay={200} withArrow>
            <Indicator
              disabled={!signal && count === 0}
              color={signal?.color ?? 'orange'}
              label={count > 0 ? count : undefined}
              size={count > 0 ? 16 : 9}
              offset={6}
              processing={pipelineSignal === 'running' && Boolean(signal)}
              withBorder
            >
              <UnstyledButton
                role="tab"
                aria-selected={view === item}
                aria-label={viewLabel}
                className={classes.button}
                data-active={view === item || undefined}
                disabled={Boolean(reason)}
                onClick={() => onChange(item)}
                data-testid={`rail-${item}`}
              >
                {ICONS[item]}
              </UnstyledButton>
            </Indicator>
          </Tooltip>
        );
      })}
    </Box>
  );
}
