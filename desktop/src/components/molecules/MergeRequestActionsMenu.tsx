import { Button, Group, Menu, Modal, Stack, Text } from '@mantine/core';
import { useDisclosure } from '@mantine/hooks';
import { IconCircleCheck, IconDots, IconGitPullRequestClosed, IconPencil } from '@tabler/icons-react';

import { mergeRequestHost, mergeRequestReference } from '../../config/mergeRequests';
import type { MergeRequestOverview } from '../../core/types';
import { useMessages } from '../../i18n';
import { useMergeRequestStore } from '../../stores/useMergeRequestStore';
import { mergeRequestActionKey } from '../../utils/mergeRequests';
import { notifyError } from '../../utils/notify';
import { TooltipIconButton } from '../atoms/TooltipIconButton';

interface MergeRequestActionsMenuProps {
  conversationId: string;
  mergeRequest: MergeRequestOverview;
}

/** Menu "..." de um MR aberto: alternar entre rascunho e pronto, e fechar sem merge (com confirmação). */
export function MergeRequestActionsMenu({ conversationId, mergeRequest: mr }: MergeRequestActionsMenuProps) {
  const messages = useMessages();
  const m = messages.panels.mergeRequestActions;
  const setDraft = useMergeRequestStore((s) => s.setDraft);
  const close = useMergeRequestStore((s) => s.close);
  const pendingKey = useMergeRequestStore((s) => s.pendingKey);
  const [isConfirmOpen, confirm] = useDisclosure(false);
  const closeKey = mergeRequestActionKey(mr, 'close');
  const isDraftPending = pendingKey === mergeRequestActionKey(mr, 'draft');

  const toggleDraft = async () => {
    try {
      await setDraft(conversationId, mr, !mr.draft);
    } catch (error) {
      notifyError(m.toggleDraftError(mergeRequestHost(mr)), error);
    }
  };
  const closeMergeRequest = async () => {
    try {
      await close(conversationId, mr);
      confirm.close();
    } catch (error) {
      notifyError(m.closeError, error);
    }
  };

  return (
    <>
      <Menu position="bottom-end" shadow="md" withinPortal>
        <Menu.Target>
          <TooltipIconButton label={m.label} size="md" loading={isDraftPending} testId="merge-request-actions">
            <IconDots size={16} />
          </TooltipIconButton>
        </Menu.Target>
        <Menu.Dropdown>
          <Menu.Item
            leftSection={mr.draft ? <IconCircleCheck size={16} /> : <IconPencil size={16} />}
            disabled={pendingKey !== null}
            onClick={() => void toggleDraft()}
            data-testid="merge-request-toggle-draft"
          >
            {mr.draft ? m.markReady : m.markDraft}
          </Menu.Item>
          <Menu.Divider />
          <Menu.Item
            color="red"
            leftSection={<IconGitPullRequestClosed size={16} />}
            disabled={pendingKey !== null}
            onClick={confirm.open}
            data-testid="merge-request-close"
          >
            {m.closeMenuItem}
          </Menu.Item>
        </Menu.Dropdown>
      </Menu>
      <Modal opened={isConfirmOpen} onClose={confirm.close} centered size="md" title={m.confirmTitle(mergeRequestReference(mr))}>
        <Stack gap="md">
          <Stack gap={4}>
            <Text size="sm" c="dimmed">
              {mr.project}
            </Text>
            <Text size="sm">{m.confirmBody(mr.sourceBranch, mergeRequestHost(mr))}</Text>
          </Stack>
          <Group justify="flex-end" gap="sm">
            <Button variant="default" onClick={confirm.close}>
              {messages.common.actions.cancel}
            </Button>
            <Button
              color="red"
              leftSection={<IconGitPullRequestClosed size={16} />}
              loading={pendingKey === closeKey}
              disabled={pendingKey !== null && pendingKey !== closeKey}
              onClick={() => void closeMergeRequest()}
              data-testid="merge-request-close-confirm"
            >
              {m.close}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}
