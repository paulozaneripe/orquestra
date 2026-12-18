import { Badge, Menu, Text } from '@mantine/core';
import { IconArrowBackUp, IconArrowForwardUp, IconCheck, IconChevronDown, IconLifebuoy, IconListNumbers } from '@tabler/icons-react';

import { afterRecipientFor, type MessageRecipient } from '../../config/orchestration';
import type { AfterRecipient, AgentProfile } from '../../core/types';
import { useMessages } from '../../i18n';
import { AgentIcon } from '../atoms/AgentIcon';

interface ResumeRecipientMenuProps {
  /** Quem pode receber a mensagem com a execução parada, na ordem dela, e em que modos (`messageRecipients`). */
  recipients: MessageRecipient[];
  agents: AgentProfile[];
  /** Quem recebe a mensagem; nulo: um pedido novo, pela fila inteira. */
  recipientId: string | null;
  after: AfterRecipient;
  onChange: (agentId: string | null, after: AfterRecipient) => void;
}

/** Como a execução segue depois do agente escolhido, na ordem do menu (textos em `runs.resumeRecipient.after`). */
const AFTER_RECIPIENT_ORDER: AfterRecipient[] = ['resolveBlocker', 'followQueue', 'returnToPrevious'];
const AFTER_RECIPIENT_ICON: Record<AfterRecipient, typeof IconListNumbers> = {
  resolveBlocker: IconLifebuoy,
  followQueue: IconListNumbers,
  returnToPrevious: IconArrowBackUp,
};

/**
 * Com a execução da fila parada (concluída, reprovada, com falha...), para quem vai a mensagem: um agente dela (a execução
 * retoma nele e, depois, segue a fila ou volta a onde estava) ou um pedido novo, pela fila inteira.
 */
export function ResumeRecipientMenu({ recipients, agents, recipientId, after, onChange }: ResumeRecipientMenuProps) {
  const t = useMessages().runs.resumeRecipient;
  const options = recipients.flatMap((entry) => {
    const agent = agents.find((candidate) => candidate.id === entry.agentId);
    return agent ? [{ agent, entry }] : [];
  });
  const chosen = options.find(({ agent }) => agent.id === recipientId);
  const recipient = chosen?.agent;
  // Só os modos que cabem nesta execução (resolver o bloqueio, só com o pedido parado num bloqueio do Desenvolvedor).
  const afterOptions = AFTER_RECIPIENT_ORDER.filter((option) => recipients.some((entry) => entry.modes.includes(option)));
  return (
    <Menu position="top-start" shadow="lg" withinPortal>
      <Menu.Target>
        <Badge
          component="button"
          type="button"
          variant="light"
          color={recipient ? 'blue' : 'gray'}
          radius="xl"
          size="lg"
          tt="none"
          fw={500}
          style={{ cursor: 'pointer' }}
          leftSection={<IconArrowForwardUp size={14} />}
          rightSection={<IconChevronDown size={12} />}
          aria-label={t.ariaLabel}
          data-testid="resume-recipient"
        >
          {recipient ? t.to(recipient.name, t.after[after].badge) : t.newRequest}
        </Badge>
      </Menu.Target>
      <Menu.Dropdown miw={260}>
        <Menu.Label>{t.resumesAt}</Menu.Label>
        {options.map(({ agent, entry }) => (
          <Menu.Item
            key={agent.id}
            leftSection={<AgentIcon appearance={agent.appearance} size={16} />}
            rightSection={agent.id === recipientId ? <IconCheck size={14} /> : null}
            onClick={() => onChange(agent.id, afterRecipientFor(entry, after))}
            data-testid={`resume-recipient-${agent.id}`}
          >
            {agent.name}
          </Menu.Item>
        ))}
        {chosen && recipient && (
          <>
            <Menu.Divider />
            <Menu.Label>{t.afterAgent(recipient.name)}</Menu.Label>
            {afterOptions.map((option) => {
              const OptionIcon = AFTER_RECIPIENT_ICON[option];
              return (
                <Menu.Item
                  key={option}
                  leftSection={<OptionIcon size={16} />}
                  rightSection={option === after ? <IconCheck size={14} /> : null}
                  disabled={!chosen.entry.modes.includes(option)}
                  closeMenuOnClick={false}
                  onClick={() => onChange(recipient.id, option)}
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
        <Menu.Item rightSection={recipientId === null ? <IconCheck size={14} /> : null} onClick={() => onChange(null, 'followQueue')}>
          {t.newRequestFull}
        </Menu.Item>
      </Menu.Dropdown>
    </Menu>
  );
}
