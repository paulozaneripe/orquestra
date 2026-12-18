import { Box, Button, Group, Stack, Stepper, Text, ThemeIcon, Title } from '@mantine/core';
import { IconCircleCheck } from '@tabler/icons-react';
import { useEffect, useState, type ReactNode } from 'react';

import { INTEGRATION_LABEL } from '../../config/tools';
import type { SetupStatus, SetupStep } from '../../core/types';
import { useCoreStore } from '../../stores/useCoreStore';
import { useRepositoryStore } from '../../stores/useRepositoryStore';
import { isSetupStepDone, SETUP_STEPS, useSetupStore } from '../../stores/useSetupStore';
import { Logo } from '../atoms/Logo';
import { LanguageSelect } from '../molecules/LanguageSelect';
import { ThemeQuickPicker } from '../molecules/ThemeQuickPicker';
import { UpdateButton } from '../molecules/UpdateButton';
import { GitProfileForm } from '../organisms/GitProfileForm';
import { IntegrationConnections } from '../organisms/IntegrationConnections';
import { ProviderConnections } from '../organisms/ProviderConnections';
import { RepositoryRoots } from '../organisms/RepositoryRoots';
import { UserProfileForm } from '../organisms/UserProfileForm';
import { notifyError } from '../../utils/notify';
import { useMessages } from '../../i18n';
import classes from './SetupPage.module.css';

function StepIntro({ title, description }: { title: string; description: string }) {
  return (
    <div>
      <Title order={4}>{title}</Title>
      <Text size="sm" c="dimmed">
        {description}
      </Text>
    </div>
  );
}

function StepNavigation({
  onBack,
  onNext,
  nextLabel,
  canAdvance,
}: {
  onBack: () => void;
  onNext: () => void;
  nextLabel: string;
  canAdvance: boolean;
}) {
  const m = useMessages();
  return (
    <Group justify="space-between">
      <Button variant="default" onClick={onBack}>
        {m.common.actions.back}
      </Button>
      <Button onClick={onNext} disabled={!canAdvance} data-testid="setup-next">
        {nextLabel}
      </Button>
    </Group>
  );
}

