import { ActionIcon, Combobox, InputBase, Popover, Text } from '@mantine/core';
import { IconInfoCircle, IconLifebuoy, IconSparkles } from '@tabler/icons-react';
import { useEffect, useState, type ReactNode } from 'react';

import { routerEffortLevels, routerEffortTextColor } from '../../config/chatSettings';
import { coreClient } from '../../core/coreClient';
import type { ProviderInfo, RouterModel } from '../../core/types';
import { useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { EffortSelect, ModelPickerPopover, PinnedOptionButton, nestedFloatingStrategy } from './AgentModelFields';
import { ModelTableRow } from './ModelTable';
import classes from './OrchestratorModelRow.module.css';

const modelKey = ({ providerId, model }: { providerId: string; model: string }) => `${providerId}::${model}`;

/** Os provedores das contas com só os modelos que o LLM do Orquestrador aceita, na ordem do menu dos agentes. */
function offeredProviders(providers: ProviderInfo[], models: RouterModel[]): ProviderInfo[] {
  return providers.flatMap((provider) => {
    const ids = new Set(models.filter((m) => m.providerId === provider.id).map((m) => m.model));
    return ids.size > 0 ? [{ ...provider, models: provider.models.filter((m) => ids.has(m.id)) }] : [];
  });
}

interface OrchestratorModelRowProps {
  /** O ícone com os exemplos do que ele faz (aba Agentes). */
  hasExamples?: boolean;
  /** `false` dentro de um painel flutuante (ver `ModelPickerPopover`). */
  withinPortal?: boolean;
}

/**
 * O Orquestrador das filas na tabela dos LLMs: o LLM dele (só os modelos pequenos das contas prontas; o padrão é o pequeno
 * do provedor do LLM global) com o esforço limitado, e exemplos do que ele faz.
 */
export function OrchestratorModelRow({ hasExamples = false, withinPortal = true }: OrchestratorModelRowProps) {
  const t = useMessages().settings.orchestration;
  const settings = useSettingsStore((s) => s.orchestration);
  const updateOrchestration = useSettingsStore((s) => s.updateOrchestration);
  const effortScale = useCoreStore((s) => s.effortScale);
  // A lista muda com as contas e o LLM global: lida a cada vez que a aba abre.
  const providers = useCoreStore((s) => s.providers);
  const globalModel = useCoreStore((s) => s.globalModel);
  const [models, setModels] = useState<RouterModel[] | null>(null);
  useEffect(() => {
    let isCurrent = true;
    coreClient
      .routerModels()
      .then((loaded) => isCurrent && setModels(loaded))
      .catch(() => isCurrent && setModels([]));
    return () => {
      isCurrent = false;
    };
  }, [providers, globalModel]);

  const saved = settings.routerModel;
  const defaultModel = models?.find((m) => m.isDefault);
  const chosen = (saved && models?.find((m) => modelKey(m) === modelKey(saved))) || defaultModel;
  const hasNoModel = models !== null && !chosen;
  const isDisabled = models === null;

  return (
    <ModelTableRow
      testId="orchestrator-row"
      icon={<IconSparkles size={16} color="var(--mantine-color-violet-text)" />}
      name={
        <Text size="sm" truncate="end">
          {t.orchestrator}
        </Text>
      }
      action={hasExamples && <DutiesPopover />}
      fields={
        hasNoModel ? (
          <Text size="xs" c="yellow" data-testid="orchestration-no-model">
            {t.noModel}
          </Text>
        ) : (
          <>
            <ModelPickerPopover
              value={saved && chosen ? [{ ...saved, effort: settings.routerEffort }] : []}
              providers={offeredProviders(providers, models ?? [])}
              closeOnPick
              withinPortal={withinPortal}
              onPick={({ providerId, model }) => updateOrchestration({ routerModel: { providerId, model } })}
              header={(close) =>
                defaultModel && (
                  <PinnedOptionButton
                    close={close}
                    option={{
                      label: t.defaultOption,
                      description: t.defaultOptionDescription(defaultModel.name),
                      isSelected: !saved,
                      onPick: () => updateOrchestration({ routerModel: null }),
                    }}
                  />
                )
              }
              target={(toggle) => (
                <InputBase
                  component="button"
                  type="button"
                  pointer
                  aria-label={t.routerModel}
                  size="xs"
                  classNames={{ input: classes.input }}
                  disabled={isDisabled}
                  rightSectionWidth={22}
                  rightSection={<Combobox.Chevron />}
                  rightSectionPointerEvents="none"
                  onClick={toggle}
                  style={{ flex: 1, minWidth: 0 }}
                  data-testid="orchestration-router-model"
                >
                  {chosen && (saved ? chosen.name : t.defaultModel(chosen.name))}
                </InputBase>
              )}
            />
            <EffortSelect
              aria-label={t.effort}
              size="xs"
              classNames={{ input: classes.input }}
              w={92}
              leftSectionWidth={20}
              rightSectionWidth={20}
              style={{ flexShrink: 0 }}
              disabled={isDisabled}
              model={chosen && { providerId: chosen.providerId, model: chosen.model, effort: settings.routerEffort }}
              limitLevels={(levels) => routerEffortLevels(levels, effortScale)}
              colorOf={routerEffortTextColor}
              onChange={(routerEffort) => updateOrchestration({ routerEffort })}
              comboboxProps={{ withinPortal, floatingStrategy: nestedFloatingStrategy(withinPortal) }}
              data-testid="orchestration-router-effort"
            />
          </>
        )
      }
    />
  );
}

/** "Ver exemplos": o que o Orquestrador faz, num balão. */
function DutiesPopover() {
  const t = useMessages().settings.orchestration;
  const [isOpen, setOpen] = useState(false);
  return (
    <Popover opened={isOpen} onChange={setOpen} width={460} position="bottom-end" shadow="lg" withinPortal>
      <Popover.Target>
        <ActionIcon
          variant="subtle"
          color="gray"
          onClick={() => setOpen((opened) => !opened)}
          // Com o balão aberto, o Esc fecha só ele: a marca faz o modal das Configurações ignorar a tecla.
          data-mantine-stop-propagation={isOpen || undefined}
          onKeyDown={(event) => event.key === 'Escape' && setOpen(false)}
          aria-label={t.seeExamples}
          title={t.seeExamples}
          data-testid="orchestration-see-examples"
        >
          <IconInfoCircle size={16} />
        </ActionIcon>
      </Popover.Target>
      <Popover.Dropdown p="md">
        <Duty icon={<IconSparkles size={18} />} title={t.autoRouting} description={t.autoRoutingDescription}>
          <div className={classes.examples} role="table" aria-label={t.autoRouting} data-testid="orchestration-examples">
            <div className={classes.exampleHead} role="row">
              <span role="columnheader">{t.youAsk}</span>
              <span role="columnheader">{t.whoHandles}</span>
            </div>
            {t.examples.map(({ request, target }) => (
              <div key={request} className={classes.exampleRow} role="row">
                <Text size="sm" role="cell">
                  {request}
                </Text>
                <Text size="sm" c="dimmed" role="cell">
                  {target}
                </Text>
              </div>
            ))}
          </div>
        </Duty>
        <Duty icon={<IconLifebuoy size={18} />} title={t.recovery} description={t.recoveryDescription} />
      </Popover.Dropdown>
    </Popover>
  );
}

interface DutyProps {
  icon: ReactNode;
  title: string;
  description: string;
  children?: ReactNode;
}

/** Uma das coisas que o Orquestrador faz: o ícone, o nome e a frase de apoio, com os detalhes embaixo. */
function Duty({ icon, title, description, children }: DutyProps) {
  return (
    <div className={classes.duty}>
      <span className={classes.icon}>{icon}</span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <Text size="sm" fw={500}>
          {title}
        </Text>
        <Text size="xs" c="dimmed">
          {description}
        </Text>
        {children}
      </div>
    </div>
  );
}
