import { getDefaultZIndex, Group, Kbd, Modal, Stack, Table, Text } from '@mantine/core';

import { SHORTCUTS } from '../../config/shortcuts';
import { useMessages } from '../../i18n';
import { useShortcutHelpStore } from '../../stores/useShortcutHelpStore';

/** Uma camada acima dos outros modais, que usam a camada padrão. */
const SHORTCUTS_MODAL_Z_INDEX = getDefaultZIndex('modal') + 1;

/** Lista dos atalhos de teclado (Ctrl+/), montada da mesma lista que registra os atalhos. */
export function ShortcutsModal() {
  const m = useMessages();
  const isOpen = useShortcutHelpStore((s) => s.isOpen);
  const close = useShortcutHelpStore((s) => s.close);
  return (
    // Abre também por cima das Configurações (botão da aba Geral ou Ctrl+/ com elas abertas).
    <Modal
      opened={isOpen}
      onClose={close}
      title={m.app.shortcuts.title}
      size="md"
      centered
      zIndex={SHORTCUTS_MODAL_Z_INDEX}
      data-testid="shortcuts-modal"
    >
      <Stack gap="sm">
        <Table verticalSpacing={6} highlightOnHover={false}>
          <Table.Tbody>
            {SHORTCUTS.map((shortcut) => (
              <Table.Tr key={shortcut.action}>
                <Table.Td>
                  <Text size="sm">{shortcut.label(m.app.shortcuts)}</Text>
                </Table.Td>
                <Table.Td>
                  <Group gap={4} justify="flex-end" wrap="nowrap">
                    {shortcut.keys.map((key) => (
                      <Kbd key={key} size="xs">
                        {key}
                      </Kbd>
                    ))}
                  </Group>
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
        <Text size="xs" c="dimmed">
          {m.app.shortcuts.composerHint}
        </Text>
      </Stack>
    </Modal>
  );
}
