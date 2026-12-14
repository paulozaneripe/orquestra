import { Divider, Popover, SegmentedControl, Stack, Text } from '@mantine/core';
import { IconChevronDown } from '@tabler/icons-react';
import { useState, type CSSProperties } from 'react';

import { effectiveEffort, effortColor, effortTextColor } from '../../config/chatSettings';
import type { Effort, ProviderInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { ControlButton } from '../atoms/ControlButton';
import { EffortName } from '../atoms/EffortName';
import { ProviderIcon } from '../atoms/ProviderIcon';
import { ModelCascade } from './ModelCascade';

interface ModelSelectorProps {
  providers: ProviderInfo[];
  providerId: string;
  model: string;
  effort: Effort;
  onModelChange: (providerId: string, model: string) => void;
  onEffortChange: (effort: Effort) => void;
}

/** Seletor abaixo do compositor: modelo (provedor → família → modelo) e o esforço que ele aceita. */
export function ModelSelector({ providers, providerId, model, effort, onModelChange, onEffortChange }: ModelSelectorProps) {
  const t = useMessages().richContent.models;
  const [opened, setOpened] = useState(false);
  const currentModel = providers.find((p) => p.id === providerId)?.models.find((m) => m.id === model);
  const effortScale = useCoreStore((s) => s.effortScale);
  const supported = currentModel?.effortLevels ?? [];
  const appliedEffort = effectiveEffort(effort, supported, effortScale);

  return (
    <Popover opened={opened} onChange={setOpened} position="top-end" shadow="lg" radius="md" withinPortal>
      <Popover.Target>
        <ControlButton onClick={() => setOpened((o) => !o)} aria-expanded={opened} testId="model-selector">
          {/* Mesmo ícone dos provedores nas configurações, no tamanho do texto do botão. */}
          {currentModel && <ProviderIcon providerId={providerId} size={18} />}
          <Text size="sm" c="var(--o-text)" span>
            {currentModel?.name ?? t.chooseModel}
          </Text>
          {appliedEffort && (
            <span data-testid="model-selector-effort">
              <EffortName effort={appliedEffort} scale={effortScale} color={effortTextColor(appliedEffort, effortScale)} />
            </span>
          )}
          <IconChevronDown size={14} />
        </ControlButton>
      </Popover.Target>
      {/* Cabe acima do compositor mesmo com ele no meio da tela (chat vazio), com o esforço embaixo. */}
      <Popover.Dropdown p={0} style={{ '--cascade-max-height': 'min(440px, calc(50vh - 110px))' } as CSSProperties}>
        <ModelCascade
          providers={providers}
          isSelected={(ref) => ref.providerId === providerId && ref.model === model}
          onPick={(ref) => {
            onModelChange(ref.providerId, ref.model);
            setOpened(false);
          }}
        />
        <Divider />
        <Stack gap={4} px={10} py={8} data-testid="effort-selector">
          <Text size="xs" fw={600} c="dimmed">
            {t.effort}
          </Text>
          {appliedEffort ? (
            <SegmentedControl
              size="xs"
              fullWidth
              // Compacto como a lista dos modelos acima: menos respiro em volta das opções.
              styles={{ root: { padding: 2 }, label: { paddingBlock: 2 } }}
              color={effortColor(appliedEffort, effortScale)}
              autoContrast
              value={appliedEffort}
              onChange={(value) => onEffortChange(value as Effort)}
              data={supported.map((level) => ({ value: level, label: <EffortName effort={level} scale={effortScale} /> }))}
            />
          ) : (
            <Text size="xs" c="dimmed">
              {t.noEffort}
            </Text>
          )}
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}
