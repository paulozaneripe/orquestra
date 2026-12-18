import { Alert, Badge, Button, Group, Loader, SegmentedControl, Stack, Text, Tooltip, UnstyledButton } from '@mantine/core';
import {
  IconAlertCircle,
  IconChevronRight,
  IconFold,
  IconFoldDown,
  IconLayoutSidebarLeftCollapse,
  IconLayoutSidebarLeftExpand,
} from '@tabler/icons-react';
import { memo, useCallback, useMemo, useState } from 'react';

import { fileChangeBadge, UNCOMMITTED_BADGE_COLOR } from '../../config/changes';
import type { ChangedFile, MergeRequestOverview, RepositoryChanges } from '../../core/types';
import { useMessages } from '../../i18n';
import type { ConversationResourceEntry } from '../../stores/conversationResource';
import { chooseChangesRange, useChangesStore, useChosenChangesRange } from '../../stores/useChangesStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { isWholeBranch } from '../../utils/changesRange';
import { loadedAtLabel } from '../../utils/dates';
import {
  changeTotals,
  diffLines,
  projectShortName,
  reviewableRepositories,
  splitPath,
  type DiffLine,
  type DiffLineKind,
} from '../../utils/diff';
import { ChangesFileTree } from '../molecules/ChangesFileTree';
import { ChangesRangeBar } from '../molecules/ChangesRangeBar';
import { ConversationPanelFrame } from '../molecules/ConversationPanelFrame';
import classes from './ChangesPanel.module.css';

interface ChangesPanelProps {
  conversationId: string;
  entry: ConversationResourceEntry<RepositoryChanges[]>;
  /** Agentes trabalhando na cópia: o diff se atualiza sozinho. */
  isRunning: boolean;
  /** MRs da conversa (os mesmos da aba MRs): a branch já mergeada sai das abas de repositório. */
  mergeRequests: MergeRequestOverview[];
}

/** Aba Alterações: o diff contínuo de cada repositório da conversa, arquivo após arquivo, comparado com a branch base. */
export function ChangesPanel({ conversationId, entry, isRunning, mergeRequests }: ChangesPanelProps) {
  const m = useMessages().panels.changes;
  const load = useChangesStore((s) => s.load);
  const allRepositories = entry.result ?? [];
  const repositories = useMemo(() => reviewableRepositories(allRepositories, mergeRequests), [allRepositories, mergeRequests]);
  const areAllMerged = allRepositories.length > 0 && repositories.length === 0;
  const [chosenKey, setChosenKey] = useState<string | null>(null);
  const repository = repositories.find((r) => repositoryKey(r) === chosenKey) ?? repositories[0];

  return (
    <ConversationPanelFrame
      title={m.title}
      subtitle={isRunning ? m.autoRefresh : loadedAtLabel(entry.loadedAt, m.loading)}
      isLoading={entry.isLoading}
      onRefresh={() => void load(conversationId)}
      isWide
      testId="changes-panel"
    >
      {entry.error && (
        <Alert color="red" icon={<IconAlertCircle size={16} />}>
          {entry.error}
        </Alert>
      )}
      {!entry.result && entry.isLoading && <Loader size="sm" />}
      {areAllMerged && (
        <Text size="sm" c="dimmed" data-testid="changes-all-merged">
          {m.allMerged}
        </Text>
      )}
      {repositories.length > 1 && (
        <SegmentedControl
          size="xs"
          radius="xl"
          value={repository && repositoryKey(repository)}
          onChange={setChosenKey}
          data={repositories.map((r) => ({ value: repositoryKey(r), label: `${repositoryLabel(r, repositories)} · ${r.files.length}` }))}
          data-testid="changes-repositories"
          style={{ alignSelf: 'flex-start' }}
        />
      )}
      {repository && (
        <RepositoryDiff
          key={repositoryKey(repository)}
          conversationId={conversationId}
          repository={repository}
          isLoading={entry.isLoading}
        />
      )}
    </ConversationPanelFrame>
  );
}

/** Um repositório da aba é o projeto numa branch: a mesma conversa pode ter passado por mais de uma branch do projeto. */
const repositoryKey = (repository: RepositoryChanges) => `${repository.project}\n${repository.branch}`;

/**
 * Nome no seletor: o do projeto ou, quando ele aparece em mais de uma branch, o fim da branch (sem o tipo, como `fix/`),
 * que é o que as diferencia; o projeto completo e a branch inteira ficam na linha abaixo do seletor.
 */
