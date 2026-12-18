/**
 * Localizar na página (Ctrl+F): acha o texto na área em uso (a janela modal aberta por cima ou, sem ela, a área principal),
 * destaca todas as ocorrências e a atual com a API de destaques do Chromium (sem mexer no DOM) e rola até a atual. Ignora
 * maiúsculas e acentos, como o Chrome. Campos de texto (ex.: o editor do AGENTS.md) ganham um espelho transparente por cima,
 * alinhado ao campo, onde os destaques aparecem.
 */

/** Nomes dos destaques no CSS (`::highlight(...)` no global.css). */
const ALL_HIGHLIGHT = 'orquestra-find';
const CURRENT_HIGHLIGHT = 'orquestra-find-current';

/** O que a busca não lê: conteúdo inerte (ex.: o chat atrás de outra aba), a própria barra e os espelhos dos campos. */
const SKIPPED = '[inert], [data-find-ignore], script, style, noscript, textarea, [aria-hidden="true"]';
const FIND_IGNORE_ATTRIBUTE = 'data-find-ignore';

/** Espera depois de uma mudança na página (mensagens chegando, outra página carregada) antes de procurar de novo. */
const REFRESH_DELAY_MS = 150;

export interface FindState {
  /** Posição da ocorrência atual, a partir de 1; 0 sem ocorrências. */
  current: number;
  total: number;
}

/** Letra sem acento e em minúsculas, para comparar como o Chrome. */
const fold = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** Área da busca: a janela modal mais recente aberta ou a área principal do app. */
export function findScope(): HTMLElement {
  const dialogs = [...document.querySelectorAll<HTMLElement>('[role="dialog"][aria-modal="true"]')].filter(
    (dialog) => dialog.getClientRects().length > 0,
  );
  return dialogs.at(-1) ?? document.querySelector<HTMLElement>('main') ?? document.body;
}

/** Texto dobrado (sem acento, minúsculas) e, para cada caractere dele, de onde veio no texto original. */
interface FoldedText {
  text: string;
  origins: ({ node: Text; start: number; end: number } | null)[];
}

function appendFolded(folded: FoldedText, node: Text, value: string) {
  let offset = 0;
  for (const character of value) {
    const start = offset;
    offset += character.length;
    for (const piece of fold(character)) {
      folded.text += piece;
      folded.origins.push({ node, start, end: offset });
    }
  }
}

/** Ocorrências da busca no texto dobrado, como intervalos do DOM. */
function rangesIn(folded: FoldedText, needle: string): Range[] {
  const ranges: Range[] = [];
  let index = folded.text.indexOf(needle);
  while (index >= 0) {
    const first = folded.origins[index];
    const last = folded.origins[index + needle.length - 1];
    if (first && last) {
      const range = document.createRange();
      range.setStart(first.node, first.start);
      range.setEnd(last.node, last.end);
      ranges.push(range);
    }
    index = folded.text.indexOf(needle, index + needle.length);
  }
  return ranges;
}

/** Elemento desenhado na tela (fora de `display: none` e de `visibility: hidden`). */
function isRendered(element: Element, cache: WeakMap<Element, boolean>): boolean {
  const known = cache.get(element);
  if (known !== undefined) return known;
  const rendered = element.getClientRects().length > 0 && getComputedStyle(element).visibility !== 'hidden';
  cache.set(element, rendered);
  return rendered;
}

/** Bloco que contém o elemento: o texto de blocos diferentes não se junta numa ocorrência só. */
function blockOf(element: Element, cache: WeakMap<Element, Element>): Element {
  const known = cache.get(element);
  if (known) return known;
  let block: Element = element;
  while (block.parentElement && getComputedStyle(block).display.startsWith('inline')) block = block.parentElement;
  cache.set(element, block);
  return block;
}

