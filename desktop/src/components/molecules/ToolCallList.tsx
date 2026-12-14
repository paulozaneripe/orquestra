import { Badge, Button, Code, Group, Paper, Stack, Text } from '@mantine/core';
import { IconFileDiff, IconPencil, IconSearch, IconTerminal2 } from '@tabler/icons-react';
import { useEffect, useRef } from 'react';

import { approvalRequest, TOOL_ACCESS, TOOL_CALL_STATUS_COLOR, toolSourceLabel } from '../../config/tools';
import type { ToolAccess, ToolActivity } from '../../core/types';
import { useMessages } from '../../i18n';
import { selectMessageToolCalls, useToolStore } from '../../stores/useToolStore';
import { notifyError } from '../../utils/notify';

const ACCESS_ICON: Record<ToolAccess, typeof IconSearch> = {
  read: IconSearch,
  write: IconPencil,
  edit: IconFileDiff,
  command: IconTerminal2,
};
/** A margem de rolagem deixa o cartão acima da caixa de mensagem, que fica por cima do fim da conversa. */
const APPROVAL_CARD_STYLE = { borderColor: 'var(--mantine-color-yellow-6)', scrollMarginBottom: 170 } as const;
const BLOCK_STYLE = { maxHeight: 260, overflow: 'auto', whiteSpace: 'pre-wrap', wordBreak: 'break-word' } as const;

/** Cor de uma linha de diff: o que entra em verde, o que sai em vermelho. */
function diffLineColor(line: string): string | undefined {
  if (line.startsWith('+++') || line.startsWith('---')) return 'var(--mantine-color-dimmed)';
  if (line.startsWith('+')) return 'var(--mantine-color-green-5)';
  if (line.startsWith('-')) return 'var(--mantine-color-red-5)';
  if (line.startsWith('@@')) return 'var(--mantine-color-blue-4)';
  return undefined;
}

/** O que a chamada vai fazer: o comando, o diff ou, nas ferramentas dos serviços, os argumentos. */
function CallContent({ call }: { call: ToolActivity }) {
  const content = call.preview?.content ?? JSON.stringify(call.arguments, null, 2);
  if (call.preview?.format !== 'diff' || !call.preview.content) {
    return (
      <Code block style={BLOCK_STYLE}>
        {content}
      </Code>
    );
  }
  return (
    <Code block style={BLOCK_STYLE} data-testid="tool-diff">
      {content
        .replace(/\n$/, '')
        .split('\n')
        .map((line, index) => (
          <div key={index} style={{ color: diffLineColor(line) }}>
            {line || ' '}
          </div>
        ))}
    </Code>
  );
}

/** Ação esperando o usuário: o que vai acontecer e os botões de aprovar e negar. */
function ApprovalCard({ call }: { call: ToolActivity }) {
  const m = useMessages();
  const resolveApproval = useToolStore((s) => s.resolveApproval);
  const isResolving = useToolStore((s) => s.resolvingCallIds.includes(call.callId));
  const answer = (approved: boolean) =>
    void resolveApproval(call.callId, approved).catch((e) => notifyError(m.chat.tools.approvalFailed, e));
  // O agente fica parado esperando: o cartão inteiro (com o diff) entra na tela.
  const cardRef = useRef<HTMLDivElement>(null);
  useEffect(() => cardRef.current?.scrollIntoView({ block: 'nearest', behavior: 'smooth' }), []);

  return (
    <Paper ref={cardRef} p="sm" radius="md" withBorder style={APPROVAL_CARD_STYLE} data-testid="tool-approval">
      <Stack gap={8}>
        <Text size="sm">{approvalRequest(call)}</Text>
        {call.preview && call.access === 'edit' && (
          <Text size="xs" c="dimmed">
            {call.preview.summary}
          </Text>
        )}
        <CallContent call={call} />
        <Group gap="xs">
          <Button size="xs" color="green" loading={isResolving} onClick={() => answer(true)} data-testid="tool-approve">
            {m.common.actions.approve}
          </Button>
          <Button size="xs" variant="default" disabled={isResolving} onClick={() => answer(false)} data-testid="tool-deny">
            {m.common.actions.deny}
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
}

function ToolCallRow({ call }: { call: ToolActivity }) {
  const m = useMessages();
  const Icon = ACCESS_ICON[call.access];
  return (
    <Stack gap={2}>
      <Group gap={6} wrap="nowrap">
        <Icon size={14} color={`var(--mantine-color-${TOOL_ACCESS[call.access].color}-5)`} />
        <Text size="xs" c="dimmed" truncate="end">
          {toolSourceLabel(call)} · {call.preview?.summary ?? call.tool}
        </Text>
        <Badge size="xs" variant="light" color={TOOL_CALL_STATUS_COLOR[call.status]} style={{ flexShrink: 0 }}>
          {m.chat.tools.status[call.status]}
        </Badge>
      </Group>
      {call.detail && (
        <Text size="xs" c="dimmed" pl={20} lineClamp={2}>
          {call.detail}
        </Text>
      )}
    </Stack>
  );
}

/** Ferramentas que o agente usou nesta resposta: as da resposta em andamento e as gravadas no histórico. */
export function ToolCallList({ messageId }: { messageId: string }) {
  const calls = useToolStore(selectMessageToolCalls(messageId));
  if (calls.length === 0) return null;
  return (
    <Stack gap={6} mb={8} data-testid="tool-calls">
      {calls.map((call) =>
        call.status === 'awaitingApproval' ? <ApprovalCard key={call.callId} call={call} /> : <ToolCallRow key={call.callId} call={call} />,
      )}
    </Stack>
  );
}
