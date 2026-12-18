import { IconRosetteDiscountCheck } from '@tabler/icons-react';
import type { CSSProperties } from 'react';

/** Selo de commit assinado: a roseta de "verificado", em verde. */
export function SignedCommitIcon({ size = 16, style }: { size?: number; style?: CSSProperties }) {
  return <IconRosetteDiscountCheck size={size} color="var(--mantine-color-green-6)" aria-hidden style={{ flexShrink: 0, ...style }} />;
}
