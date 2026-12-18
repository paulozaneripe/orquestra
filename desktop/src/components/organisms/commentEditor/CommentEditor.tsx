import { ActionIcon, Button, Group, Menu, Popover, SegmentedControl, Textarea, TextInput, Tooltip, UnstyledButton } from '@mantine/core';
import {
  IconBlockquote,
  IconBold,
  IconChevronDown,
  IconCode,
  IconItalic,
  IconLink,
  IconList,
  IconListCheck,
  IconListNumbers,
  IconSourceCode,
  IconStrikethrough,
} from '@tabler/icons-react';
import { Markdown } from '@tiptap/markdown';
import { EditorContent, useEditor, useEditorState, type Editor } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import { TaskItem, TaskList } from '@tiptap/extension-list';
import { Placeholder } from '@tiptap/extensions';
import type { SuggestionProps } from '@tiptap/suggestion';
import { useRef, useState, type KeyboardEvent, type ReactNode } from 'react';

import { coreClient } from '../../../core/coreClient';
import type { IssueUser } from '../../../core/types';
import { useMessages } from '../../../i18n';
import { notifyError } from '../../../utils/notify';
import markdownClasses from '../../molecules/MarkdownContent.module.css';
import classes from './CommentEditor.module.css';
import { ColoredText, YoutrackMention } from './commentEditorExtensions';
import { handleMentionKey, MentionList, type MentionSuggestions } from './MentionList';

type EditorMode = 'visual' | 'markdown';

/** `@login` sendo digitado logo antes do cursor (no começo ou depois de um espaço), no modo Markdown. */
const MENTION_BEFORE_CURSOR = /(?:^|\s)@([\w.-]*)$/;
/** Distância entre o @ (ou o campo) e a lista de sugestões. */
const MENTION_GAP = 4;

/** Usuários do YouTrack para a menção; sem resposta, a lista fica vazia em vez de travar a digitação. */
const searchUsers = (query: string) => coreClient.searchTaskUsers(query).catch((): IssueUser[] => []);

interface CommentEditorProps {
  /** Texto ao abrir: o do comentário, ao editar; vazio, ao comentar. */
  initialValue?: string;
  placeholder: string;
  submitLabel: string;
  /** Envia o Markdown; o erro vai para quem chamou (fica no editor, com o aviso). */
  onSubmit: (markdown: string) => Promise<void>;
  onCancel?: () => void;
  /** Mensagem do aviso quando o envio falha. */
  submitError: string;
  autoFocus?: boolean;
  testId: string;
}

/**
 * Editor de comentário do YouTrack com os dois modos do próprio YouTrack: Visual (o texto já formatado, com a barra de
 * formatação) e Markdown (o texto cru). Nos dois, `@` sugere usuários do YouTrack para mencionar. Ctrl+Enter envia.
 */
