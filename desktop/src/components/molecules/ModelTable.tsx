import { Text } from '@mantine/core';
import type { ReactNode } from 'react';

import { useMessages } from '../../i18n';
import classes from './ModelTable.module.css';

interface ModelTableProps {
  /** Dentro de um painel flutuante: sem moldura própria e com os campos mais estreitos. */
  isPanel?: boolean;
  children: ReactNode;
}

/** Tabela "quem usa qual LLM" (aba Agentes e painel dos LLMs da fila): o cabeçalho e as linhas (`ModelTableRow`). */
export function ModelTable({ isPanel = false, children }: ModelTableProps) {
  const t = useMessages();
  return (
    <div className={classes.table} data-panel={isPanel || undefined} data-testid="model-table">
      <div className={`${classes.row} ${classes.head}`}>
        <Text size="xs" c="dimmed">
          {t.settings.agents.who}
        </Text>
        <div className={classes.fields}>
          <Text size="xs" c="dimmed" style={{ flex: 1 }}>
            {t.runs.models.llm}
          </Text>
          <Text size="xs" c="dimmed" className={classes.effortHead}>
            {t.runs.models.effort}
          </Text>
        </div>
      </div>
      {children}
    </div>
  );
}

/** Linha de fora a fora: o título de um grupo (ex.: "Agentes das filas") ou o botão que fecha a tabela. */
export function ModelTableFullRow({ children }: { children: ReactNode }) {
  return (
    <div className={classes.row}>
      <div className={classes.fullWidth}>{children}</div>
    </div>
  );
}

interface ExtraLine {
  key: string;
  fields: ReactNode;
  action: ReactNode;
}

interface ModelTableRowProps {
  icon: ReactNode;
  name: ReactNode;
  /** Os campos de LLM e esforço (ou o aviso de que falta). */
  fields: ReactNode;
  action?: ReactNode;
  /** Outras linhas de campos do mesmo dono (os juízes extras do Revisor). */
  extraLines?: ExtraLine[];
  /** Embaixo da última linha de campos, na largura deles (adicionar juiz). */
  footer?: ReactNode;
  testId?: string;
}

/** Uma linha: quem, o LLM com o esforço e a ação dele. */
export function ModelTableRow({ icon, name, fields, action, extraLines = [], footer, testId }: ModelTableRowProps) {
  return (
    <div className={classes.row} data-testid={testId}>
      <div className={classes.who}>
        <span className={classes.icon}>{icon}</span>
        {name}
      </div>
      <div className={classes.fields}>{fields}</div>
      <div className={classes.action}>{action}</div>
      {extraLines.map((line) => (
        <div key={line.key} className={classes.extra}>
          <div className={classes.fields}>{line.fields}</div>
          <div className={classes.action}>{line.action}</div>
        </div>
      ))}
      {footer && <div className={classes.footer}>{footer}</div>}
    </div>
  );
}