/** Etapa opcional: segue com as pastas indicadas ou sem nenhuma (dá para indicar depois, nas configurações). */
function RepositoriesStep({ onBack, onNext }: { onBack: () => void; onNext: () => void }) {
  const hasRoots = useRepositoryStore((s) => (s.overview?.roots.length ?? 0) > 0);
  const isScanning = useRepositoryStore((s) => s.isScanning);
  const finishRepositoriesStep = useSetupStore((s) => s.finishRepositoriesStep);
  const [isSaving, setIsSaving] = useState(false);
  const m = useMessages();
  const step = m.settings.setup.steps.repositories;

  const finish = async () => {
    setIsSaving(true);
    try {
      await finishRepositoriesStep();
      onNext();
    } catch (e) {
      notifyError(m.settings.setup.stepFailed, e);
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <Stack gap="lg" mt="lg">
      <StepIntro title={step.title} description={step.intro} />
      <RepositoryRoots />
      <Group justify="space-between">
        <Button variant="default" onClick={onBack}>
          {m.common.actions.back}
        </Button>
        <Button
          variant={hasRoots ? 'filled' : 'default'}
          onClick={() => void finish()}
          loading={isSaving}
          disabled={isScanning}
          data-testid="setup-next"
        >
          {hasRoots ? m.common.actions.continue : m.settings.setup.skipStep}
        </Button>
      </Group>
    </Stack>
  );
}

function SummaryRow({ label, value }: { label: string; value: ReactNode }) {
  return (
    <Group gap="sm" wrap="nowrap" align="flex-start">
      <IconCircleCheck size={18} color="var(--mantine-color-green-6)" style={{ flexShrink: 0, marginTop: 1 }} />
      <Text size="sm" w={110} c="dimmed" style={{ flexShrink: 0 }}>
        {label}
      </Text>
      <Text size="sm">{value}</Text>
    </Group>
  );
}

function SetupSummary({ status }: { status: SetupStatus }) {
  const providers = useCoreStore((s) => s.providers);
  const finishReview = useSetupStore((s) => s.finishReview);
  const { git } = status;
  const providerNames = status.providers.map((c) => providers.find((p) => p.id === c.providerId)?.name ?? c.providerId);
  const roots = status.repositoryRoots;
  const m = useMessages();
  const summary = m.settings.setup.summary;

  return (
    <Stack gap="lg" align="center" py="md">
      <ThemeIcon size={56} radius="xl" color="green" variant="light">
        <IconCircleCheck size={32} />
      </ThemeIcon>
      <div style={{ textAlign: 'center' }}>
        <Title order={3}>{summary.title}</Title>
        <Text size="sm" c="dimmed">
          {summary.description}
        </Text>
      </div>
      <Stack gap="xs" w="100%" maw={560}>
        {status.user && <SummaryRow label={summary.you} value={status.user.name} />}
        {git?.identities.map((identity) => (
          <SummaryRow
            key={identity.kind}
            label={`Git · ${INTEGRATION_LABEL[identity.kind]}`}
            value={summary.git(
              identity.userName,
              identity.userEmail,
              identity.host,
              identity.signing ? summary.gpg(identity.signing.keyId) : summary.noGpg,
            )}
          />
        ))}
        <SummaryRow label={summary.repositories} value={roots.length > 0 ? roots.join(', ') : summary.noRepositories} />
        {status.integrations.map((integration) => (
          <SummaryRow
            key={integration.kind}
            label={INTEGRATION_LABEL[integration.kind]}
            value={summary.account(integration.username, integration.baseUrl)}
          />
        ))}
        <SummaryRow label="LLMs" value={providerNames.join(', ')} />
      </Stack>
      <Button size="md" onClick={finishReview} data-testid="setup-finish">
        {summary.start}
      </Button>
    </Stack>
  );
}

/** Posição da etapa no Stepper (a ordem é a de `SETUP_STEPS`). */
const step = (name: SetupStep) => SETUP_STEPS.indexOf(name);

/** Passo a passo: nome -> YouTrack e GitLab ou GitHub -> Git (uma chave SSH por host conectado) -> pastas dos repositórios
 * (opcional) -> pelo menos um LLM. A ordem é garantida pelo núcleo. */
export function SetupPage() {
  const status = useSetupStore((s) => s.status);
  const capturePreviewStep = useSetupStore((s) => s.capturePreviewStep);
  const [active, setActive] = useState(() => (status ? SETUP_STEPS.indexOf(status.currentStep) : 0));
  const m = useMessages();
  const { setup } = m.settings;
  const { steps } = setup;

  useEffect(() => {
    if (capturePreviewStep) setActive(SETUP_STEPS.indexOf(capturePreviewStep));
  }, [capturePreviewStep]);

  if (!status) return null;
  const reachedIndex = SETUP_STEPS.indexOf(status.currentStep);

  return (
    <Box className={classes.root}>
      <Box className={`${classes.header} drag`}>
        <Logo size={24} withText />
        <Text size="sm" c="dimmed" ml="sm">
          {setup.header}
        </Text>
        {/* Atualização, tema e idioma vêm antes do passo 1: quem tem o Windows em outro idioma escolhe aqui. */}
        <Group className={`${classes.actions} no-drag`} gap="xs" wrap="nowrap">
          <UpdateButton />
          <Box className={classes.language}>
            <LanguageSelect />
          </Box>
          <ThemeQuickPicker showsAppearanceLink={false} />
        </Group>
      </Box>
      <Box className={classes.body}>
        <Box className={classes.content}>
          <Stepper
            active={active}
            onStepClick={setActive}
            size="sm"
            wrap={false}
            // O traço entre os passos é flexível: sem largura mínima, os rótulos o espremiam até sumir.
            styles={{ separator: { minWidth: 24, marginInline: 10 } }}
            data-testid="setup-stepper"
          >
            <Stepper.Step
              label={steps.profile.label}
              description={steps.profile.description}
              allowStepSelect={reachedIndex >= step('profile')}
            >
              <Stack gap="lg" mt="lg">
                <StepIntro title={steps.profile.title} description={steps.profile.intro} />
                {/* Segue para a próxima etapa pendente: numa configuração antiga, que só não tinha o nome, vai direto ao fim. */}
                <UserProfileForm submitLabel={setup.saveAndContinue} onSaved={(next) => setActive(SETUP_STEPS.indexOf(next.currentStep))} />
              </Stack>
            </Stepper.Step>
            <Stepper.Step
              label={steps.integrations.label}
              description={steps.integrations.description}
              allowStepSelect={reachedIndex >= step('integrations')}
            >
              <Stack gap="lg" mt="lg">
                <StepIntro title={steps.integrations.title} description={steps.integrations.intro} />
                <IntegrationConnections />
                <StepNavigation
                  onBack={() => setActive(step('profile'))}
                  onNext={() => setActive(step('git'))}
                  nextLabel={m.common.actions.continue}
                  canAdvance={isSetupStepDone(status, 'integrations')}
                />
              </Stack>
            </Stepper.Step>
            <Stepper.Step label={steps.git.label} description={steps.git.description} allowStepSelect={reachedIndex >= step('git')}>
              <Stack gap="lg" mt="lg">
                <StepIntro title={steps.git.title} description={steps.git.intro} />
                <GitProfileForm
                  submitLabel={setup.saveAndContinue}
                  onSaved={() => setActive(step('repositories'))}
                  onBack={() => setActive(step('integrations'))}
                />
              </Stack>
            </Stepper.Step>
            <Stepper.Step
              label={steps.repositories.label}
              description={steps.repositories.description}
              allowStepSelect={reachedIndex >= step('repositories')}
            >
              <RepositoriesStep onBack={() => setActive(step('git'))} onNext={() => setActive(step('providers'))} />
            </Stepper.Step>
            <Stepper.Step
              label={steps.providers.label}
              description={steps.providers.description}
              allowStepSelect={reachedIndex >= step('providers')}
            >
              <Stack gap="lg" mt="lg">
                <StepIntro title={steps.providers.title} description={steps.providers.intro} />
                <ProviderConnections />
                <StepNavigation
                  onBack={() => setActive(step('repositories'))}
                  onNext={() => setActive(step('done'))}
                  nextLabel={setup.finishStep}
                  canAdvance={isSetupStepDone(status, 'providers')}
                />
              </Stack>
            </Stepper.Step>
            <Stepper.Completed>
              <SetupSummary status={status} />
            </Stepper.Completed>
          </Stepper>
        </Box>
      </Box>
    </Box>
  );
}