export function CommentEditor({
  initialValue = '',
  placeholder,
  submitLabel,
  onSubmit,
  onCancel,
  submitError,
  autoFocus,
  testId,
}: CommentEditorProps) {
  const m = useMessages().panels.task.editor;
  const [mode, setMode] = useState<EditorMode>('visual');
  const [markdown, setMarkdown] = useState(initialValue);
  // O texto inicial como o editor o escreve (ex.: `*` vira `-`): abrir e trocar de modo sem mexer não conta como mudança.
  const [normalizedInitial, setNormalizedInitial] = useState(initialValue.trim());
  const [isSending, setIsSending] = useState(false);
  const [mention, setMention] = useState<MentionSuggestions | null>(null);
  const mentionRef = useRef(mention);
  mentionRef.current = mention;
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const submitRef = useRef<() => void>(() => undefined);

  const setMentionIndex = (index: number) => setMention((current) => current && { ...current, index });
  const closeMention = () => setMention(null);
  const mentionKey = (key: string) => {
    const current = mentionRef.current;
    return current ? handleMentionKey(key, current, setMentionIndex, closeMention) : false;
  };

  const editor = useEditor({
    extensions: [
      StarterKit.configure({ link: { openOnClick: false, autolink: true }, underline: false }),
      TaskList,
      TaskItem.configure({ nested: true }),
      ColoredText,
      Markdown,
      Placeholder.configure({ placeholder }),
      YoutrackMention.configure({
        HTMLAttributes: { class: classes.mention },
        renderText: ({ node }) => `@${node.attrs.id}`,
        suggestion: {
          char: '@',
          items: ({ query }) => searchUsers(query),
          render: () => {
            const open = (props: SuggestionProps<IssueUser>) => {
              const rect = props.clientRect?.();
              setMention({
                users: props.items,
                index: 0,
                anchor: { left: rect?.left ?? 0, top: (rect?.bottom ?? 0) + MENTION_GAP },
                select: (user) => props.command({ id: user.login, label: user.name }),
              });
            };
            return { onStart: open, onUpdate: open, onKeyDown: ({ event }) => mentionKey(event.key), onExit: closeMention };
          },
        },
      }),
    ],
    content: initialValue,
    contentType: 'markdown',
    autofocus: autoFocus ? 'end' : false,
    editorProps: {
      attributes: { class: `${markdownClasses.markdown} ${classes.prose}`, 'data-testid': `${testId}-visual` },
      handleKeyDown: (_view, event) => {
        if (event.key !== 'Enter' || !(event.ctrlKey || event.metaKey)) return false;
        submitRef.current();
        return true;
      },
    },
    onCreate: ({ editor: current }) => setNormalizedInitial(current.getMarkdown().trim()),
    onUpdate: ({ editor: current }) => setMarkdown(current.getMarkdown()),
  });

  const trimmed = markdown.trim();
  const isUnchanged = trimmed === initialValue.trim() || trimmed === normalizedInitial;
  const canSubmit = trimmed.length > 0 && !isUnchanged && !isSending;

  const submit = async () => {
    if (!canSubmit) return;
    setIsSending(true);
    try {
      await onSubmit(trimmed);
      // Comentário novo: o editor esvazia para o próximo; a edição fecha pelo pai.
      if (!initialValue) {
        editor?.commands.clearContent();
        setMarkdown('');
      }
    } catch (error) {
      notifyError(submitError, error);
    } finally {
      setIsSending(false);
    }
  };
  submitRef.current = () => void submit();

  const changeMode = (next: EditorMode) => {
    closeMention();
    if (next === 'visual') editor?.commands.setContent(markdown, { contentType: 'markdown' });
    setMode(next);
  };

  // Markdown: o @ antes do cursor abre a lista; escolher troca o `@parcial` pelo `@login `.
  const suggestInTextarea = async (text: string, cursor: number) => {
    const query = MENTION_BEFORE_CURSOR.exec(text.slice(0, cursor))?.[1];
    if (query === undefined) return closeMention();
    const users = await searchUsers(query);
    const textarea = textareaRef.current;
    if (!textarea || textarea.value.slice(0, textarea.selectionStart) !== text.slice(0, cursor)) return;
    const rect = textarea.getBoundingClientRect();
    setMention({
      users,
      index: 0,
      anchor: { left: rect.left, top: rect.bottom + MENTION_GAP },
      select: (user) => {
        const start = cursor - query.length - 1;
        const next = `${text.slice(0, start)}@${user.login} ${text.slice(cursor)}`;
        setMarkdown(next);
        closeMention();
        const caret = start + user.login.length + 2;
        requestAnimationFrame(() => textarea.setSelectionRange(caret, caret));
      },
    });
  };

  const textareaKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (mentionKey(event.key)) return event.preventDefault();
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void submit();
    }
  };

  return (
    <div className={classes.editor} data-testid={testId}>
      <Group className={classes.toolbar} gap={2} wrap="nowrap">
        {mode === 'visual' && editor ? <Toolbar editor={editor} /> : <div className={classes.toolbarSpacer} />}
        <SegmentedControl
          size="xs"
          value={mode}
          onChange={(value) => changeMode(value as EditorMode)}
          data={[
            { value: 'visual', label: m.visual },
            { value: 'markdown', label: m.markdown },
          ]}
          className={classes.modes}
          data-testid={`${testId}-mode`}
        />
      </Group>
      {mode === 'visual' ? (
        <EditorContent editor={editor} className={classes.content} />
      ) : (
        <Textarea
          ref={textareaRef}
          value={markdown}
          onChange={(event) => {
            setMarkdown(event.currentTarget.value);
            void suggestInTextarea(event.currentTarget.value, event.currentTarget.selectionStart);
          }}
          onKeyDown={textareaKeyDown}
          onBlur={closeMention}
          placeholder={placeholder}
          autosize
          minRows={4}
          maxRows={20}
          variant="unstyled"
          autoFocus
          classNames={{ input: classes.markdownInput }}
          data-testid={`${testId}-markdown`}
        />
      )}
      <Group className={classes.footer} justify="flex-end" gap="xs">
        {onCancel && (
          <Button variant="default" size="xs" onClick={onCancel} disabled={isSending} data-testid={`${testId}-cancel`}>
            {m.cancel}
          </Button>
        )}
        <Tooltip label={m.sendShortcut} openDelay={500}>
          <Button size="xs" onClick={() => void submit()} disabled={!canSubmit} loading={isSending} data-testid={`${testId}-submit`}>
            {submitLabel}
          </Button>
        </Tooltip>
      </Group>
      {mention && <MentionList suggestions={mention} />}
    </div>
  );
}

const HEADING_LEVELS = [1, 2, 3] as const;

