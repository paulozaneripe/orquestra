import { Button, Group, Popover, Text, Tooltip, UnstyledButton } from '@mantine/core';
import {
  IconAlertTriangle,
  IconCheck,
  IconCpu,
  IconGitBranch,
  IconGitPullRequest,
  IconHandStop,
  IconListCheck,
  IconPencil,
  IconPlayerPlay,
} from '@tabler/icons-react';
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import { canDeliver, currentAgentId } from '../../config/orchestration';
import type { AgentProfile, BranchChoice, Run } from '../../core/types';
import { useCurrentQueue } from '../../hooks/useCurrentQueue';
import { useMessages } from '../../i18n';
import { AgentContextRing } from './AgentContextRing';
import { AgentModelTableRow } from './AgentModelTableRow';
import { ModelTable } from './ModelTable';
import { RunRepositories } from './RunRepositories';
import { focusComposer } from '../../utils/composerFocus';
import { DecisionHeading } from './Decision';
import decision from './Decision.module.css';
import classes from './RunActionStrip.module.css';

interface RunActionStripProps {
  run: Run;
  agents: AgentProfile[];
  /** Decisão sobre a execução esperando a resposta do núcleo: os botões ficam travados. */
  isDecidingRun: boolean;
  /** Aprova com as branches escolhidas (editáveis pelo lápis). */
  onApprovePlan: (choices: BranchChoice[]) => void;
  onDiscardPlan: () => void;
  /** Commit, push e MR do trabalho aprovado. */
  onDeliver: () => void;
  /** Encerra a execução parada à espera da resposta sobre um bloqueio. */
  onDismissBlocker: () => void;
  /** Agente cuja resposta deu erro e parou a execução, se ela pode continuar nele (nulo: a falha foi outra). */
  failedAgentId: string | null;
  /** O agente que falhou atua de novo, com o contexto da execução. */
  onResume: () => void;
}

/** Faixa fina acima do campo de mensagem, só enquanto uma decisão espera o usuário: aprovar o plano, responder a um bloqueio,
 * continuar depois da falha de um agente ou entregar o trabalho aprovado. */
export function RunActionStrip(props: RunActionStripProps) {
  const { run } = props;
  if (run.status === 'awaitingPlanApproval') return <PlanStrip {...props} />;
  if (run.status === 'awaitingBlockerAnswer') return <BlockerStrip {...props} />;
  if (canDeliver(run)) return <DeliverStrip {...props} />;
  if (props.failedAgentId) return <FailureStrip {...props} />;
  return null;
}

/** Troca do LLM do agente ali mesmo (gravada no agente, como na coluna da fila): para o LLM que falhou ou chegou ao limite. */
function AgentModelButton({ agentId, agents }: { agentId: string; agents: AgentProfile[] }) {
  const m = useMessages();
  const agent = agents.find((a) => a.id === agentId);
  if (!agent) return null;
  return (
    <Popover position="top-end" shadow="lg" radius="md" width="min(560px, 90vw)" withinPortal>
      <Popover.Target>
        <Button size="xs" variant="subtle" color="gray" leftSection={<IconCpu size={14} />} data-testid="failed-agent-model">
          {m.runs.actionStrip.changeModel}
        </Button>
      </Popover.Target>
      <Popover.Dropdown p={0}>
        <ModelTable isPanel>
          <AgentModelTableRow agent={agent} nameAside={<AgentContextRing agent={agent} />} withinPortal={false} showsGlobalName />
        </ModelTable>
      </Popover.Dropdown>
    </Popover>
  );
}

/** Um agente falhou (o LLM deu erro ou chegou ao limite): trocar o LLM dele e continuar dali, sem voltar ao início da fila. */
function FailureStrip({ agents, failedAgentId, isDecidingRun, onResume }: RunActionStripProps) {
  const m = useMessages();
  if (!failedAgentId) return null;
  const name = agents.find((a) => a.id === failedAgentId)?.name ?? m.runs.someAgent;
  return (
    <Strip kind="failure">
      <IconAlertTriangle size={19} className={classes.icon} />
      <Text size="sm" className={classes.text}>
        <b>{m.runs.actionStrip.failedTitle(name)}</b> · {m.runs.actionStrip.failedHint}
      </Text>
      <Group gap={6} ml="auto">
        <AgentModelButton agentId={failedAgentId} agents={agents} />
        <Button size="xs" leftSection={<IconPlayerPlay size={14} />} onClick={onResume} loading={isDecidingRun} data-testid="resume-run">
          {m.common.actions.continue}
        </Button>
      </Group>
    </Strip>
  );
}

function Strip({ kind, children }: { kind: string; children: ReactNode }) {
  const t = useMessages().runs.decision;
  return (
    <section className={decision.section} aria-label={t.next} data-kind={kind} data-testid="run-action-strip">
      <DecisionHeading title={t.next} />
      <div className={decision.panel}>
        <div className={classes.strip}>{children}</div>
      </div>
    </section>
  );
}

