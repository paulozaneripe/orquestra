import { Box } from '@mantine/core';

import type { CoreStatus } from '../../core/types';

const STATUS_COLORS: Record<CoreStatus, string> = {
  online: 'var(--mantine-color-green-6)',
  connecting: 'var(--mantine-color-yellow-6)',
  offline: 'var(--mantine-color-red-6)',
};

export function StatusDot({ status, size = 8 }: { status: CoreStatus; size?: number }) {
  return <Box w={size} h={size} style={{ borderRadius: '50%', background: STATUS_COLORS[status], flexShrink: 0 }} />;
}
