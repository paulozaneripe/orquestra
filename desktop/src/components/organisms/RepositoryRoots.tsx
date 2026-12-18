import { ActionIcon, Badge, Button, Group, Paper, ScrollArea, Stack, Table, Text, Tooltip } from '@mantine/core';
import { IconFolder, IconFolderPlus, IconRefresh, IconTrash } from '@tabler/icons-react';
import { useEffect } from 'react';

import { coreClient } from '../../core/coreClient';
import { useRepositoryStore } from '../../stores/useRepositoryStore';
import { notifyError } from '../../utils/notify';
import { messages, useMessages } from '../../i18n';
import { CodeHostGlyph } from '../atoms/ServiceIcons';

/** Altura máxima da lista: com muitos repositórios ela rola sozinha e os botões da tela continuam à vista. */
const REPOSITORY_LIST_MAX_HEIGHT = 280;

/** Pastas raiz onde o núcleo procura os repositórios e o que ele achou, com o projeto do GitLab ou do GitHub de cada um. */
export function RepositoryRoots() {
  const overview = useRepositoryStore((s) => s.overview);
  const isScanning = useRepositoryStore((s) => s.isScanning);
  const { load, rescan, addRoot, removeRoot } = useRepositoryStore.getState();
  const m = useMessages();
  const t = m.settings.repositories;

  useEffect(() => {
    // O texto é montado na hora da falha: a lista não volta a ser lida quando o idioma chega do núcleo.
    void load().catch((e) => notifyError(messages().settings.repositories.scanFailed, e));
  }, [load]);

  const pickRoot = async () => {
    const folder = await coreClient.pickFolder(t.pickFolderTitle);
    if (folder) await addRoot(folder).catch((e) => notifyError(t.addFailed, e));
  };
  const roots = overview?.roots ?? [];
  const repositories = overview?.repositories ?? [];

  return (
    <Stack gap="sm" data-testid="repository-roots">
      {roots.map((root) => (
        <Paper key={root.path} withBorder radius="md" px="sm" py={6}>
          <Group gap="xs" wrap="nowrap">
            <IconFolder size={16} style={{ flexShrink: 0 }} />
            <Text size="sm" truncate="end" style={{ flex: 1 }}>
              {root.path}
            </Text>
            {!root.found && (
              <Badge size="xs" color="red" variant="light">
                {t.notFound}
              </Badge>
            )}
            <Tooltip label={t.removeFolder}>
              <ActionIcon
                variant="subtle"
                color="gray"
                disabled={isScanning}
                onClick={() => void removeRoot(root.path).catch((e) => notifyError(t.removeFailed, e))}
                aria-label={t.removePath(root.path)}
              >
                <IconTrash size={14} />
              </ActionIcon>
            </Tooltip>
          </Group>
        </Paper>
      ))}
      <Group gap="xs">
        <Button
          size="xs"
          variant="light"
          leftSection={<IconFolderPlus size={14} />}
          disabled={isScanning}
          onClick={() => void pickRoot()}
          data-testid="repository-add-root"
        >
          {t.addFolder}
        </Button>
        {roots.length > 0 && (
          <Button
            size="xs"
            variant="default"
            leftSection={<IconRefresh size={14} />}
            loading={isScanning}
            onClick={() => void rescan().catch((e) => notifyError(t.scanFailed, e))}
            data-testid="repository-rescan"
          >
            {t.rescan}
          </Button>
        )}
      </Group>
      {roots.length > 0 && repositories.length === 0 && !isScanning && (
        <Text size="xs" c="dimmed">
          {t.noneFound}
        </Text>
      )}
      {repositories.length > 0 && (
        <ScrollArea.Autosize mah={REPOSITORY_LIST_MAX_HEIGHT} type="auto" offsetScrollbars>
          <Table verticalSpacing={4} fz="xs" stickyHeader data-testid="repository-list">
            <Table.Thead>
              <Table.Tr>
                <Table.Th>{t.columns.repository}</Table.Th>
                <Table.Th>{t.columns.project}</Table.Th>
                <Table.Th>{t.columns.folder}</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {repositories.map((repository) => (
                <Table.Tr key={repository.path}>
                  <Table.Td fw={500}>{repository.name}</Table.Td>
                  <Table.Td>
                    {repository.project ? (
                      <Group gap={6} wrap="nowrap">
                        {repository.codeHost && <CodeHostGlyph kind={repository.codeHost} />}
                        <Text size="sm">{repository.project}</Text>
                      </Group>
                    ) : (
                      <Tooltip label={repository.remoteUrl ?? t.noRemote}>
                        <Badge size="xs" color="gray" variant="light">
                          {t.outsideCodeHosts}
                        </Badge>
                      </Tooltip>
                    )}
                  </Table.Td>
                  <Table.Td c="dimmed" style={{ wordBreak: 'break-all' }}>
                    {repository.path}
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </ScrollArea.Autosize>
      )}
    </Stack>
  );
}
