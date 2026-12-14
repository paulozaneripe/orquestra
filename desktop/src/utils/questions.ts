import { messages } from '../i18n';

/** Perguntas que o modelo faz ao usuário num bloco ```question (formato ensinado pelo núcleo). */
export type QuestionKind = 'single' | 'multiple' | 'text';

export interface QuestionOption {
  label: string;
  description?: string;
}

export interface Question {
  question: string;
  kind: QuestionKind;
  options: QuestionOption[];
  allowOther: boolean;
  placeholder?: string;
}

export interface QuestionAnswer {
  selected: string[];
  other: string;
}

/** Valor da opção "Outro" (texto livre) dentro das opções escolhidas. */
export const OTHER_OPTION = '__other__';
/** Acima disso, a escolha única vira uma lista de seleção em vez de botões de opção. */
export const MAX_RADIO_OPTIONS = 6;

const KINDS: QuestionKind[] = ['single', 'multiple', 'text'];

function parseOption(raw: unknown): QuestionOption | null {
  if (typeof raw === 'string') return raw.trim() ? { label: raw.trim() } : null;
  if (!raw || typeof raw !== 'object') return null;
  const { label, description } = raw as Record<string, unknown>;
  if (typeof label !== 'string' || !label.trim()) return null;
  return { label: label.trim(), description: typeof description === 'string' && description.trim() ? description.trim() : undefined };
}

function parseQuestion(raw: unknown): Question {
  if (!raw || typeof raw !== 'object') throw new Error(messages().richContent.question.errors.notAnObject);
  const fields = raw as Record<string, unknown>;
  if (typeof fields.question !== 'string' || !fields.question.trim())
    throw new Error(messages().richContent.question.errors.missingQuestion);
  const options = (Array.isArray(fields.options) ? fields.options : []).map(parseOption).filter((o): o is QuestionOption => o !== null);
  const requested = KINDS.find((k) => k === fields.kind);
  const kind: QuestionKind = options.length === 0 ? 'text' : ((requested === 'text' ? 'single' : requested) ?? 'single');
  return {
    question: fields.question.trim(),
    kind,
    options: kind === 'text' ? [] : options,
    allowOther: kind !== 'text' && fields.allowOther === true,
    placeholder: typeof fields.placeholder === 'string' ? fields.placeholder : undefined,
  };
}

/** Uma pergunta (objeto) ou várias (array). Lança erro com a explicação quando o JSON não serve. */
export function parseQuestions(code: string): Question[] {
  const parsed: unknown = JSON.parse(code);
  const list = Array.isArray(parsed) ? parsed : [parsed];
  if (list.length === 0) throw new Error(messages().richContent.question.errors.empty);
  return list.map(parseQuestion);
}

export const emptyAnswer = (): QuestionAnswer => ({ selected: [], other: '' });

/** Valores escolhidos, com o texto de "Outro" no lugar do marcador. */
export function answerValues(question: Question, answer: QuestionAnswer): string[] {
  if (question.kind === 'text') return answer.other.trim() ? [answer.other.trim()] : [];
  return answer.selected.map((value) => (value === OTHER_OPTION ? answer.other.trim() : value)).filter((value) => value.length > 0);
}

export function isAnswered(question: Question, answer: QuestionAnswer): boolean {
  const choseOtherWithoutText = answer.selected.includes(OTHER_OPTION) && !answer.other.trim();
  return answerValues(question, answer).length > 0 && !choseOtherWithoutText;
}

/** Mensagem enviada ao modelo com as respostas, uma pergunta por bloco. */
export function formatAnswers(questions: Question[], answers: QuestionAnswer[]): string {
  return questions.map((q, i) => `${q.question}\n→ ${answerValues(q, answers[i]).join(', ')}`).join('\n\n');
}
