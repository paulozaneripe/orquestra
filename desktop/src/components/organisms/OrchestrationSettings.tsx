import { Alert, Button, Combobox, Group, InputBase, Paper, Stack, Switch, Text, UnstyledButton } from '@mantine/core';
import { IconCheck, IconCpu, IconInfoCircle, IconSparkles } from '@tabler/icons-react';
import { useEffect, useState, type ReactNode } from 'react';

import { routerEffortLevels, routerEffortTextColor } from '../../config/chatSettings';
import { coreClient } from '../../core/coreClient';
import type { ProviderInfo, RouterModel } from '../../core/types';
import { useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { useUiStore } from '../../stores/useUiStore';
import { EffortSelect, ModelPickerPopover } from '../molecules/AgentModelFields';
import classes from './OrchestrationSettings.module.css';

const modelKey = ({ providerId, model }: { providerId: string; model: string }) => `${providerId}::${model}`;

/**
 * A escolha automática do "Para:": ligar ou desligar, pedidos de exemplo, o LLM do Orquestrador (só os modelos pequenos das
 * contas prontas; o padrão é o pequeno do provedor do LLM global) e o esforço limitado. Esperar o Começar antes de um pedido
 * que altera arquivos segue o modo de permissão da conversa ("Perguntar sempre").
 */
/** Os provedores das contas com só os modelos que o LLM do Orquestrador aceita, na ordem do menu dos agentes. */
function offeredProviders(providers: ProviderInfo[], models: RouterModel[]): ProviderInfo[] {
  return providers.flatMap((provider) => {
    const ids = new Set(models.filter((m) => m.providerId === provider.id).map((m) => m.model));
    return ids.size > 0 ? [{ ...provider, models: provider.models.filter((m) => ids.has(m.id)) }] : [];
  });
}

export function OrchestrationSettings() {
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
  const isDisabled = !settings.isAutoRouting || models === null;

  return (
    <Stack gap="sm" data-testid="orchestration-settings">
      <Paper withBorder radius="md" p="md">
        <SettingHeader
          icon={<IconSparkles size={18} />}
          title={t.autoRouting}
          description={t.autoRoutingDescription}
          checked={settings.isAutoRouting}
          onChange={(isAutoRouting) => updateOrchestration({ isAutoRouting })}
          testId="orchestration-auto-routing"
        />
        <Stack gap="sm" pl={30} mt="sm" className={classes.details} data-disabled={!settings.isAutoRouting || undefined}>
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
          {hasNoModel ? (
            <Alert color="orange" variant="light" icon={<IconInfoCircle size={16} />} data-testid="orchestration-no-model">
              <Stack gap="xs" align="flex-start">
                <Text size="sm">{t.noModel}</Text>
                <Button size="compact-sm" variant="light" onClick={() => useUiStore.getState().openSettings('agents')}>
                  {t.openAgents}
                </Button>
              </Stack>
            </Alert>
          ) : (
            <Group gap="sm" wrap="nowrap" align="flex-end">
              <ModelPickerPopover
                value={saved && chosen ? [{ ...saved, effort: settings.routerEffort }] : []}
                providers={offeredProviders(providers, models ?? [])}
                closeOnPick
                onPick={({ providerId, model }) => updateOrchestration({ routerModel: { providerId, model } })}
                header={(close) =>
                  defaultModel && (
                    <UnstyledButton
                      className={classes.defaultOption}
                      onClick={() => {
                        updateOrchestration({ routerModel: null });
                        close();
                      }}
                      data-testid="orchestration-router-default"
                    >
                      <span className={classes.defaultText}>
                        <Text size="13px" lh="20px">
                          {t.defaultOption}
                        </Text>
                        <Text size="xs" c="dimmed">
                          {t.defaultOptionDescription(defaultModel.name)}
                        </Text>
                      </span>
                      {!saved && <IconCheck size={16} />}
                    </UnstyledButton>
                  )
                }
                target={(toggle) => (
                  <InputBase
                    component="button"
                    type="button"
                    pointer
                    label={t.routerModel}
                    description={t.routerModelDescription}
                    disabled={isDisabled}
                    leftSection={<IconCpu size={16} />}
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
                label={t.effort}
                w={150}
                style={{ flexShrink: 0 }}
                disabled={isDisabled}
                model={chosen && { providerId: chosen.providerId, model: chosen.model, effort: settings.routerEffort }}
                limitLevels={(levels) => routerEffortLevels(levels, effortScale)}
                colorOf={routerEffortTextColor}
                onChange={(routerEffort) => updateOrchestration({ routerEffort })}
                data-testid="orchestration-router-effort"
              />
            </Group>
          )}
          <Text size="xs" c="dimmed">
            {t.consumption} {t.askModeNote}
          </Text>
        </Stack>
      </Paper>
    </Stack>
  );
}

interface SettingHeaderProps {
  icon: ReactNode;
  title: string;
  description: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  testId: string;
}

/** Cabeça de um bloco: o ícone, o nome e a frase de apoio, com a chave à direita. */
function SettingHeader({ icon, title, description, checked, onChange, testId }: SettingHeaderProps) {
  return (
    <Group gap={12} wrap="nowrap" align="flex-start">
      <span className={classes.icon}>{icon}</span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <Text size="sm" fw={500}>
          {title}
        </Text>
        <Text size="xs" c="dimmed">
          {description}
        </Text>
      </div>
      <Switch checked={checked} onChange={(event) => onChange(event.currentTarget.checked)} aria-label={title} data-testid={testId} />
    </Group>
  );
}
