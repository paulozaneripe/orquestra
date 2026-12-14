import { IconRosetteDiscountCheck } from '@tabler/icons-react';

/** Selo de commit assinado: a roseta de "verificado", em verde. */
export function SignedCommitIcon({ size = 16 }: { size?: number }) {
  return <IconRosetteDiscountCheck size={size} color="var(--mantine-color-green-6)" aria-hidden style={{ flexShrink: 0 }} />;
}
