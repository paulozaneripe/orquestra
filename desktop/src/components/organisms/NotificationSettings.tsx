import { ActionIcon, Group, Paper, Select, Stack, Switch, Text, Tooltip } from '@mantine/core';
import { IconPlayerPlay } from '@tabler/icons-react';

import { COMPLETION_KINDS, NOTIFICATION_SOUND_IDS, type CompletionKind, type NotificationSoundId } from '../../config/notifications';
import { useMessages } from '../../i18n';
import { useNotificationStore } from '../../stores/useNotificationStore';
import { playNotificationSound } from '../../utils/sounds';

function CompletionPreferenceCard({ kind }: { kind: CompletionKind }) {
  const preference = useNotificationStore((s) => s.preferences[kind]);
  const updatePreference = useNotificationStore((s) => s.updatePreference);
  const isSilent = preference.sound === 'none';
  const m = useMessages();
  const t = m.settings.notifications;
  const { title, description } = t.kinds[kind];
  const soundOptions = NOTIFICATION_SOUND_IDS.map((id) => ({ value: id, label: t.sounds[id] }));

  const changeSound = (value: string | null) => {
    if (!value) return;
    const sound = value as NotificationSoundId;
    updatePreference(kind, { sound });
    playNotificationSound(sound);
  };

  return (
    <Paper withBorder radius="md" p="md" data-testid={`notification-${kind}`}>
      <Stack gap="sm">
        <div>
          <Text fw={600} size="sm">
            {title}
          </Text>
          <Text size="xs" c="dimmed">
            {description}
          </Text>
        </div>
        <Group gap="xs" align="flex-end" wrap="nowrap">
          <Select
            label={t.sound}
            data={soundOptions}
            value={preference.sound}
            onChange={changeSound}
            allowDeselect={false}
            w={220}
            data-testid={`notification-${kind}-sound`}
          />
          <Tooltip label={t.previewSound} openDelay={300}>
            <ActionIcon
              variant="default"
              size={36}
              onClick={() => playNotificationSound(preference.sound)}
              disabled={isSilent}
              aria-label={t.previewSoundOf(title)}
              data-testid={`notification-${kind}-preview`}
            >
              <IconPlayerPlay size={16} />
            </ActionIcon>
          </Tooltip>
        </Group>
        <Switch
          checked={preference.showsSystemNotification}
          onChange={(event) => updatePreference(kind, { showsSystemNotification: event.currentTarget.checked })}
          label={t.systemNotification.label}
          description={t.systemNotification.description}
          data-testid={`notification-${kind}-system`}
        />
      </Stack>
    </Paper>
  );
}

/** Som e aviso do Windows para cada momento em que um agente ou o chat livre termina. */
export function NotificationSettings() {
  return (
    <Stack gap="sm">
      {COMPLETION_KINDS.map((kind) => (
        <CompletionPreferenceCard key={kind} kind={kind} />
      ))}
    </Stack>
  );
}