/** Plano pronto: quantos repositórios, a branch (editável no lápis), descartar e aprovar. */
function PlanStrip({ run, isDecidingRun, onApprovePlan, onDiscardPlan }: RunActionStripProps) {
  const m = useMessages();
  const t = m.runs.actionStrip;
  const planChoices = useMemo(
    () => run.repositories.map(({ project, branch, baseBranch }): BranchChoice => ({ project, branch, baseBranch })),
    [run.repositories],
  );
  // As escolhas recomeçam a cada plano (um ajuste pode trocar os repositórios); pela assinatura, e não pela referência:
  // outra atualização da mesma execução não apaga o que o usuário digitou.
  const [choices, setChoices] = useState(planChoices);
  const planSignature = JSON.stringify(planChoices);
  useEffect(() => setChoices(planChoices), [planSignature]); // eslint-disable-line react-hooks/exhaustive-deps
  const changeChoice = (changed: BranchChoice) =>
    setChoices((current) => current.map((c) => (c.project === changed.project ? changed : c)));

  const hasEmptyBranch = choices.some((c) => !c.branch.trim());
  const withoutFolder = run.repositories.filter((r) => r.localPath === null);
  const isPlanReady = !hasEmptyBranch && withoutFolder.length === 0;
  const branches = [...new Set(choices.map((c) => c.branch.trim()).filter(Boolean))];
  const branchSummary = branches.length === 1 ? branches[0] : t.branchesCount(branches.length);

  return (
    <Strip kind="plan">
      <IconListCheck size={19} className={classes.icon} />
      <Text size="sm" className={classes.text}>
        <b>{t.planReady}</b>
        {' · '}
        {run.repositories.length === 0 ? t.noRepository : t.repositoriesCount(run.repositories.length)}
      </Text>
      {run.repositories.length > 0 && (
        <Popover position="top-start" shadow="lg" radius="md" withinPortal>
          <Popover.Target>
            <UnstyledButton
              className={classes.branch}
              data-invalid={!isPlanReady || undefined}
              title={t.editBranch}
              aria-label={t.editBranchAria(branchSummary)}
              data-testid="plan-branch-edit"
            >
              {withoutFolder.length > 0 || hasEmptyBranch ? <IconAlertTriangle size={13} /> : <IconGitBranch size={13} />}
              <Text size="xs" truncate="end">
                {hasEmptyBranch ? t.emptyBranch : withoutFolder.length > 0 ? t.noLocalFolder : branchSummary}
              </Text>
              <IconPencil size={12} />
            </UnstyledButton>
          </Popover.Target>
          <Popover.Dropdown p="xs" w="min(460px, 90vw)">
            <RunRepositories repositories={run.repositories} choices={choices} onChoiceChange={changeChoice} isDisabled={isDecidingRun} />
          </Popover.Dropdown>
        </Popover>
      )}
      <Group gap={6} ml="auto">
        <Button size="xs" variant="default" onClick={() => focusComposer()} leftSection={<IconPencil size={14} />}>
          {m.runs.decision.edit}
        </Button>
        <Button size="xs" variant="subtle" color="gray" onClick={onDiscardPlan} disabled={isDecidingRun} data-testid="discard-plan">
          {t.discard}
        </Button>
        <Button
          size="xs"
          leftSection={<IconCheck size={14} />}
          onClick={() => onApprovePlan(choices)}
          loading={isDecidingRun}
          disabled={!isPlanReady}
          data-testid="approve-plan"
        >
          {m.common.actions.approve}
        </Button>
      </Group>
    </Strip>
  );
}

/** Quem resolve o bloqueio perguntou: a resposta vai pelo campo de mensagem; dá para encerrar a execução. */
function BlockerStrip({ run, agents, isDecidingRun, onDismissBlocker }: RunActionStripProps) {
  const m = useMessages();
  const t = m.runs.actionStrip;
  const resolver = agents.find((a) => a.id === currentAgentId(run));
  return (
    <Strip kind="blocker">
      <IconHandStop size={19} className={classes.icon} />
      <Text size="sm" className={classes.text}>
        <b>{t.blockerTitle}</b>
        {' · '}
        {t.blockerNeedsAnswer(resolver?.name ?? m.runs.someAgent)}
      </Text>
      <Group gap={6} ml="auto">
        <Button size="xs" onClick={() => focusComposer()}>
          {m.runs.decision.reply}
        </Button>
        <Button size="xs" variant="subtle" color="gray" onClick={onDismissBlocker} loading={isDecidingRun} data-testid="dismiss-blocker">
          {t.dismiss}
        </Button>
      </Group>
    </Strip>
  );
}

/** Trabalho aprovado (ou publicação que não terminou): o Publicador faz commit, push, o MR e comenta no YouTrack. Se ele
 * falhou pelo LLM, dá para trocá-lo antes de publicar de novo. */
function DeliverStrip({ run, agents, failedAgentId, isDecidingRun, onDeliver }: RunActionStripProps) {
  const t = useMessages().runs.actionStrip;
  const { asksBeforePublishing } = useCurrentQueue();
  const isRetry = run.kind === 'delivery';
  return (
    <Strip kind="deliver">
      <IconGitPullRequest size={19} className={classes.icon} />
      <Text size="sm" className={classes.text}>
        {isRetry ? (
          <>
            <b>{t.retryTitle}</b> · {t.retryHint}
          </>
        ) : (
          <>
            <b>{t.approvedTitle}</b> · {t.approvedHint}
          </>
        )}
      </Text>
      {failedAgentId && (
        <Group gap={6} ml="auto">
          <AgentModelButton agentId={failedAgentId} agents={agents} />
        </Group>
      )}
      <Tooltip label={t.deliverTooltip(asksBeforePublishing)} openDelay={300}>
        <Button
          size="xs"
          ml={failedAgentId ? undefined : 'auto'}
          leftSection={<IconGitPullRequest size={14} />}
          onClick={onDeliver}
          loading={isDecidingRun}
          data-testid="deliver-run"
        >
          {isRetry ? t.publishAgain : t.publish}
        </Button>
      </Tooltip>
    </Strip>
  );
}
