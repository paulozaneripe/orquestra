import { Paper, UnstyledButton } from '@mantine/core';

import type { AgentProfile } from '../../core/types';
import { useMessages } from '../../i18n';
import { AgentIcon } from '../atoms/AgentIcon';
import classes from './MentionSuggestions.module.css';

interface MentionSuggestionsProps {
  agents: AgentProfile[];
  highlighted: number;
  onHighlight: (index: number) => void;
  onPick: (agent: AgentProfile) => void;
}

/** A lista do `@` no compositor: os agentes que podem atender; setas escolhem e Enter, Tab ou o clique mencionam. */
export function MentionSuggestions({ agents, highlighted, onHighlight, onPick }: MentionSuggestionsProps) {
  const m = useMessages().chat.composer;
  return (
    <Paper className={classes.list} shadow="md" role="listbox" aria-label={m.mentions} data-testid="agent-mentions">
      {agents.map((agent, index) => (
        <UnstyledButton
          key={agent.id}
          className={classes.item}
          role="option"
          aria-selected={index === highlighted}
          data-active={index === highlighted || undefined}
          onMouseEnter={() => onHighlight(index)}
          // Antes do blur do campo: o clique escolhe sem tirar o foco do texto.
          onMouseDown={(event) => {
            event.preventDefault();
            onPick(agent);
          }}
          data-testid={`agent-mention-${agent.id}`}
        >
          <AgentIcon appearance={agent.appearance} size={16} />
          <span className={classes.name}>{agent.name}</span>
        </UnstyledButton>
      ))}
    </Paper>
  );
}