/** Ocorrências no texto da área, emendando os pedaços de um mesmo bloco (ex.: "função **soma**"). */
function textRanges(scope: HTMLElement, needle: string): Range[] {
  const rendered = new WeakMap<Element, boolean>();
  const blocks = new WeakMap<Element, Element>();
  const walker = document.createTreeWalker(scope, NodeFilter.SHOW_TEXT, {
    acceptNode: (node) => {
      const parent = node.parentElement;
      if (!parent || !node.nodeValue?.trim() || parent.closest(SKIPPED) || !isRendered(parent, rendered)) return NodeFilter.FILTER_REJECT;
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  const folded: FoldedText = { text: '', origins: [] };
  let previousBlock: Element | null = null;
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    const block = blockOf(node.parentElement!, blocks);
    if (previousBlock && block !== previousBlock) {
      folded.text += '\n';
      folded.origins.push(null);
    }
    previousBlock = block;
    appendFolded(folded, node, node.nodeValue ?? '');
  }
  return rangesIn(folded, needle);
}

/** Estilos que o espelho copia do campo, para o texto quebrar nas mesmas linhas. */
const MIRRORED_STYLES = [
  'fontFamily',
  'fontSize',
  'fontWeight',
  'fontStyle',
  'lineHeight',
  'letterSpacing',
  'wordSpacing',
  'textTransform',
  'textIndent',
  'tabSize',
  'wordBreak',
  'paddingTop',
  'paddingLeft',
  'paddingBottom',
  'borderTopWidth',
  'borderRightWidth',
  'borderBottomWidth',
  'borderLeftWidth',
] as const;

/**
 * Cópia transparente do texto de um campo, por cima dele e na mesma rolagem: os destaques pintam o fundo e o texto da
 * ocorrência exatamente sobre as letras do campo. Sai quando a busca fecha.
 */
class TextareaMirror {
  readonly element = document.createElement('div');
  readonly text = document.createTextNode('');
  private readonly parent: HTMLElement;
  private readonly restoredPosition: string | null;
  private readonly resizeObserver = new ResizeObserver(() => this.layout());

  constructor(readonly textarea: HTMLTextAreaElement) {
    this.parent = textarea.parentElement!;
    this.restoredPosition = getComputedStyle(this.parent).position === 'static' ? this.parent.style.position : null;
    if (this.restoredPosition !== null) this.parent.style.position = 'relative';
    this.element.setAttribute(FIND_IGNORE_ATTRIBUTE, '');
    this.element.setAttribute('aria-hidden', 'true');
    this.element.append(this.text);
    Object.assign(this.element.style, {
      position: 'absolute',
      boxSizing: 'border-box',
      overflow: 'hidden',
      whiteSpace: 'pre-wrap',
      overflowWrap: 'break-word',
      color: 'transparent',
      background: 'transparent',
      borderStyle: 'solid',
      borderColor: 'transparent',
      pointerEvents: 'none',
      zIndex: '1',
    });
    this.parent.append(this.element);
    textarea.addEventListener('scroll', this.syncScroll);
    this.resizeObserver.observe(textarea);
    this.layout();
  }

  /** Texto atual do campo (o espelho acompanha o que é digitado). */
  update() {
    if (this.text.data !== this.textarea.value) this.text.data = this.textarea.value;
    this.syncScroll();
  }

  private layout() {
    const style = getComputedStyle(this.textarea);
    for (const property of MIRRORED_STYLES) this.element.style[property] = style[property];
    // A barra de rolagem do campo ocupa largura: o espelho a compensa na margem direita.
    const borders = parseFloat(style.borderLeftWidth) + parseFloat(style.borderRightWidth);
    const scrollbar = this.textarea.offsetWidth - this.textarea.clientWidth - borders;
    this.element.style.paddingRight = `${parseFloat(style.paddingRight) + scrollbar}px`;
    Object.assign(this.element.style, {
      left: `${this.textarea.offsetLeft}px`,
      top: `${this.textarea.offsetTop}px`,
      width: `${this.textarea.offsetWidth}px`,
      height: `${this.textarea.offsetHeight}px`,
    });
    this.syncScroll();
  }

  readonly syncScroll = () => {
    this.element.scrollTop = this.textarea.scrollTop;
    this.element.scrollLeft = this.textarea.scrollLeft;
  };

  dispose() {
    this.textarea.removeEventListener('scroll', this.syncScroll);
    this.resizeObserver.disconnect();
    this.element.remove();
    if (this.restoredPosition !== null) this.parent.style.position = this.restoredPosition;
  }
}

/** Rola cada área rolável, do elemento para fora, até o intervalo ficar no meio dela (só se estiver fora de vista). */
function scrollIntoView(range: Range, from: Element | null) {
  for (let element = from; element; element = element.parentElement) {
    const style = getComputedStyle(element);
    const scrollsY = /(auto|scroll)/.test(style.overflowY) && element.scrollHeight > element.clientHeight;
    const scrollsX = /(auto|scroll)/.test(style.overflowX) && element.scrollWidth > element.clientWidth;
    if (!scrollsY && !scrollsX) continue;
    const target = range.getBoundingClientRect();
    const box = element.getBoundingClientRect();
    if (scrollsY && (target.top < box.top || target.bottom > box.bottom)) {
      element.scrollTop += target.top - box.top - (box.height - target.height) / 2;
    }
    if (scrollsX && (target.left < box.left || target.right > box.right)) {
      element.scrollLeft += target.left - box.left - (box.width - target.width) / 2;
    }
  }
}

/** Ocorrência dentro de um campo: rola o campo (e o espelho junto) e depois o que estiver em volta dele. */
function scrollMirrorIntoView(range: Range, mirror: TextareaMirror) {
  const target = range.getBoundingClientRect();
  const box = mirror.textarea.getBoundingClientRect();
  if (target.top < box.top || target.bottom > box.bottom) {
    mirror.textarea.scrollTop += target.top - box.top - (box.height - target.height) / 2;
    mirror.syncScroll();
  }
  scrollIntoView(range, mirror.textarea.parentElement);
}

/** Busca aberta: procura de novo quando a página muda e mantém os destaques até `dispose`. */
export class FindSession {
  private query = '';
  private ranges: Range[] = [];
  private current = -1;
  private scope: HTMLElement | null = null;
  private readonly mirrors = new Map<HTMLTextAreaElement, TextareaMirror>();
  private timer: number | undefined;
  private readonly observer = new MutationObserver((records) => {
    if (records.some((record) => !isOwnMutation(record))) this.scheduleRefresh();
  });

  constructor(private readonly onChange: (state: FindState) => void) {
    this.observer.observe(document.body, { childList: true, subtree: true, characterData: true });
    document.addEventListener('input', this.handleInput, true);
  }

  /** Área em uso agora (para a barra se posicionar). */
  get area(): HTMLElement {
    return this.scope ?? findScope();
  }

  /** Texto novo: procura de novo e vai à primeira ocorrência a partir do que está na tela. */
  search(query: string) {
    this.query = fold(query);
    this.refresh();
    this.current = this.firstVisible();
    this.paint();
    this.reveal();
  }

  next() {
    this.step(1);
  }

  previous() {
    this.step(-1);
  }

  dispose() {
    window.clearTimeout(this.timer);
    this.observer.disconnect();
    document.removeEventListener('input', this.handleInput, true);
    for (const mirror of this.mirrors.values()) mirror.dispose();
    this.mirrors.clear();
    CSS.highlights.delete(ALL_HIGHLIGHT);
    CSS.highlights.delete(CURRENT_HIGHLIGHT);
  }

  private readonly handleInput = (event: Event) => {
    if (event.target instanceof HTMLTextAreaElement && !event.target.closest(`[${FIND_IGNORE_ATTRIBUTE}]`)) this.scheduleRefresh();
  };

  private scheduleRefresh() {
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      this.refresh();
      this.paint();
    }, REFRESH_DELAY_MS);
  }

  private step(offset: 1 | -1) {
    if (this.ranges.length === 0) return;
    this.current = (this.current + offset + this.ranges.length) % this.ranges.length;
    this.paint();
    this.reveal();
  }

  /** Lê a área de novo; a ocorrência atual continua na mesma posição (ou na última, se a lista encolheu). */
  private refresh() {
    const scope = findScope();
    if (scope !== this.scope) {
      this.scope = scope;
      this.current = -1;
    }
    const textareas = this.query ? this.visibleTextareas(scope) : [];
    for (const [textarea, mirror] of this.mirrors) {
      if (!textareas.includes(textarea)) {
        mirror.dispose();
        this.mirrors.delete(textarea);
      }
    }
    if (!this.query) {
      this.ranges = [];
      return;
    }
    const fieldRanges = textareas.flatMap((textarea) => {
      const mirror = this.mirrors.get(textarea) ?? new TextareaMirror(textarea);
      this.mirrors.set(textarea, mirror);
      mirror.update();
      const folded: FoldedText = { text: '', origins: [] };
      appendFolded(folded, mirror.text, mirror.text.data);
      return rangesIn(folded, this.query);
    });
    this.ranges = [...textRanges(scope, this.query), ...fieldRanges].sort((a, b) => a.compareBoundaryPoints(Range.START_TO_START, b));
    if (this.current >= this.ranges.length) this.current = this.ranges.length - 1;
    if (this.current < 0 && this.ranges.length > 0) this.current = 0;
  }

  private visibleTextareas(scope: HTMLElement): HTMLTextAreaElement[] {
    const rendered = new WeakMap<Element, boolean>();
    return [...scope.querySelectorAll('textarea')].filter(
      (textarea) =>
        textarea.value && textarea.parentElement && !textarea.closest('[inert], [data-find-ignore]') && isRendered(textarea, rendered),
    );
  }

  /** Primeira ocorrência na tela ou abaixo dela, como o Chrome; sem nenhuma, a primeira da página. */
  private firstVisible(): number {
    if (this.ranges.length === 0) return -1;
    const index = this.ranges.findIndex((range) => range.getBoundingClientRect().bottom >= 0);
    return Math.max(index, 0);
  }

  private paint() {
    CSS.highlights.set(ALL_HIGHLIGHT, new Highlight(...this.ranges));
    const current = this.ranges[this.current];
    const highlight = current ? new Highlight(current) : new Highlight();
    highlight.priority = 1;
    CSS.highlights.set(CURRENT_HIGHLIGHT, highlight);
    this.onChange({ current: current ? this.current + 1 : 0, total: this.ranges.length });
  }

  private reveal() {
    const range = this.ranges[this.current];
    if (!range) return;
    const mirror = [...this.mirrors.values()].find((candidate) => candidate.text === range.startContainer);
    if (mirror) scrollMirrorIntoView(range, mirror);
    else scrollIntoView(range, range.startContainer.parentElement);
  }
}

/** Mudança feita pela própria busca (a barra, os espelhos): não pede outra leitura. */
function isOwnMutation(record: MutationRecord): boolean {
  const isOwn = (node: Node) => {
    const element = node instanceof Element ? node : node.parentElement;
    return Boolean(element?.closest(`[${FIND_IGNORE_ATTRIBUTE}]`));
  };
  if (record.type === 'characterData') return isOwn(record.target);
  const changed = [...record.addedNodes, ...record.removedNodes];
  return (
    isOwn(record.target) ||
    (changed.length > 0 && changed.every((node) => node instanceof Element && node.hasAttribute(FIND_IGNORE_ATTRIBUTE)))
  );
}

export const FIND_IGNORE = { [FIND_IGNORE_ATTRIBUTE]: '' };