function repositoryLabel(repository: RepositoryChanges, all: RepositoryChanges[]): string {
  const isRepeated = all.some((other) => other !== repository && other.project === repository.project);
  return isRepeated ? repository.branch.split('/').pop() || repository.branch : projectShortName(repository.project);
}

/** Rola o painel até o arquivo (só o painel: `scrollIntoView` rolaria também a janela do app). */
function scrollPanelTo(path: string) {
  const file = [...document.querySelectorAll<HTMLElement>('[data-testid="changes-file"]')].find((el) => el.dataset.path === path);
  const panel = file?.closest<HTMLElement>('[data-panel-scroller]');
  if (!file || !panel) return;
  panel.scrollTo({ top: panel.scrollTop + file.getBoundingClientRect().top - panel.getBoundingClientRect().top - 12 });
}

/**
 * Os arquivos começam recolhidos; o botão expande ou recolhe todos (a escolha vale enquanto o diff se atualiza). Ao lado, a
 * árvore dos arquivos: o clique abre o arquivo e rola até ele.
 */
interface RepositoryDiffProps {
  conversationId: string;
  repository: RepositoryChanges;
  isLoading: boolean;
}

function RepositoryDiff({ conversationId, repository, isLoading }: RepositoryDiffProps) {
  const m = useMessages().panels.changes;
  const totals = changeTotals(repository.files);
  // Enquanto a leitura do intervalo novo não volta, os seletores já mostram a escolha.
  const chosenRange = useChosenChangesRange(conversationId, repository.project);
  const range = isLoading && chosenRange ? chosenRange : repository.range;
  const [openPaths, setOpenPaths] = useState<ReadonlySet<string>>(() => new Set());
  const isAllOpen = repository.files.length > 0 && repository.files.every((file) => openPaths.has(file.path));
  const toggleAll = () => setOpenPaths(isAllOpen ? new Set() : new Set(repository.files.map((file) => file.path)));
  const toggleFile = useCallback(
    (path: string) =>
      setOpenPaths((current) => {
        const next = new Set(current);
        if (!next.delete(path)) next.add(path);
        return next;
      }),
    [],
  );
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const isTreeOpen = useSettingsStore((s) => s.isChangesTreeOpen);
  const toggleTree = useSettingsStore((s) => s.toggleChangesTree);
  const revealFile = (path: string) => {
    setSelectedPath(path);
    setOpenPaths((current) => (current.has(path) ? current : new Set(current).add(path)));
    // Depois de o arquivo abrir (o diff entra e a posição dos de baixo muda).
    requestAnimationFrame(() => scrollPanelTo(path));
  };
  const base = repository.baseBranch ?? m.defaultBase;
  const hasCommits = repository.commits.length > 0;
  return (
    <Stack gap="sm">
      <Text size="sm" c="dimmed">
        <Text span fw={600} c="var(--o-text)">
          {repository.project}
        </Text>{' '}
        · {repository.branch}
        {!hasCommits && ` ${m.comparedWith(base)}`}
      </Text>
      {repository.error && (
        <Alert color="orange" icon={<IconAlertCircle size={16} />}>
          {repository.error}
        </Alert>
      )}
      {(hasCommits || totals.files > 0) && (
        <div className={classes.toolbar}>
          {hasCommits && (
            <ChangesRangeBar
              repository={repository}
              range={range}
              onChange={(next) => chooseChangesRange(conversationId, repository.project, next)}
            />
          )}
          {totals.files > 0 && (
            <Group gap={6} fz="sm" className={hasCommits ? classes.toolbarDivided : undefined}>
              <Button
                size="compact-xs"
                variant="subtle"
                color="gray"
                onClick={toggleTree}
                leftSection={isTreeOpen ? <IconLayoutSidebarLeftCollapse size={14} /> : <IconLayoutSidebarLeftExpand size={14} />}
                aria-expanded={isTreeOpen}
                className={classes.treeToggle}
                data-testid="changes-tree-toggle"
              >
                {isTreeOpen ? m.collapseTree : m.showTree}
              </Button>
              <Text size="sm">{m.filesCount(totals.files)}</Text>
              <Text size="sm" className={classes.additions}>
                +{totals.additions}
              </Text>
              <Text size="sm" className={classes.deletions}>
                −{totals.deletions}
              </Text>
              {totals.uncommitted > 0 && (
                <Text size="sm" c="dimmed">
                  · {m.uncommittedCount(totals.uncommitted)}
                </Text>
              )}
              <Button
                size="compact-xs"
                variant="subtle"
                color="gray"
                ml="auto"
                leftSection={isAllOpen ? <IconFold size={14} /> : <IconFoldDown size={14} />}
                onClick={toggleAll}
                data-testid="changes-toggle-all"
              >
                {isAllOpen ? m.collapseAll : m.expandAll}
              </Button>
            </Group>
          )}
        </div>
      )}
      {!repository.error && repository.files.length === 0 && (
        <Text size="sm" c="dimmed">
          {isWholeBranch(range) ? m.noChangesOnBranch : m.noChangesInRange}
        </Text>
      )}
      {repository.files.length > 0 && (
        <div className={classes.layout} data-tree-collapsed={!isTreeOpen || undefined}>
          <ChangesFileTree files={repository.files} selectedPath={selectedPath} onSelect={revealFile} />
          <Stack gap="sm" miw={0}>
            {repository.files.map((file) => (
              <FileDiff key={file.path} file={file} isOpen={openPaths.has(file.path)} onToggle={toggleFile} />
            ))}
          </Stack>
        </div>
      )}
    </Stack>
  );
}

