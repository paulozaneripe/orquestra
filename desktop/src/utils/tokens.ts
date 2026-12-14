import { intlLocale, messages } from '../i18n';

/** Contagem de tokens curta: "850", "24,3 mil", "1,1 mi" (em inglês, "24.3K", "1.1M"). */
export function formatTokenCount(tokens: number): string {
  if (tokens < 1000) return String(tokens);
  const compact = new Intl.NumberFormat(intlLocale(), { maximumFractionDigits: 1 });
  const units = messages().chat.tokens;
  if (tokens < 1_000_000) return units.thousands(compact.format(tokens / 1000));
  return units.millions(compact.format(tokens / 1_000_000));
}
