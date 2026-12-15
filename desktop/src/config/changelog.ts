import changelog from '../changelog.json';
import type { Locale } from '../i18n';

/** Um item do changelog, nos dois idiomas do app (Markdown curto). */
export type ChangelogItem = Record<Locale, string>;

/** Tipos de mudança, na ordem em que aparecem na janela de novidades e nas notas da release. */
export const CHANGELOG_SECTIONS = ['features', 'improvements', 'fixes'] as const;
export type ChangelogSection = (typeof CHANGELOG_SECTIONS)[number];

/** O que uma versão trouxe. `changelog.json` é a fonte única: a janela de novidades e as notas da release saem dele. */
export type ChangelogEntry = { version: string; date: string } & Partial<Record<ChangelogSection, ChangelogItem[]>>;

/** Da mais nova para a mais antiga. */
export const CHANGELOG: ChangelogEntry[] = changelog;

/** Compara versões `x.y.z` pelos números (0.1.10 vem depois de 0.1.9). */
export function compareVersions(a: string, b: string): number {
  const parts = (version: string) => version.split('.').map((part) => Number.parseInt(part, 10) || 0);
  const [left, right] = [parts(a), parts(b)];
  for (let index = 0; index < Math.max(left.length, right.length); index++) {
    const difference = (left[index] ?? 0) - (right[index] ?? 0);
    if (difference !== 0) return difference;
  }
  return 0;
}

/**
 * O que veio depois da última versão vista, até a atual (inclusive), da mais nova para a mais antiga. Sem versão vista
 * (instalação de antes da janela de novidades), só a atual.
 */
export function changelogSince(lastSeenVersion: string | null, currentVersion: string): ChangelogEntry[] {
  return CHANGELOG.filter(
    (entry) =>
      compareVersions(entry.version, currentVersion) <= 0 &&
      (lastSeenVersion === null
        ? compareVersions(entry.version, currentVersion) === 0
        : compareVersions(entry.version, lastSeenVersion) > 0),
  );
}
