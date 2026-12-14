import { Button, Group, Stack, Text, TextInput } from '@mantine/core';
import { useState, type FormEvent } from 'react';

import { useSetupStore } from '../../stores/useSetupStore';
import { notifyError } from '../../utils/notify';
import { useMessages } from '../../i18n';
import { AVATAR_COLORS, DEFAULT_AVATAR_COLOR, isValidUserName, sanitizeUserNameInput, USER_NAME_MAX_CHARS } from '../../utils/userProfile';
import type { SetupStatus } from '../../core/types';
import { UserAvatar } from '../atoms/UserAvatar';
import { ColorSwatchPicker } from '../molecules/ColorSwatchPicker';

interface UserProfileFormProps {
  submitLabel: string;
  onSaved?: (status: SetupStatus) => void;
}

/** Quem usa o Orquestra: o nome (obrigatório, só letras e a pontuação de nomes) e a cor do avatar com a inicial. */
export function UserProfileForm({ submitLabel, onSaved }: UserProfileFormProps) {
  const user = useSetupStore((s) => s.status?.user ?? null);
  const saveUserProfile = useSetupStore((s) => s.saveUserProfile);
  const [name, setName] = useState(user?.name ?? '');
  const [avatarColor, setAvatarColor] = useState(user?.avatarColor ?? DEFAULT_AVATAR_COLOR);
  const [isSaving, setIsSaving] = useState(false);
  const canSave = isValidUserName(name);
  const m = useMessages();
  const t = m.settings.userProfile;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!canSave) return;
    setIsSaving(true);
    try {
      onSaved?.(await saveUserProfile(name, avatarColor));
    } catch (e) {
      notifyError(t.saveFailed, e);
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <form onSubmit={(e) => void submit(e)}>
      <Stack gap="lg">
        <Group gap="lg" wrap="nowrap" align="flex-start">
          <UserAvatar name={name} color={avatarColor} size={64} data-testid="setup-user-avatar" />
          <Stack gap="md" style={{ flex: 1 }}>
            <TextInput
              label={t.name}
              description={t.nameDescription}
              placeholder={t.namePlaceholder}
              required
              autoFocus
              maxLength={USER_NAME_MAX_CHARS}
              value={name}
              onChange={(e) => setName(sanitizeUserNameInput(e.currentTarget.value))}
              data-testid="setup-user-name"
            />
            <div>
              <Text size="sm" fw={500} mb={6}>
                {t.avatarColor}
              </Text>
              <ColorSwatchPicker colors={AVATAR_COLORS} value={avatarColor} onChange={setAvatarColor} testId="setup-user-color" />
            </div>
          </Stack>
        </Group>
        <Group justify="flex-end">
          <Button type="submit" disabled={!canSave} loading={isSaving} data-testid="setup-user-save">
            {submitLabel}
          </Button>
        </Group>
      </Stack>
    </form>
  );
}
