import { Group, Popover, Stack, Text, Tooltip, UnstyledButton } from '@mantine/core';
import { useState } from 'react';

import { INTEGRATION_LABEL } from '../../config/tools';
import type { HostGitIdentity } from '../../core/types';
import { useMessages } from '../../i18n';
import { useSetupStore } from '../../stores/useSetupStore';
import { notifyError } from '../../utils/notify';
import { AVATAR_COLORS, DEFAULT_AVATAR_COLOR } from '../../utils/userProfile';
import { CodeHostGlyph } from '../atoms/ServiceIcons';
import { SignedCommitIcon } from '../atoms/SignedCommitIcon';
import { UserAvatar } from '../atoms/UserAvatar';
import { ColorSwatchPicker } from './ColorSwatchPicker';

/** Algarismos da chave GPG mostrados no tooltip (o começo do id longo basta para reconhecê-la). */
const GPG_KEY_PREVIEW = 8;

/** Tooltip do selo: uma linha por host, com o logo, e a chave GPG resumida ou "sem assinatura". */
function SignedCommitsByHost({ identities }: { identities: HostGitIdentity[] }) {
  const m = useMessages().chat.user;
  return (
    <Stack gap={6} py={2} data-testid="user-signed-commits-hosts">
      <Text size="xs" style={{ opacity: 0.7 }}>
        {m.signedCommits}
      </Text>
      {identities.map((identity) => (
        <Group key={identity.kind} gap={6} wrap="nowrap" justify="space-between" miw={200}>
          <Group gap={6} wrap="nowrap">
            <CodeHostGlyph kind={identity.kind} size={14} />
            <Text size="xs">{INTEGRATION_LABEL[identity.kind]}</Text>
          </Group>
          {identity.signing ? (
            <Group gap={4} wrap="nowrap">
              <SignedCommitIcon size={14} />
              <Text size="xs" ff="monospace">
                {identity.signing.keyId.slice(0, GPG_KEY_PREVIEW)}…
              </Text>
            </Group>
          ) : (
            <Text size="xs" style={{ opacity: 0.7 }}>
              {m.unsigned}
            </Text>
          )}
        </Group>
      ))}
    </Stack>
  );
}

/** Rodapé da barra lateral: o avatar (clique troca a cor), o nome, o usuário do git e o selo de commit assinado. O estado do
 * núcleo fica no topo da conversa. */
export function UserIdentity() {
  const m = useMessages();
  const user = useSetupStore((s) => s.status?.user ?? null);
  const git = useSetupStore((s) => s.status?.git ?? null);
  // Nome git do primeiro host (o mesmo que vale nos repositórios sem remote de um host conectado).
  const gitName = git?.identities[0]?.userName;
  const saveUserProfile = useSetupStore((s) => s.saveUserProfile);
  const [isPickerOpen, setPickerOpen] = useState(false);
  const name = user?.name ?? m.chat.user.you;
  const avatarColor = user?.avatarColor ?? DEFAULT_AVATAR_COLOR;

  const changeColor = async (color: string) => {
    if (!user) return;
    try {
      await saveUserProfile(user.name, color);
    } catch (e) {
      notifyError(m.chat.user.avatarColorFailed, e);
    }
  };

  return (
    <Group gap={10} wrap="nowrap" style={{ minWidth: 0 }}>
      <Popover
        opened={isPickerOpen}
        onChange={setPickerOpen}
        position="top-start"
        shadow="md"
        withArrow
        arrowPosition="center"
        disabled={!user}
      >
        <Popover.Target>
          <UnstyledButton
            onClick={() => setPickerOpen((open) => !open)}
            aria-label={m.chat.user.changeAvatarColor}
            style={{ borderRadius: '50%', cursor: user ? 'pointer' : 'default' }}
            data-testid="user-avatar"
          >
            <UserAvatar name={name} color={avatarColor} size={32} />
          </UnstyledButton>
        </Popover.Target>
        <Popover.Dropdown p="sm" data-testid="user-avatar-colors">
          <Stack gap={8}>
            <Text size="xs" fw={600} c="dimmed">
              {m.chat.user.avatarColor}
            </Text>
            {/* Seis cores por linha. */}
            <div style={{ maxWidth: 184 }}>
              <ColorSwatchPicker colors={AVATAR_COLORS} value={avatarColor} onChange={(color) => void changeColor(color)} size={24} />
            </div>
          </Stack>
        </Popover.Dropdown>
      </Popover>
      <div style={{ minWidth: 0 }}>
        <Group gap={6} wrap="nowrap">
          <Text size="sm" fw={500} truncate="end" data-testid="user-name">
            {name}
          </Text>
          {git?.identities.some((identity) => identity.signing) && (
            <Tooltip label={<SignedCommitsByHost identities={git.identities} />} openDelay={300}>
              <span style={{ display: 'inline-flex' }} data-testid="user-signed-commits">
                <SignedCommitIcon size={16} />
              </span>
            </Tooltip>
          )}
        </Group>
        {gitName && (
          <Text size="xs" c="dimmed" truncate="end" data-testid="user-git-name">
            @{gitName}
          </Text>
        )}
      </div>
    </Group>
  );
}
