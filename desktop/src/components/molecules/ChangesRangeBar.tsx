import { Button, Group, Select, Stack, Text, type ComboboxItem } from '@mantine/core';
import { IconCheck, IconGitCommit } from '@tabler/icons-react';

import type { ChangesRange, RepositoryChanges } from '../../core/types';
import { useMessages } from '../../i18n';
import { isInOrder, isSingleCommit, isWholeBranch, singleCommitRange, WHOLE_BRANCH } from '../../utils/changesRange';
import { formatRelativeDate } from '../../utils/dates';
import classes from './ChangesRangeBar.module.css';

/** Valores das pontas nos seletores (um hash de commit nunca é igual a eles). */
const FROM_BASE = 'base';
const TO_CURRENT = 'current';

interface ChangesRangeBarProps {
  repository: RepositoryChanges;
  range: ChangesRange;
  onChange: (range: ChangesRange) => void;
}

/**
 * "Comparar [de] e [até]", como no GitLab: a base ou um commit, e um commit ou a versão atual. O "de" precisa vir antes do
 * "até"; "Só este commit" põe à esquerda o commit anterior ao da direita e "Ver tudo" volta para a base e a versão atual.
 */
export function ChangesRangeBar({ repository, range, onChange }: ChangesRangeBarProps) {
  const m = useMessages().panels.changesRange;
  const { commits } = repository;
  const isSingle = isSingleCommit(commits, range);
  const position = (index: number) => m.commitPosition(commits.length - index, commits.length);
  const details = new Map<string, { hash?: string; description: string }>([
    [FROM_BASE, { description: m.baseDescription }],
    [TO_CURRENT, { description: repository.source === 'workCopy' ? m.currentWorkCopyDescription : m.currentBranchDescription }],
    ...commits.map((commit, index): [string, { hash: string; description: string }] => [
      commit.hash,
      { hash: commit.shortHash, description: `${position(index)} · ${commit.author} · ${formatRelativeDate(commit.committedAt)}` },
    ]),
  ]);
  const commitItem = (disabled: boolean) => (commit: RepositoryChanges['commits'][number]) => ({
    value: commit.hash,
    label: `${commit.shortHash} ${commit.subject}`,
    disabled,
  });
  const fromData: ComboboxItem[] = [
    { value: FROM_BASE, label: repository.baseBranch ?? m.baseLabel },
    ...commits.map((commit) => commitItem(!isInOrder(commits, commit.hash, range.to))(commit)),
  ];
  const toData: ComboboxItem[] = [
    { value: TO_CURRENT, label: m.currentLabel },
    ...commits.map((commit) => commitItem(!isInOrder(commits, range.from, commit.hash))(commit)),
  ];
  const renderOption = ({ option, checked }: { option: ComboboxItem; checked?: boolean }) => {
    const detail = details.get(option.value);
    const subject = detail?.hash ? option.label.slice(detail.hash.length + 1) : option.label;
    return (
      <Group gap={8} wrap="nowrap" align="flex-start" className={classes.option}>
        <span className={classes.check}>{checked && <IconCheck size={14} />}</span>
        <Stack gap={0} miw={0}>
          <Text size="sm" truncate="end">
            {detail?.hash && <span className={classes.hash}>{detail.hash}</span>} {subject}
          </Text>
          <Text size="xs" c="dimmed" truncate="end">
            {detail?.description}
          </Text>
        </Stack>
      </Group>
    );
  };
  const chooseTo = (to: string | null) => onChange(isSingle && to !== null ? singleCommitRange(commits, to) : { from: range.from, to });

  return (
    <Group gap={6} wrap="wrap" className={classes.bar} data-testid="changes-range">
      <Text size="sm" c="dimmed">
        {m.compare}
      </Text>
      <Select
        size="xs"
        className={classes.select}
        data={fromData}
        value={range.from ?? FROM_BASE}
        onChange={(value) => onChange({ from: value === FROM_BASE ? null : value, to: range.to })}
        renderOption={renderOption}
        allowDeselect={false}
        comboboxProps={{ width: 520, position: 'bottom-start' }}
        maxDropdownHeight={360}
        aria-label={m.fromAriaLabel}
        data-testid="changes-range-from"
      />
      <Text size="sm" c="dimmed">
        {m.and}
      </Text>
      <Select
        size="xs"
        className={classes.select}
        data={toData}
        value={range.to ?? TO_CURRENT}
        onChange={(value) => chooseTo(value === TO_CURRENT ? null : value)}
        renderOption={renderOption}
        allowDeselect={false}
        comboboxProps={{ width: 520, position: 'bottom-start' }}
        maxDropdownHeight={360}
        aria-label={m.toAriaLabel}
        data-testid="changes-range-to"
      />
      {range.to !== null && (
        <Button
          size="compact-xs"
          variant={isSingle ? 'light' : 'subtle'}
          color={isSingle ? undefined : 'gray'}
          leftSection={<IconGitCommit size={14} />}
          onClick={() => onChange(isSingle ? { from: null, to: range.to } : singleCommitRange(commits, range.to!))}
          aria-pressed={isSingle}
          data-testid="changes-range-single"
        >
          {m.singleCommit}
        </Button>
      )}
      {!isWholeBranch(range) && (
        <Button size="compact-xs" variant="subtle" color="gray" onClick={() => onChange(WHOLE_BRANCH)} data-testid="changes-range-reset">
          {m.showAll}
        </Button>
      )}
    </Group>
  );
}
