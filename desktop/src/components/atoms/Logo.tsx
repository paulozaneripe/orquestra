import { Group, Text } from '@mantine/core';

interface LogoProps {
  size?: number;
  withText?: boolean;
}

/** Marca do Orquestra: três agentes (nós) ligados a um regente central. */
export function Logo({ size = 28, withText = false }: LogoProps) {
  return (
    <Group gap={8} wrap="nowrap">
      <svg width={size} height={size} viewBox="0 0 32 32" fill="none" aria-hidden>
        <circle cx="16" cy="16" r="15" stroke="var(--o-accent)" strokeWidth="2" />
        <path d="M16 16 L9 10 M16 16 L23 10 M16 16 L16 25" stroke="var(--o-text)" strokeWidth="2" strokeLinecap="round" />
        <circle cx="16" cy="16" r="3.4" fill="var(--o-accent)" />
        <circle cx="9" cy="10" r="2.4" fill="var(--o-text)" />
        <circle cx="23" cy="10" r="2.4" fill="var(--o-text)" />
        <circle cx="16" cy="25" r="2.4" fill="var(--o-text)" />
      </svg>
      {withText && (
        <Text fw={600} size="md" c="var(--o-text)">
          Orquestra
        </Text>
      )}
    </Group>
  );
}