/** Barra do modo Visual, como a do YouTrack: tipo do bloco, ênfases, citação, código, link e listas. */
function Toolbar({ editor }: { editor: Editor }) {
  const m = useMessages().panels.task.editor;
  const state = useEditorState({
    editor,
    selector: ({ editor: current }) => ({
      heading: HEADING_LEVELS.find((level) => current.isActive('heading', { level })) ?? null,
      bold: current.isActive('bold'),
      italic: current.isActive('italic'),
      strike: current.isActive('strike'),
      blockquote: current.isActive('blockquote'),
      code: current.isActive('code'),
      link: current.isActive('link'),
      bulletList: current.isActive('bulletList'),
      orderedList: current.isActive('orderedList'),
      taskList: current.isActive('taskList'),
      codeBlock: current.isActive('codeBlock'),
    }),
  });
  const chain = () => editor.chain().focus();
  return (
    <>
      <Menu position="bottom-start" withinPortal shadow="md">
        <Menu.Target>
          <UnstyledButton className={classes.blockType} data-testid="comment-editor-block-type">
            {state.heading ? m.heading(state.heading) : m.normalText}
            <IconChevronDown size={12} />
          </UnstyledButton>
        </Menu.Target>
        <Menu.Dropdown>
          <Menu.Item onClick={() => chain().setParagraph().run()}>{m.normalText}</Menu.Item>
          {HEADING_LEVELS.map((level) => (
            <Menu.Item key={level} onClick={() => chain().toggleHeading({ level }).run()}>
              {m.heading(level)}
            </Menu.Item>
          ))}
        </Menu.Dropdown>
      </Menu>
      <span className={classes.separator} />
      <ToolButton label={m.bold} isActive={state.bold} onClick={() => chain().toggleBold().run()}>
        <IconBold size={16} />
      </ToolButton>
      <ToolButton label={m.italic} isActive={state.italic} onClick={() => chain().toggleItalic().run()}>
        <IconItalic size={16} />
      </ToolButton>
      <ToolButton label={m.strike} isActive={state.strike} onClick={() => chain().toggleStrike().run()}>
        <IconStrikethrough size={16} />
      </ToolButton>
      <span className={classes.separator} />
      <ToolButton label={m.quote} isActive={state.blockquote} onClick={() => chain().toggleBlockquote().run()}>
        <IconBlockquote size={16} />
      </ToolButton>
      <ToolButton label={m.code} isActive={state.code} onClick={() => chain().toggleCode().run()}>
        <IconCode size={16} />
      </ToolButton>
      <LinkButton editor={editor} isActive={state.link} />
      <span className={classes.separator} />
      <ToolButton label={m.bulletList} isActive={state.bulletList} onClick={() => chain().toggleBulletList().run()}>
        <IconList size={16} />
      </ToolButton>
      <ToolButton label={m.orderedList} isActive={state.orderedList} onClick={() => chain().toggleOrderedList().run()}>
        <IconListNumbers size={16} />
      </ToolButton>
      <ToolButton label={m.taskList} isActive={state.taskList} onClick={() => chain().toggleTaskList().run()}>
        <IconListCheck size={16} />
      </ToolButton>
      <ToolButton label={m.codeBlock} isActive={state.codeBlock} onClick={() => chain().toggleCodeBlock().run()}>
        <IconSourceCode size={16} />
      </ToolButton>
    </>
  );
}

interface ToolButtonProps {
  label: string;
  isActive: boolean;
  onClick: () => void;
  children: ReactNode;
}

function ToolButton({ label, isActive, onClick, children }: ToolButtonProps) {
  return (
    <Tooltip label={label} openDelay={400}>
      <ActionIcon
        variant={isActive ? 'light' : 'subtle'}
        color={isActive ? undefined : 'gray'}
        size="sm"
        onClick={onClick}
        aria-label={label}
        aria-pressed={isActive}
      >
        {children}
      </ActionIcon>
    </Tooltip>
  );
}

/** Link: sem link na seleção, pede o endereço; com link, o botão o remove. */
function LinkButton({ editor, isActive }: { editor: Editor; isActive: boolean }) {
  const m = useMessages().panels.task.editor;
  const [isOpen, setIsOpen] = useState(false);
  const [url, setUrl] = useState('');
  const apply = () => {
    const href = url.trim();
    if (href) editor.chain().focus().extendMarkRange('link').setLink({ href }).run();
    setIsOpen(false);
    setUrl('');
  };
  if (isActive)
    return (
      <ToolButton label={m.removeLink} isActive onClick={() => editor.chain().focus().extendMarkRange('link').unsetLink().run()}>
        <IconLink size={16} />
      </ToolButton>
    );
  return (
    <Popover opened={isOpen} onChange={setIsOpen} position="bottom" withArrow trapFocus shadow="md">
      <Popover.Target>
        <div>
          <ToolButton label={m.link} isActive={false} onClick={() => setIsOpen((open) => !open)}>
            <IconLink size={16} />
          </ToolButton>
        </div>
      </Popover.Target>
      <Popover.Dropdown>
        <Group gap="xs" wrap="nowrap">
          <TextInput
            size="xs"
            value={url}
            onChange={(event) => setUrl(event.currentTarget.value)}
            onKeyDown={(event) => event.key === 'Enter' && apply()}
            placeholder={m.linkPlaceholder}
            w={260}
          />
          <Button size="xs" onClick={apply} disabled={!url.trim()}>
            {m.linkApply}
          </Button>
        </Group>
      </Popover.Dropdown>
    </Popover>
  );
}
