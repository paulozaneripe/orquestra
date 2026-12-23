import { ActionIcon, Box, Group, Menu, Textarea, Tooltip } from '@mantine/core';
import { IconArrowUp, IconPaperclip, IconPlayerStopFilled, IconPlus } from '@tabler/icons-react';
import { useEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from 'react';

import { mentionSuggestions, splitMentions, typedMention } from '../../config/mentions';
import type { AgentProfile } from '../../core/types';
import type { DraftAttachment } from '../../hooks/useAttachmentDraft';
import { useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { useFindStore } from '../../stores/useFindStore';
import { MentionedText } from '../atoms/MentionedText';
import { AttachmentChip } from '../molecules/AttachmentChip';
import { ChatContextChip } from '../molecules/ChatContextChip';
import { MentionSuggestions } from '../molecules/MentionSuggestions';
import { readCopiedMessage } from '../../utils/messageClipboard';
import classes from './Composer.module.css';

interface ComposerProps {
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  onStop: () => void;
  onCancelRouting?: () => void;
  isStreaming: boolean;
  /** Parar já foi pedido e a resposta ainda está terminando: o botão mostra isso e não aceita outro clique. */
  isStopping?: boolean;
  autoFocus?: boolean;
  attachments: DraftAttachment[];
  /** Algum anexo subindo ou recusado: o envio espera. */
  isAttachmentBlocked: boolean;
  onAddFiles: (files: File[]) => void;
  onRemoveAttachment: (localId: string) => void;
  /** Motivo de a conversa estar travada (ex.: agente da fila sem LLM): a entrada fica desabilitada e mostra o motivo. */
  lockedReason?: string | null;
  /** Texto de apoio no lugar do padrão (ex.: plano esperando aprovação). */
  placeholder?: string;
  /** Agentes que o `@` sugere (os que podem atender agora); vazio: sem sugestões. */
  mentionables?: AgentProfile[];
}

/** Compositor de mensagens: Enter envia (durante a resposta, põe na fila), Shift+Enter quebra linha. Arquivos entram pelo menu, colando ou arrastando. */
export function Composer({
  value,
  onChange,
  onSubmit,
  onStop,
  onCancelRouting,
  isStreaming,
  isStopping = false,
  autoFocus,
  attachments,
  isAttachmentBlocked,
  onAddFiles,
  onRemoveAttachment,
  lockedReason = null,
  placeholder,
  mentionables = [],
}: ComposerProps) {
  const m = useMessages();
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const isCoreOnline = useCoreStore((s) => s.status === 'online');
  const isLocked = lockedReason !== null;
  const canWrite = isCoreOnline && !isLocked;

  const hasContent = value.trim().length > 0 || attachments.length > 0;
  // Durante a resposta, enviar põe a mensagem na fila (sai quando a resposta terminar).
  const canSubmit = canWrite && hasContent && !isAttachmentBlocked && !onCancelRouting;
  const stopLabel = onCancelRouting
    ? m.runs.autoRouting.cancelChoice
    : isStopping
      ? m.chat.composer.stopping
      : m.chat.composer.stopResponse;
  const sendLabel = isStreaming ? m.chat.composer.queueMessage : m.chat.composer.sendMessage;

  // `@` no fim do texto: a lista dos agentes que combinam com o que foi digitado. Esc fecha até o texto mudar.
  const [dismissedMention, setDismissedMention] = useState<string | null>(null);
  const [activeMention, setActiveMention] = useState(0);
  const mention = mentionables.length > 0 ? typedMention(value) : null;
  const suggestions = mention && value !== dismissedMention ? mentionSuggestions(mention.query, mentionables) : [];
  const highlighted = Math.min(activeMention, Math.max(suggestions.length - 1, 0));
  // Um campo de texto só tem uma cor: com um `@Nome` nele, o texto colorido é desenhado por cima, e o do campo fica invisível.
  const agents = useCoreStore((s) => s.agents);
  const hasMention = splitMentions(value, agents).some((part) => part.agent);
  const mirrorRef = useRef<HTMLDivElement>(null);
  const alignMirror = () => {
    const [textarea, mirror] = [textareaRef.current, mirrorRef.current];
    if (!textarea || !mirror) return;
    // Por dentro da borda do campo e sem a barra de rolagem: as linhas quebram nos mesmos lugares.
    mirror.style.width = `${textarea.clientWidth}px`;
    mirror.style.transform = `translate(${textarea.clientLeft}px, ${textarea.clientTop - textarea.scrollTop}px)`;
  };
  // A altura do campo se ajusta depois do texto (e a largura, com a janela): o desenho acompanha.
  useEffect(() => {
    const textarea = textareaRef.current;
    if (!hasMention || !textarea) return undefined;
    alignMirror();
    const observer = new ResizeObserver(alignMirror);
    observer.observe(textarea);
    return () => observer.disconnect();
  }, [hasMention, value]);
  const pickMention = (agent: AgentProfile) => {
    if (!mention) return;
    onChange(`${value.slice(0, mention.start)}@${agent.name} `);
    setActiveMention(0);
    textareaRef.current?.focus();
  };

  // Com a busca (Ctrl+F) aberta, o foco fica nela: a conversa liberando o campo não o rouba.
  useEffect(() => {
    if (autoFocus && !isLocked && !useFindStore.getState().isOpen) textareaRef.current?.focus();
  }, [autoFocus, isLocked]);

  const handleMentionKey = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) setActiveMention((highlighted + step + suggestions.length) % suggestions.length);
    else if (event.key === 'Enter' || event.key === 'Tab') pickMention(suggestions[highlighted]);
    else if (event.key === 'Escape') setDismissedMention(value);
    else return false;
    event.preventDefault();
    return true;
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (suggestions.length > 0 && !event.nativeEvent.isComposing && handleMentionKey(event)) return;
    const isPlainEnter = event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing;
    if (!isPlainEnter) return;
    event.preventDefault();
    if (canSubmit) onSubmit();
  };

  // Imagem copiada (print, navegador) ou arquivo copiado no Explorer: vira anexo; texto colado segue normal. Mensagem
  // copiada no Orquestra: o texto cola normal e os anexos dela voltam a ser anexos.
  const handlePaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const copiedMessage = readCopiedMessage(event.clipboardData);
    if (copiedMessage) {
      if (!copiedMessage.hasText) event.preventDefault();
      if (copiedMessage.files.length > 0) onAddFiles(copiedMessage.files);
      return;
    }
    const files = Array.from(event.clipboardData.files);
    if (files.length === 0) return;
    event.preventDefault();
    onAddFiles(files);
  };

  return (
    <Box className={classes.composer} data-locked={isLocked || undefined}>
      {attachments.length > 0 && (
        <Box className={classes.attachments} data-testid="composer-attachments">
          {attachments.map((attachment) => (
            <AttachmentChip key={attachment.localId} attachment={attachment} onRemove={() => onRemoveAttachment(attachment.localId)} />
          ))}
        </Box>
      )}
      {suggestions.length > 0 && (
        <MentionSuggestions agents={suggestions} highlighted={highlighted} onHighlight={setActiveMention} onPick={pickMention} />
      )}
      <input
        ref={fileInputRef}
        type="file"
        multiple
        hidden
        data-testid="attachment-input"
        onChange={(event) => {
          onAddFiles(Array.from(event.currentTarget.files ?? []));
          event.currentTarget.value = '';
        }}
      />
      <Textarea
        ref={textareaRef}
        variant="unstyled"
        autosize
        minRows={1}
        maxRows={10}
        placeholder={lockedReason ?? (isCoreOnline ? (placeholder ?? m.chat.composer.placeholder) : m.chat.composer.waitingCore)}
        disabled={isLocked}
        title={lockedReason ?? undefined}
        data-testid="composer-input"
        value={value}
        onChange={(e) => {
          onChange(e.currentTarget.value);
          setActiveMention(0);
        }}
        onKeyDown={handleKeyDown}
        onPaste={handlePaste}
        onScroll={alignMirror}
        data-mentioned={hasMention || undefined}
        classNames={{ input: classes.input }}
        inputContainer={(input) => (
          <Box className={classes.field}>
            {input}
            {hasMention && (
              <div className={classes.mirrorFrame} aria-hidden>
                <div ref={mirrorRef} className={classes.mirror} data-testid="composer-mentions">
                  <MentionedText text={value} />
                </div>
              </div>
            )}
          </Box>
        )}
        aria-label={m.chat.composer.message}
      />
      <Group justify="space-between" mt={6} wrap="nowrap">
        <Group gap={6} wrap="nowrap">
          <Menu position="top-start" shadow="lg" withinPortal>
            <Menu.Target>
              <ActionIcon variant="subtle" color="gray" radius="xl" size={34} aria-label={m.common.actions.add} data-testid="composer-add">
                <IconPlus size={20} />
              </ActionIcon>
            </Menu.Target>
            <Menu.Dropdown>
              <Menu.Item
                leftSection={<IconPaperclip size={16} />}
                disabled={!canWrite}
                onClick={() => fileInputRef.current?.click()}
                data-testid="attach-files"
              >
                {m.chat.composer.attachFiles}
              </Menu.Item>
            </Menu.Dropdown>
          </Menu>
          <ChatContextChip />
        </Group>
        <Group gap={8} wrap="nowrap">
          {!onCancelRouting && (!isStreaming || hasContent) && (
            <Tooltip label={sendLabel} withArrow disabled={!isStreaming}>
              <ActionIcon
                radius="xl"
                size={36}
                variant="filled"
                className={classes.sendButton}
                disabled={!canSubmit}
                onClick={onSubmit}
                aria-label={sendLabel}
                data-testid="send-button"
              >
                <IconArrowUp size={20} stroke={2.4} />
              </ActionIcon>
            </Tooltip>
          )}
          {(onCancelRouting || isStreaming) && (
            <Tooltip label={stopLabel} withArrow>
              <ActionIcon
                radius="xl"
                size={36}
                variant="filled"
                color="dark"
                className={classes.sendButton}
                onClick={onCancelRouting ?? onStop}
                loading={!onCancelRouting && isStopping}
                loaderProps={{ color: 'var(--o-main-bg)', size: 16 }}
                aria-label={stopLabel}
                data-testid="stop-button"
              >
                <IconPlayerStopFilled size={16} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
      </Group>
    </Box>
  );
}
