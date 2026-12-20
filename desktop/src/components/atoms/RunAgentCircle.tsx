import { IconRobotOff } from '@tabler/icons-react';
import { forwardRef, type CSSProperties, type HTMLAttributes } from 'react';

import type { AgentProfile } from '../../core/types';
import type { RunAgentState } from '../../utils/runProgress';
import { AgentIcon } from './AgentIcon';
import classes from './RunAgentCircle.module.css';

interface RunAgentCircleProps extends HTMLAttributes<HTMLDivElement> {
  /** Nulo: o agente foi removido depois da execução. */
  agent: AgentProfile | undefined;
  state: RunAgentState;
  /** Diâmetro do círculo; o robô ocupa dois terços dele. */
  size: number;
}

/**
 * Agente de uma execução num círculo cuja borda diz como ele está: verde concluiu, vermelha reprovou ou falhou, arco azul
 * atuando, amarela esperando você, laranja no bloqueio, tracejada parado, esmaecido ainda não chegou e bem apagado fora deste
 * pedido.
 */
export const RunAgentCircle = forwardRef<HTMLDivElement, RunAgentCircleProps>(function RunAgentCircle(
  { agent, state, size, className, style, ...rest },
  ref,
) {
  const iconSize = Math.round(size * 0.67);
  return (
    // O Tooltip repassa className e style ao alvo: somados aos do círculo, sem trocar os dele.
    <div
      ref={ref}
      {...rest}
      className={className ? `${classes.circle} ${className}` : classes.circle}
      data-state={state}
      style={{ '--circle-size': `${size}px`, ...style } as CSSProperties}
    >
      {agent ? (
        <AgentIcon appearance={agent.appearance} size={iconSize} badgeInset={1} badgeOutline="var(--o-surface)" />
      ) : (
        <IconRobotOff size={Math.round(iconSize * 0.84)} />
      )}
    </div>
  );
});
