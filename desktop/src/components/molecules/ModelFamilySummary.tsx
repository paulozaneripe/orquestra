import { Badge, Button, Collapse, Group, Stack, Text } from '@mantine/core';
import { IconChevronDown, IconChevronUp } from '@tabler/icons-react';
import { useState } from 'react';

import type { ModelInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { groupModelsByFamily, modelVersionLabel } from '../../utils/models';

interface ModelFamilySummaryProps {
  models: ModelInfo[];
  testId?: string;
}

/** Modelos de um provedor em uma linha de resumo; expandido, uma linha por família com as versões. */
export function ModelFamilySummary({ models, testId }: ModelFamilySummaryProps) {
  const t = useMessages().richContent.models;
  const [expanded, setExpanded] = useState(false);
  const families = groupModelsByFamily(models);

  return (
    <Stack gap={6} mt="sm" data-testid={testId}>
      <Group gap="xs">
        <Text size="sm" c="dimmed">
          {t.summary(models.length, families.length)}
        </Text>
        <Button
          variant="subtle"
          size="compact-xs"
          color="gray"
          rightSection={expanded ? <IconChevronUp size={14} /> : <IconChevronDown size={14} />}
          onClick={() => setExpanded((e) => !e)}
          aria-expanded={expanded}
        >
          {expanded ? t.hideModels : t.showModels}
        </Button>
      </Group>
      <Collapse in={expanded}>
        <Stack gap={6}>
          {families.map((family) => (
            <Group key={family.name} gap="xs" wrap="nowrap" align="center">
              <Text size="sm" fw={600} w={170} style={{ flexShrink: 0 }}>
                {family.name}
              </Text>
              <Group gap={4}>
                {family.models.map((model) => (
                  <Badge key={model.id} size="sm" variant="light" color="gray" tt="none" fw={500} title={model.name}>
                    {modelVersionLabel(model)}
                  </Badge>
                ))}
              </Group>
            </Group>
          ))}
        </Stack>
      </Collapse>
    </Stack>
  );
}
