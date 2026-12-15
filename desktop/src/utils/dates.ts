import { intlLocale, messages, type Messages } from '../i18n';

export interface RecencyGroup<T> {
  label: string;
  items: T[];
}

const DAY_MS = 86_400_000;

const BUCKETS: { label: (dates: Messages['common']['dates']) => string; maxAgeDays: number }[] = [
  { label: (dates) => dates.today, maxAgeDays: 0 },
  { label: (dates) => dates.yesterday, maxAgeDays: 1 },
  { label: (dates) => dates.last7Days, maxAgeDays: 7 },
  { label: (dates) => dates.last30Days, maxAgeDays: 30 },
  { label: (dates) => dates.older, maxAgeDays: Number.POSITIVE_INFINITY },
];

function daysSinceStartOfToday(iso: string, now: Date): number {
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const time = new Date(iso).getTime();
  return time >= startOfToday ? 0 : Math.ceil((startOfToday - time) / DAY_MS);
}

/** Agrupa itens por recência (como o histórico do ChatGPT), preservando a ordem recebida. */
export function groupByRecency<T>(items: T[], dateOf: (item: T) => string, now = new Date()): RecencyGroup<T>[] {
  const dates = messages().common.dates;
  const groups = BUCKETS.map((b) => ({ label: b.label(dates), maxAgeDays: b.maxAgeDays, items: [] as T[] }));
  for (const item of items) {
    const age = daysSinceStartOfToday(dateOf(item), now);
    groups.find((g) => age <= g.maxAgeDays)!.items.push(item);
  }
  return groups.filter((g) => g.items.length > 0).map(({ label, items }) => ({ label, items }));
}

const TIME_OPTIONS: Intl.DateTimeFormatOptions = { hour: '2-digit', minute: '2-digit' };
const DAY_MONTH_OPTIONS: Intl.DateTimeFormatOptions = { day: 'numeric', month: 'short' };
const FULL_DATE_OPTIONS: Intl.DateTimeFormatOptions = { day: 'numeric', month: 'short', year: 'numeric' };

/** Data curta para listas: hora se for hoje, dia e mês neste ano, data completa nos anteriores. */
export function formatShortDate(iso: string, now = new Date()): string {
  const date = new Date(iso);
  if (daysSinceStartOfToday(iso, now) === 0) return new Intl.DateTimeFormat(intlLocale(), TIME_OPTIONS).format(date);
  const options = date.getFullYear() === now.getFullYear() ? DAY_MONTH_OPTIONS : FULL_DATE_OPTIONS;
  return new Intl.DateTimeFormat(intlLocale(), options).format(date).replace('.', '');
}

/** Linha de situação das abas da conversa: quando foi a última leitura, ou o que está acontecendo antes dela. */
export const loadedAtLabel = (loadedAt: number | null, pending: string) =>
  loadedAt ? messages().common.dates.updatedAt(formatShortDate(new Date(loadedAt).toISOString())) : pending;

const RELATIVE_STEPS: { unit: Intl.RelativeTimeFormatUnit; seconds: number }[] = [
  { unit: 'year', seconds: 31_536_000 },
  { unit: 'month', seconds: 2_592_000 },
  { unit: 'week', seconds: 604_800 },
  { unit: 'day', seconds: 86_400 },
  { unit: 'hour', seconds: 3_600 },
  { unit: 'minute', seconds: 60 },
];

/** Data relativa ("há 3 dias", "ontem", "agora"), para comentários. */
export function formatRelativeDate(iso: string, now = new Date()): string {
  const elapsed = (new Date(iso).getTime() - now.getTime()) / 1000;
  const step = RELATIVE_STEPS.find((candidate) => Math.abs(elapsed) >= candidate.seconds);
  if (!step) return messages().common.dates.now;
  return new Intl.RelativeTimeFormat(intlLocale(), { numeric: 'auto' }).format(Math.round(elapsed / step.seconds), step.unit);
}

/** Duração curta: "45 s", "6 min", "1 h 12 min". */
export function formatDuration(milliseconds: number): string {
  const seconds = Math.max(0, Math.round(milliseconds / 1000));
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
}

/** Dia do calendário (`2026-12-15`), por extenso no idioma do app, sem o fuso mudar o dia. */
export function formatCalendarDay(day: string): string {
  const [year, month, date] = day.split('-').map(Number);
  return new Intl.DateTimeFormat(intlLocale(), { dateStyle: 'long' }).format(new Date(year, month - 1, date));
}
