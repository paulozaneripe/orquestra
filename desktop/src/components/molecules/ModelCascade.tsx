import { Badge, Text, UnstyledButton } from '@mantine/core';
import { IconCheck, IconChevronRight } from '@tabler/icons-react';
import { useState, type ReactNode } from 'react';

import { DEFAULT_EFFORT } from '../../config/chatSettings';
import type { ModelInfo, ModelRef, ProviderInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { groupModelsByFamily, type ModelFamily } from '../../utils/models';
import { ProviderIcon } from '../atoms/ProviderIcon';
import classes from './ModelCascade.module.css';

export interface ModelCascadeProps {
  providers: ProviderInfo[];
  isSelected: (ref: ModelRef) => boolean;
  /** Bloqueia modelos além dos de provedores não conectados (ex.: painel de juízes cheio). */
  isBlocked?: (ref: ModelRef) => boolean;
  onPick: (ref: ModelRef) => void;
  /** Item fixo no topo da lista, antes dos provedores (ex.: "Padrão" do LLM do Orquestrador). */
  header?: ReactNode;
}

const familyKey = (providerId: string, family: string) => `${providerId}::${family}`;
/** Modelo recém-escolhido entra no esforço padrão; quem o guarda pode manter o esforço anterior. */
const refOf = (provider: ProviderInfo, model: ModelInfo): ModelRef => ({
  providerId: provider.id,
  model: model.id,
  effort: DEFAULT_EFFORT,
});

/** Família aberta ao abrir o menu: a do primeiro modelo selecionado, se ela tiver mais de um modelo. */
function initialFamily(providers: ProviderInfo[], isSelected: ModelCascadeProps['isSelected']): string | null {
  for (const provider of providers) {
    const family = groupModelsByFamily(provider.models).find(
      (f) => f.models.length > 1 && f.models.some((m) => isSelected(refOf(provider, m))),
    );
    if (family) return familyKey(provider.id, family.name);
  }
  return null;
}

/** Menu em cascata: provedores e famílias à esquerda; ao passar o mouse numa família, os modelos dela abrem ao lado. */
export function ModelCascade({ providers, isSelected, isBlocked, onPick, header }: ModelCascadeProps) {
  const t = useMessages().richContent.models;
  const [activeKey, setActiveKey] = useState(() => initialFamily(providers, isSelected));
  const active = providers
    .flatMap((provider) => groupModelsByFamily(provider.models).map((family) => ({ provider, family })))
    .find(({ provider, family }) => familyKey(provider.id, family.name) === activeKey);

  const modelRow = (provider: ProviderInfo, model: ModelInfo, onHover?: () => void) => {
    const ref = refOf(provider, model);
    const isPickable = provider.status === 'ready' && !isBlocked?.(ref);
    return (
      <UnstyledButton
        key={model.id}
        className={classes.row}
        disabled={!isPickable}
        onClick={() => onPick(ref)}
        onMouseEnter={onHover}
        onFocus={onHover}
        data-testid={`model-option-${model.id}`}
      >
        <Text size="13px" lh="20px" className={classes.label}>
          {model.name}
        </Text>
        {isSelected(ref) && <IconCheck size={16} />}
      </UnstyledButton>
    );
  };

  const familyRow = (provider: ProviderInfo, family: ModelFamily) => {
    if (family.models.length === 1) return modelRow(provider, family.models[0], () => setActiveKey(null));
    const key = familyKey(provider.id, family.name);
    const open = () => setActiveKey(key);
    const hasSelected = family.models.some((m) => isSelected(refOf(provider, m)));
    return (
      <UnstyledButton
        key={key}
        className={classes.row}
        data-active={key === activeKey || undefined}
        data-unavailable={provider.status !== 'ready' || undefined}
        aria-expanded={key === activeKey}
        onMouseEnter={open}
        onFocus={open}
        onClick={open}
        data-testid={`model-family-${provider.id}-${family.name}`}
      >
        <Text size="13px" lh="20px" className={classes.label}>
          {family.name}
        </Text>
        {hasSelected && <IconCheck size={14} />}
        <Text size="xs" c="dimmed">
          {family.models.length}
        </Text>
        <IconChevronRight size={14} color="var(--o-text-dimmed)" />
      </UnstyledButton>
    );
  };

  return (
    <div className={classes.cascade} data-testid="model-cascade">
      <div className={classes.column}>
        {header && (
          <div className={classes.header} onMouseEnter={() => setActiveKey(null)}>
            {header}
          </div>
        )}
        {providers.map((provider) => (
          <div key={provider.id}>
            <div className={classes.providerHeader}>
              <ProviderIcon providerId={provider.id} size={18} />
              <Text size="xs" fw={600} c="dimmed" className={classes.label}>
                {provider.name} · {provider.vendor}
              </Text>
              {provider.status !== 'ready' && (
                <Badge size="xs" variant="light" color="gray">
                  {t.notConnected}
                </Badge>
              )}
            </div>
            {groupModelsByFamily(provider.models).map((family) => familyRow(provider, family))}
          </div>
        ))}
      </div>
      {/* A coluna das versões existe sempre: o menu não muda de largura ao passar por modelos sem versões. */}
      <div className={`${classes.column} ${classes.submenu}`} data-testid={active ? 'model-cascade-family' : undefined}>
        {active ? (
          <>
            <Text size="xs" fw={600} c="dimmed" className={classes.submenuHeader}>
              {active.family.name}
            </Text>
            {active.family.models.map((model) => modelRow(active.provider, model))}
          </>
        ) : (
          <Text size="xs" c="dimmed" className={classes.submenuHeader}>
            {t.hoverFamily}
          </Text>
        )}
      </div>
    </div>
  );
}
