import { Anchor, Box, Divider, Group, HoverCard, Menu, Text, ThemeIcon } from '@mantine/core';
import {
  IconBrandGithubFilled,
  IconBrandGitlab,
  IconBrowser,
  IconCopy,
  IconDownload,
  IconExternalLink,
  IconGlobe,
} from '@tabler/icons-react';
import { useState, type ComponentPropsWithoutRef } from 'react';
import { coreClient } from '../../core/coreClient';
import { useMessages } from '../../i18n';
import { notifyError } from '../../utils/notify';

export function ChatLink({ href, children, title, ...props }: ComponentPropsWithoutRef<'a'>) {
  const t = useMessages().app.links;
  const [point, setPoint] = useState<{ x: number; y: number } | null>(null);
  const [label, setLabel] = useState('');
  let url: URL;
  try {
    url = new URL(href ?? '');
  } catch {
    return (
      <a {...props} href={href} title={title} target="_blank" rel="noreferrer">
        {children}
      </a>
    );
  }
  if (!['https:', 'http:'].includes(url.protocol) || url.username || url.password) return <span>{children}</span>;
  const github = url.hostname === 'github.com';
  const gitlab = url.hostname === 'gitlab.com';
  const Icon = github ? IconBrandGithubFilled : gitlab ? IconBrandGitlab : IconGlobe;
  const [owner, repo, section, id] = url.pathname.split('/').filter(Boolean);
  const description =
    github && owner === 'settings' && repo === 'personal-access-tokens'
      ? t.tokens
      : github && owner && repo && !['settings', 'orgs', 'users', 'topics', 'features', 'marketplace'].includes(owner)
        ? [
            owner + '/' + repo,
            section === 'pull' && id
              ? t.pr + ' #' + id
              : section === 'issues' && id
                ? t.issue + ' #' + id
                : section
                  ? url.pathname.split('/').slice(3).join('/')
                  : t.repo,
          ].join(' · ')
        : url.pathname === '/'
          ? t.page
          : url.pathname;
  const open = { href: url.href, target: '_blank', rel: 'noreferrer' };
  const run = (action: Parameters<typeof coreClient.linkAction>[0]) =>
    void coreClient.linkAction(action, url.href).catch((error) => notifyError(t.failed, error));
  const link = (
    <a
      {...props}
      {...open}
      onMouseEnter={(e) => setLabel(e.currentTarget.innerText)}
      onContextMenu={(e) => {
        e.preventDefault();
        setPoint({ x: e.clientX, y: e.clientY });
      }}
    >
      {children}
    </a>
  );
  return (
    <>
      <HoverCard width="min(360px, 90vw)" openDelay={350} closeDelay={160} shadow="md" position="top" withinPortal radius="lg">
        <HoverCard.Target>{link}</HoverCard.Target>
        {!point && (
          <HoverCard.Dropdown
            data-testid="link-preview"
            p={0}
            style={{ background: 'var(--o-surface)', borderColor: 'var(--o-border)', overflow: 'hidden' }}
          >
            <Group justify="space-between" p="sm" wrap="nowrap">
              <Group gap={6} wrap="nowrap" style={{ minWidth: 0 }}>
                <Icon size={15} style={{ flexShrink: 0 }} />
                <Text size="xs" truncate dir="ltr">
                  {url.host}
                </Text>
              </Group>
              <Anchor {...open} size="xs" c="var(--o-text)" style={{ flexShrink: 0 }}>
                {t.open} <IconExternalLink size={13} style={{ verticalAlign: 'middle' }} />
              </Anchor>
            </Group>
            <Divider />
            <Group p="sm" gap="sm" wrap="nowrap">
              <ThemeIcon size={58} radius="md" variant="default" style={{ flexShrink: 0 }}>
                <Icon size={32} />
              </ThemeIcon>
              <Box style={{ minWidth: 0, overflowWrap: 'anywhere' }}>
                <Text size="sm" fw={600} lineClamp={2}>
                  {title || label || url.hostname}
                </Text>
                <Text size="xs" c="dimmed" lineClamp={2} mt={3} dir="auto">
                  {description}
                </Text>
              </Box>
            </Group>
          </HoverCard.Dropdown>
        )}
      </HoverCard>
      {point && (
        <Menu
          opened
          onChange={(opened) => {
            if (!opened) setPoint(null);
          }}
          position="bottom-start"
          offset={2}
          withinPortal
          shadow="lg"
          radius="md"
          width={228}
        >
          <Menu.Target>
            <Box component="span" pos="fixed" left={point.x} top={point.y} w={0} h={0} aria-hidden />
          </Menu.Target>
          <Menu.Dropdown data-testid="link-menu">
            <Menu.Item component="a" {...open} leftSection={<IconBrowser size={16} />}>
              {t.browser}
            </Menu.Item>
            <Menu.Divider />
            <Menu.Item leftSection={<IconCopy size={16} />} onClick={() => run('copy')}>
              {t.copy}
            </Menu.Item>
            <Menu.Item leftSection={<IconDownload size={16} />} onClick={() => run('save')}>
              {t.save}
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
      )}
    </>
  );
}
