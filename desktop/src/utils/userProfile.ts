import { AGENT_COLORS } from '../config/agentAppearance';

/** Mesmo limite do núcleo, que é quem valida o nome de verdade. */
export const USER_NAME_MAX_CHARS = 60;

/** O avatar usa a paleta do selo dos agentes (todas as cores com contraste para a letra branca). */
export const AVATAR_COLORS = AGENT_COLORS;
export const DEFAULT_AVATAR_COLOR = AVATAR_COLORS[0].value;

/** O que não cabe num nome: tudo que não é letra (com acento), espaço, apóstrofo ou hífen. */
const NOT_A_NAME_CHAR = /[^\p{L} '’-]/gu;

/** Tira do que foi digitado os números e símbolos (sem deixar dois espaços onde eles estavam), mantendo letras com acento e a
 * pontuação de nomes. O NFC junta o acento digitado à parte com a letra, como o núcleo espera. */
export const sanitizeUserNameInput = (value: string) =>
  value.normalize('NFC').replace(NOT_A_NAME_CHAR, '').replace(/ {2,}/g, ' ').slice(0, USER_NAME_MAX_CHARS);

/** Nome que o núcleo aceita: com alguma letra e começando por uma. */
export const isValidUserName = (value: string) => /^\p{L}/u.test(value.trim());

/** Letra do avatar: a inicial do nome, em maiúscula. */
export const userInitial = (name: string) => name.trim().charAt(0).toLocaleUpperCase('pt-BR');

/** Cor fixa para quem não escolheu uma (autores dos comentários do YouTrack): a mesma pessoa sempre com a mesma cor. */
export function avatarColorOf(seed: string): string {
  let hash = 0;
  for (const char of seed) hash = (hash * 31 + char.codePointAt(0)!) >>> 0;
  return AVATAR_COLORS[hash % AVATAR_COLORS.length].value;
}
