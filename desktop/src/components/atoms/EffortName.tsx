import { Tooltip } from '@mantine/core';

import { effortDescription, effortLabel } from '../../config/chatSettings';
import type { Effort, EffortScaleLevel } from '../../core/types';
import { useMessages } from '../../i18n';

interface EffortNameProps {
  effort: Effort;
  scale: EffortScaleLevel[];
  color?: string;
}

/** Nome do nível de esforço; num nível sem nome no dicionário, a explicação da CLI aparece ao passar o mouse. */
export function EffortName({ effort, scale, color }: EffortNameProps) {
  const m = useMessages();
  const description = effortDescription(effort, scale, m);
  const name = <span style={{ color }}>{effortLabel(effort, m)}</span>;
  if (!description) return name;
  return (
    <Tooltip label={description} multiline maw={260} withinPortal>
      {name}
    </Tooltip>
  );
}