interface FileDiffProps {
  file: ChangedFile;
  isOpen: boolean;
  onToggle: (path: string) => void;
}

/** Um arquivo: cabeçalho que recolhe e o diff unificado com a numeração dos dois lados (lido só quando aberto). */
const FileDiff = memo(function FileDiff({ file, isOpen, onToggle }: FileDiffProps) {
  const m = useMessages().panels.changes;
  const lines = useMemo(() => (isOpen ? diffLines(file.patch) : []), [isOpen, file.patch]);
  const { folder, name } = splitPath(file.path);
  const kindBadge = fileChangeBadge(file.kind);

  return (
    <div className={classes.file} data-open={isOpen || undefined} data-path={file.path} data-testid="changes-file">
      <UnstyledButton className={classes.fileHeader} onClick={() => onToggle(file.path)} aria-expanded={isOpen}>
        <IconChevronRight size={14} className={classes.chevron} />
        <Tooltip label={file.oldPath ? `${file.oldPath} → ${file.path}` : file.path} openDelay={400} withArrow>
          {/* `direction: rtl` corta o começo do caminho quando falta espaço; o <bdi> mantém o texto na ordem certa. */}
          <span className={classes.path}>
            <bdi>
              <span className={classes.folder}>{folder}</span>
              {name}
            </bdi>
          </span>
        </Tooltip>
        {file.uncommitted && (
          <Badge size="xs" variant="light" color={UNCOMMITTED_BADGE_COLOR}>
            {m.uncommittedBadge}
          </Badge>
        )}
        {kindBadge && (
          <Badge size="xs" variant="light" color={kindBadge.color}>
            {kindBadge.label}
          </Badge>
        )}
        <Text size="xs" className={classes.additions} ff="monospace">
          +{file.additions}
        </Text>
        <Text size="xs" className={classes.deletions} ff="monospace">
          −{file.deletions}
        </Text>
      </UnstyledButton>
      {isOpen && <FileBody file={file} lines={lines} />}
    </div>
  );
});

/** Sinal na frente da linha (o hífen vira o sinal de menos, mais legível). */
const LINE_MARKER: Record<DiffLineKind, string> = { added: '+', removed: '−', context: '', hunk: '', note: '' };

function FileBody({ file, lines }: { file: ChangedFile; lines: DiffLine[] }) {
  const m = useMessages().panels.changes;
  if (file.binary) return <div className={classes.notice}>{m.binaryFile}</div>;
  if (!file.patch) return <div className={classes.notice}>{file.truncated ? m.fileTooLarge : m.noContentChange}</div>;
  return (
    <div className={classes.diff}>
      <table className={classes.table}>
        <tbody>
          {lines.map((line, index) => (
            <tr key={index} className={classes.line} data-kind={line.kind}>
              {line.kind === 'hunk' ? (
                <td colSpan={3} className={classes.code}>
                  {line.text}
                </td>
              ) : (
                <>
                  <td className={classes.number}>{line.oldNumber ?? ''}</td>
                  <td className={classes.number}>{line.newNumber ?? ''}</td>
                  <td className={classes.code}>
                    <span className={classes.marker}>{LINE_MARKER[line.kind]}</span>
                    {line.text}
                  </td>
                </>
              )}
            </tr>
          ))}
        </tbody>
      </table>
      {file.truncated && <div className={classes.notice}>{m.diffTruncated}</div>}
    </div>
  );
}
