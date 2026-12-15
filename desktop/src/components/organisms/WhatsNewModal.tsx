import { Badge, Button, Divider, Group, Modal, Stack, Text, Title } from '@mantine/core';
import { IconBug, IconSparkles, IconTrendingUp } from '@tabler/icons-react';
import { Fragment, type ReactNode } from 'react';

import { CHANGELOG_SECTIONS, type ChangelogEntry, type ChangelogSection } from '../../config/changelog';
import { OVER_MODAL_Z_INDEX } from '../../config/layout';
import { useLocaleStore, useMessages } from '../../i18n';
import { useWhatsNewStore } from '../../stores/useWhatsNewStore';
import { formatCalendarDay } from '../../utils/dates';
import { MarkdownContent } from '../molecules/MarkdownContent';

const SECTION_LOOK: Record<ChangelogSection, { icon: ReactNode; color: string }> = {
  features: { icon: <IconSparkles size={14} />, color: 'blue' },
  improvements: { icon: <IconTrendingUp size={14} />, color: 'teal' },
  fixes: { icon: <IconBug size={14} />, color: 'orange' },
};

/** O que cada versão trouxe, separado por tipo de mudança, no idioma do app. */
function ChangelogVersion({ entry, showsHeader }: { entry: ChangelogEntry; showsHeader: boolean }) {
  const m = useMessages().app.whatsNew;
  const locale = useLocaleStore((s) => s.locale);
  return (
    <Stack gap="sm" data-testid="whats-new-version" data-version={entry.version}>
      {showsHeader && <Title order={5}>{m.version(entry.version, formatCalendarDay(entry.date))}</Title>}
      {CHANGELOG_SECTIONS.map((section) => {
        const items = entry[section] ?? [];
        if (items.length === 0) return null;
        const look = SECTION_LOOK[section];
        return (
          <Stack key={section} gap={4} data-testid={`whats-new-${section}`}>
            <Badge variant="light" color={look.color} leftSection={look.icon} tt="none" size="md" w="fit-content">
              {m.sections[section]}
            </Badge>
            <MarkdownContent content={items.map((item) => `- ${item[locale]}`).join('\n')} />
          </Stack>
        );
      })}
    </Stack>
  );
}

/** Janela de novidades: abre sozinha depois de uma atualização e, com todo o histórico, pelas Configurações. */
export function WhatsNewModal() {
  const m = useMessages().app.whatsNew;
  const entries = useWhatsNewStore((s) => s.entries);
  const mode = useWhatsNewStore((s) => s.mode);
  const close = useWhatsNewStore((s) => s.close);
  const shown = entries ?? [];
  const isHistory = mode === 'history';
  const title = isHistory || shown.length === 0 ? m.historyTitle : m.title(shown[0].version);
  const showsHeaders = isHistory || shown.length > 1;
  return (
    <Modal
      opened={entries !== null}
      onClose={close}
      title={title}
      size="lg"
      centered
      // Abre também por cima das Configurações (Sobre → Ver novidades).
      zIndex={OVER_MODAL_Z_INDEX}
      data-testid="whats-new-modal"
    >
      <Stack gap="md">
        {!isHistory && shown.length > 1 && (
          <Text size="sm" c="dimmed">
            {m.skippedVersions(shown.length)}
          </Text>
        )}
        {shown.map((entry, index) => (
          <Fragment key={entry.version}>
            {index > 0 && <Divider />}
            <ChangelogVersion entry={entry} showsHeader={showsHeaders} />
          </Fragment>
        ))}
        <Group justify="flex-end">
          <Button onClick={close} data-testid="whats-new-close">
            {m.close}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
