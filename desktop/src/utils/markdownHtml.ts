import type { Html, Parent, Root, RootContent } from 'mdast';

/**
 * O pouco de HTML que os comentários do YouTrack e os relatos usam, desenhado com segurança: `<span style="color:...">` (só a
 * cor e a cor de fundo, com valores conferidos), `<details>`/`<summary>` recolhíveis, `<br>` e ênfases (`<b>`, `<strong>`,
 * `<i>`, `<em>`). Tags com outros atributos e qualquer outro HTML continuam sem ser interpretados (aparecem como texto).
 */

interface AllowedElement {
  tag: string;
  properties: Record<string, string | boolean>;
}

const SPAN_WITH_STYLE = /^<span\s+style\s*=\s*(["'])([^"'<>]*)\1\s*>$/i;
const PLAIN_OPENING = /^<(details|summary|b|strong|i|em)\s*>$/i;
const DETAILS_OPEN = /^<details\s+open\s*>$/i;
const CLOSING = /^<\/([a-z]+)\s*>$/i;
const LINE_BREAK = /^<br\s*\/?>$/i;
const TOKENS = /<[^>]*>|[^<]+/g;
const ALLOWED_TAGS = new Set(['span', 'details', 'summary', 'b', 'strong', 'i', 'em']);
const ALLOWED_STYLE_PROPERTIES = new Set(['color', 'background-color']);
/** Hexadecimal, rgb()/rgba(), hsl()/hsla() ou um nome de cor (ex.: red, aliceblue). */
const SAFE_COLOR = /^(#[0-9a-f]{3,8}|rgba?\([\d\s.,%]+\)|hsla?\([\d\s.,%deg]+\)|[a-z]+)$/i;
const ENTITIES: Record<string, string> = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'", '&nbsp;': ' ' };

/** Cores escuras escritas por nome; as demais usadas como fundo (lightcyan, mistyrose, gainsboro...) são claras. */
const DARK_COLOR_NAME =
  /^(black|navy|maroon|purple|indigo|teal|green|olive|brown|dark|dim|midnightblue|firebrick|crimson|red|blue|slate|gray|grey)/;
/** Texto de um fundo claro sem cor definida: escuro, como no YouTrack, para não sumir no tema escuro. */
const TEXT_ON_LIGHT_BACKGROUND = '#1f2328';
/** Nomes de cor quase brancos e quase pretos: os que somem num dos temas (ver `textTone`). */
const NEAR_WHITE_NAMES = new Set([
  'white',
  'aliceblue',
  'ghostwhite',
  'snow',
  'ivory',
  'azure',
  'honeydew',
  'mintcream',
  'lavenderblush',
  'seashell',
  'floralwhite',
  'oldlace',
  'linen',
  'whitesmoke',
  'lightyellow',
  'lightcyan',
  'cornsilk',
  'beige',
]);
const NEAR_BLACK_NAMES = new Set(['black', 'navy', 'midnightblue', 'darkslategray', 'darkslategrey']);
/** Luminância relativa (WCAG) acima da qual o texto é quase branco e abaixo da qual é quase preto. */
const NEAR_WHITE_LUMINANCE = 0.7;
const NEAR_BLACK_LUMINANCE = 0.03;

/** Tom de uma cor de texto que some num dos temas: quase branca no claro, quase preta nos escuros. */
export type TextTone = 'near-white' | 'near-black';

/** Canais RGB (0 a 255) de uma cor hexadecimal ou rgb()/rgba(); nulo para as demais. */
function rgbChannels(color: string): number[] | null {
  const hex = /^#([0-9a-f]{3,8})$/.exec(color)?.[1];
  if (hex) {
    const digits =
      hex.length <= 4 ? [...hex.slice(0, 3)].map((digit) => digit + digit) : [hex.slice(0, 2), hex.slice(2, 4), hex.slice(4, 6)];
    return digits.map((pair) => parseInt(pair, 16));
  }
  const rgb = /^rgba?\(([^)]*)\)$/.exec(color)?.[1];
  return rgb
    ? rgb
        .split(',')
        .slice(0, 3)
        .map((channel) => parseFloat(channel))
    : null;
}

/** Luminância relativa (WCAG 2) dos canais RGB de 0 a 255. */
function relativeLuminance([red, green, blue]: number[]): number {
  const linear = (channel: number) => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
}

/** Cor de texto quase branca ou quase preta (que some no fundo de um dos temas); nulo para as demais. */
export function textTone(color: string): TextTone | null {
  const channels = rgbChannels(color);
  if (!channels) {
    if (NEAR_WHITE_NAMES.has(color)) return 'near-white';
    return NEAR_BLACK_NAMES.has(color) ? 'near-black' : null;
  }
  const luminance = relativeLuminance(channels);
  if (luminance > NEAR_WHITE_LUMINANCE) return 'near-white';
  return luminance < NEAR_BLACK_LUMINANCE ? 'near-black' : null;
}

const isLightColor = (color: string) => {
  const channels = rgbChannels(color);
  if (!channels) return !DARK_COLOR_NAME.test(color);
  const [red, green, blue] = channels;
  return (0.299 * red + 0.587 * green + 0.114 * blue) / 255 > 0.6;
};

/**
 * O estilo seguro de um `<span style="...">`: só cor e cor de fundo válidas; nulo se não sobra nenhuma. Fundo claro sem
 * cor de texto ganha texto escuro. Sem fundo, uma cor de texto quase branca ou quase preta leva o tom, para o tema em que
 * ela some usar a cor de texto dele (`MarkdownContent.module.css`).
 */
function safeStyle(declarations: string): Record<string, string> | null {
  const allowed = new Map(
    declarations
      .split(';')
      .map((declaration) => declaration.split(':').map((part) => part.trim().toLowerCase()))
      .filter(([property, value]) => ALLOWED_STYLE_PROPERTIES.has(property) && value !== undefined && SAFE_COLOR.test(value))
      .map(([property, value]): [string, string] => [property, value]),
  );
  const background = allowed.get('background-color');
  if (background && !allowed.has('color') && isLightColor(background)) allowed.set('color', TEXT_ON_LIGHT_BACKGROUND);
  if (allowed.size === 0) return null;
  const properties: Record<string, string> = { style: [...allowed].map(([property, value]) => `${property}: ${value}`).join('; ') };
  const color = allowed.get('color');
  const tone = color && !background ? textTone(color) : null;
  if (tone) properties['data-text-tone'] = tone;
  return properties;
}

/** A tag de abertura aceita, com as propriedades que ela leva; nulo se não é uma delas. */
export function allowedOpening(token: string): AllowedElement | null {
  const tag = token.trim();
  const style = SPAN_WITH_STYLE.exec(tag)?.[2];
  if (style !== undefined) {
    const properties = safeStyle(style);
    return properties ? { tag: 'span', properties } : null;
  }
  if (DETAILS_OPEN.test(tag)) return { tag: 'details', properties: { open: true } };
  const plain = PLAIN_OPENING.exec(tag)?.[1];
  return plain ? { tag: plain.toLowerCase(), properties: {} } : null;
}

const closingTag = (token: string) => CLOSING.exec(token.trim())?.[1]?.toLowerCase() ?? null;
const isAllowedTag = (token: string) =>
  LINE_BREAK.test(token) || allowedOpening(token) !== null || ALLOWED_TAGS.has(closingTag(token) ?? '');
const decodeEntities = (text: string) => text.replace(/&(amp|lt|gt|quot|#39|nbsp);/g, (entity) => ENTITIES[entity] ?? entity);

const isHtml = (node: RootContent): node is Html => node.type === 'html';

/**
 * Um trecho de HTML com várias tags (ex.: um bloco `<details><summary>...</summary>`) vira uma sequência de tags e textos,
 * para os pares se acharem entre irmãos; o `<br>` vira quebra de linha. Trecho com alguma tag não aceita fica inteiro.
 */
function expandHtml(node: Html): RootContent[] {
  const tokens = node.value.match(TOKENS) ?? [];
  const tags = tokens.filter((token) => token.startsWith('<'));
  if (tags.length === 0 || !tags.every(isAllowedTag)) return [node];
  return tokens.map((token): RootContent => {
    if (LINE_BREAK.test(token)) return { type: 'break' };
    if (token.startsWith('<')) return { type: 'html', value: token };
    return { type: 'text', value: decodeEntities(token) };
  });
}

/** Posição da tag que fecha a abertura em `start` (contando as aninhadas da mesma tag); -1 se não fecha entre os irmãos. */
function closingIndex(children: RootContent[], start: number, tag: string): number {
  let depth = 1;
  for (let index = start + 1; index < children.length; index += 1) {
    const node = children[index];
    if (!isHtml(node)) continue;
    if (allowedOpening(node.value)?.tag === tag) depth += 1;
    if (closingTag(node.value) === tag) depth -= 1;
    if (depth === 0) return index;
  }
  return -1;
}

function renderAllowedHtml(parent: Parent): void {
  const children = (parent.children as RootContent[]).flatMap((node) => (isHtml(node) ? expandHtml(node) : [node]));
  const result: RootContent[] = [];
  for (let index = 0; index < children.length; index += 1) {
    const node = children[index];
    const opening = isHtml(node) ? allowedOpening(node.value) : null;
    const end = opening ? closingIndex(children, index, opening.tag) : -1;
    if (opening && end > index) {
      // Um nó próprio que o remark-rehype desenha como a tag, com o conteúdo de dentro como filhos.
      const element = {
        type: 'allowedHtml',
        data: { hName: opening.tag, hProperties: opening.properties },
        children: children.slice(index + 1, end),
      };
      result.push(element as unknown as RootContent);
      index = end;
    } else {
      result.push(node);
    }
  }
  parent.children = result as Parent['children'];
  for (const child of result) if ('children' in child) renderAllowedHtml(child as Parent);
}

/** Plugin do remark que desenha o HTML aceito; o restante fica como estava. */
export function remarkAllowedHtml() {
  return (tree: Root) => renderAllowedHtml(tree);
}
