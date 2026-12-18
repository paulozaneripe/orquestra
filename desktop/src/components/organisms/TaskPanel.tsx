import { ActionIcon, Alert, Anchor, Button, Divider, Group, Loader, Modal, Popover, Stack, Text, Tooltip } from '@mantine/core';
import {
  IconAlertCircle,
  IconArrowUp,
  IconArrowsMaximize,
  IconExternalLink,
  IconMessage2Share,
  IconPencil,
  IconRobot,
  IconTrash,
} from '@tabler/icons-react';
import { lazy, Suspense, useRef, useState, type ReactNode } from 'react';

import {
  DEV_IA_REVIEW_COMMAND,
  devIaReviewChatDraft,
  devIaReviewImageName,
  ISSUE_FIELD_ORDER,
  isDevIaReviewResult,
  issueFieldLabel,
  type DevIaReviewChatDraft,
} from '../../config/task';
import { coreClient } from '../../core/coreClient';
import type { ConversationTask, IssueComment, IssueDetails, IssueField } from '../../core/types';
import { useMessages } from '../../i18n';
import type { ConversationResourceEntry } from '../../stores/conversationResource';
import { useTaskStore } from '../../stores/useTaskStore';
import { formatRelativeDate, formatShortDate, loadedAtLabel } from '../../utils/dates';
import { CAPTURE_HIDDEN_ATTRIBUTE, elementToPngFile } from '../../utils/elementImage';
import { notifyError } from '../../utils/notify';
import { avatarColorOf } from '../../utils/userProfile';
import { RemoveIconButton } from '../atoms/RemoveIconButton';
import { UserAvatar } from '../atoms/UserAvatar';
import { ConversationPanelFrame, type StickyHeaderState } from '../molecules/ConversationPanelFrame';
import { MarkdownContent } from '../molecules/MarkdownContent';
import classes from './TaskPanel.module.css';

/** O editor (TipTap) pesa: vem num pedaço à parte, carregado só quando a aba Tarefa mostra a caixa de comentário. */
const CommentEditor = lazy(() => import('./commentEditor/CommentEditor').then((module) => ({ default: module.CommentEditor })));

interface TaskPanelProps {
  conversationId: string;
  entry: ConversationResourceEntry<ConversationTask>;
  /** Coloca o texto (e a imagem, como anexo) no campo do chat, sem enviar, e volta para o chat. */
  onDraftToChat: (draft: DevIaReviewChatDraft) => void;
}

/**
 * Aba Tarefa: a ficha da tarefa do YouTrack da conversa, numa coluna (campos, descrição e comentários). A única escrita é o
 * pedido de revisão por IA, quando algum comentário já cita um MR da tarefa; o resultado dessa revisão vai para o chat
 * num clique, para o usuário pedir as correções.
 */
export function TaskPanel({ conversationId, entry, onDraftToChat }: TaskPanelProps) {
  const m = useMessages().panels.task;
  const load = useTaskStore((s) => s.load);
  const issue = entry.result?.issue ?? null;
  const reviewAction = issue && entry.result?.canRequestReview && (
    <RequestReviewButton conversationId={conversationId} issueKey={issue.key} />
  );

  return (
    <ConversationPanelFrame
      title={m.title}
      subtitle={loadedAtLabel(entry.loadedAt, m.loading)}
      isLoading={entry.isLoading}
      onRefresh={() => void load(conversationId)}
      scrollToEndLabel={m.scrollToEnd}
      stickyHeader={issue ? (state) => <IssueHeader issue={issue} reviewAction={reviewAction} {...state} /> : undefined}
      testId="task-panel"
    >
      {entry.error && (
        <Alert color="red" icon={<IconAlertCircle size={16} />}>
          {entry.error}
        </Alert>
      )}
      {!entry.result && entry.isLoading && <Loader size="sm" />}
      {entry.result && !issue && (
        <Text size="sm" c="dimmed">
          {m.notFound(entry.result.keys.join(', ') || m.thisConversation)}
        </Text>
      )}
      {issue && <IssueCard conversationId={conversationId} issue={issue} onDraftToChat={onDraftToChat} />}
    </ConversationPanelFrame>
  );
}

/** Comenta `/dev-ia-review` na tarefa, depois de confirmar: aciona na empresa a revisão por IA dos MRs enviados. */
function RequestReviewButton({ conversationId, issueKey }: { conversationId: string; issueKey: string }) {
  const m = useMessages().panels.task;
  const apply = useTaskStore((s) => s.apply);
  const [isOpen, setIsOpen] = useState(false);
  const [isSending, setIsSending] = useState(false);
  const send = async () => {
    setIsSending(true);
    try {
      await apply(conversationId, coreClient.requestTaskReview);
      setIsOpen(false);
    } catch (error) {
      notifyError(m.requestReviewError, error);
    } finally {
      setIsSending(false);
    }
  };
  return (
    <Popover opened={isOpen} onChange={setIsOpen} position="bottom-end" shadow="md" radius="md" width={300} withinPortal>
      <Popover.Target>
        <Button
          size="compact-sm"
          variant="light"
          leftSection={<IconRobot size={14} />}
          onClick={() => setIsOpen((open) => !open)}
          data-testid="task-request-review"
        >
          {m.requestReview}
        </Button>
      </Popover.Target>
      <Popover.Dropdown p="sm">
        <Stack gap={8}>
          <Text size="sm">
            {m.requestReviewLead} <code>{DEV_IA_REVIEW_COMMAND}</code> {m.requestReviewTail(issueKey)}
          </Text>
          <Group justify="flex-end">
            <Button size="compact-sm" loading={isSending} onClick={() => void send()} data-testid="task-request-review-confirm">
              {m.requestReviewConfirm}
            </Button>
          </Group>
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}

interface IssueHeaderProps extends StickyHeaderState {
  issue: IssueDetails;
  reviewAction: ReactNode;
}

/**
 * Cabeçalho da tarefa, grudado no topo da aba ao rolar: chave, ações e título. Grudado, sai a linha de quem criou e o título
 * cabe numa linha (inteiro no tooltip nativo), e aparece o botão de subir ao topo.
 */
function IssueHeader({ issue, reviewAction, isStuck, scrollToTop }: IssueHeaderProps) {
  const m = useMessages().panels.task;
  return (
    <Stack gap={4} data-testid="task-issue-header">
      <Group justify="space-between" wrap="nowrap">
        <Text className={classes.key}>{issue.key}</Text>
        <Group gap="sm" wrap="nowrap">
          {reviewAction}
          <Anchor href={issue.url} target="_blank" rel="noreferrer" size="sm" className={classes.external}>
            {m.openInYouTrack} <IconExternalLink size={14} />
          </Anchor>
          {isStuck && (
            <Tooltip label={m.scrollToTop}>
              <ActionIcon
                variant="default"
                radius="xl"
                size={26}
                onClick={scrollToTop}
                aria-label={m.scrollToTop}
                data-testid="task-to-top"
              >
                <IconArrowUp size={14} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
      </Group>
      <Text className={classes.summary} data-compact={isStuck || undefined} title={isStuck ? issue.summary : undefined}>
        {issue.summary}
      </Text>
      {!isStuck && (
        <Text size="xs" c="dimmed">
          {[
            issue.reporter && m.createdBy(issue.reporter.name),
            issue.createdAt && m.createdOn(formatShortDate(issue.createdAt)),
            issue.updatedAt && m.updated(formatRelativeDate(issue.updatedAt)),
          ]
            .filter(Boolean)
            .join(' ')}
        </Text>
      )}
    </Stack>
  );
}

interface IssueCardProps {
  conversationId: string;
  issue: IssueDetails;
  onDraftToChat: (draft: DevIaReviewChatDraft) => void;
}

/** O corpo da tarefa abaixo do cabeçalho: campos, descrição e comentários. */
function IssueCard({ conversationId, issue, onDraftToChat }: IssueCardProps) {
  const m = useMessages().panels.task;
  const fields = [...issue.fields].sort((a, b) => ISSUE_FIELD_ORDER.indexOf(a.kind) - ISSUE_FIELD_ORDER.indexOf(b.kind));
  return (
    <Stack gap="md" data-testid="task-issue">
      {(fields.length > 0 || issue.tags.length > 0) && (
        <Group gap={6}>
          {fields.map((field) => (
            <FieldChip key={field.name} field={field} />
          ))}
          {issue.tags.map((tag) => (
            <span key={tag} className={classes.field}>
              <span className={classes.fieldValue}>#{tag}</span>
            </span>
          ))}
        </Group>
      )}
      <Divider />
      {issue.description ? (
        <MarkdownContent content={issue.description} />
      ) : (
        <Text size="sm" c="dimmed">
          {m.noDescription}
        </Text>
      )}
      <Divider />
      <Text fw={600} size="sm">
        {m.commentsCount(issue.comments.length)}
      </Text>
      {issue.comments.map((comment, index) => (
        <CommentItem
          key={comment.id || index}
          conversationId={conversationId}
          comment={comment}
          onReviewToChat={
            isDevIaReviewResult(comment.text) ? (image) => onDraftToChat(devIaReviewChatDraft(image, comment.text)) : undefined
          }
          imageName={devIaReviewImageName(issue.key)}
        />
      ))}
      <NewComment conversationId={conversationId} />
    </Stack>
  );
}

/** Caixa de comentário novo no fim da aba: comenta na tarefa em nome do usuário, com menções por @. */
function NewComment({ conversationId }: { conversationId: string }) {
  const m = useMessages().panels.task;
  const apply = useTaskStore((s) => s.apply);
  return (
    <Suspense fallback={<Loader size="xs" />}>
      <CommentEditor
        placeholder={m.commentPlaceholder}
        submitLabel={m.addComment}
        submitError={m.addCommentError}
        onSubmit={(text) => apply(conversationId, (id) => coreClient.addTaskComment(id, text))}
        testId="new-comment"
      />
    </Suspense>
  );
}

function FieldChip({ field }: { field: IssueField }) {
  const colors = field.color && { background: field.color.background, color: field.color.foreground };
  return (
    <span className={classes.field} title={`${field.name}: ${field.value}`}>
      <span className={classes.fieldName}>{issueFieldLabel(field.kind) ?? field.name}</span>
      <span className={classes.fieldValue} data-colored={colors ? true : undefined} style={colors ?? undefined}>
        {field.value}
      </span>
    </span>
  );
}

/**
 * Apagar um comentário seu em dois passos, como nas integrações: a lixeira (que aparece ao passar o mouse) vira
 * "Confirmar" e sair do botão desiste. O comentário vai para a lixeira do YouTrack, de onde pode ser restaurado.
 */
function DeleteCommentButton({ conversationId, comment }: { conversationId: string; comment: IssueComment }) {
  const m = useMessages().panels.task;
  const apply = useTaskStore((s) => s.apply);
  const [isConfirming, setIsConfirming] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const remove = async () => {
    setIsDeleting(true);
    try {
      await apply(conversationId, (id) => coreClient.deleteTaskComment(id, comment.id));
    } catch (error) {
      notifyError(m.deleteCommentError, error);
      setIsDeleting(false);
      setIsConfirming(false);
    }
  };
  if (!isConfirming)
    return (
      <RemoveIconButton
        label={m.deleteComment}
        icon={<IconTrash size={14} />}
        className={classes.expand}
        onClick={() => setIsConfirming(true)}
        testId="comment-delete"
        {...{ [CAPTURE_HIDDEN_ATTRIBUTE]: true }}
      />
    );
  return (
    <Tooltip label={m.deleteCommentHint} withArrow multiline w={260} opened>
      <Button
        size="compact-xs"
        color="red"
        leftSection={<IconTrash size={12} />}
        loading={isDeleting}
        autoFocus
        onClick={() => void remove()}
        onBlur={() => !isDeleting && setIsConfirming(false)}
        style={{ flexShrink: 0 }}
        data-testid="comment-delete-confirm"
        {...{ [CAPTURE_HIDDEN_ATTRIBUTE]: true }}
      >
        {m.deleteCommentConfirm}
      </Button>
    </Tooltip>
  );
}

interface CommentItemProps {
  conversationId: string;
  comment: IssueComment;
  /** Só no resultado da revisão por IA: recebe a imagem do comentário (null se a captura falhou). */
  onReviewToChat?: (image: File | null) => void;
  imageName: string;
}

/**
 * Um comentário: autor, quando e o texto; o botão abre o comentário na largura da janela (tabelas largas, relatórios). O
 * resultado da revisão por IA tem também o botão que o leva ao chat como imagem, com a formatação (tabelas, código).
 */
function CommentItem({ conversationId, comment, onReviewToChat, imageName }: CommentItemProps) {
  const m = useMessages().panels.task;
  const apply = useTaskStore((s) => s.apply);
  const [isWideOpen, setIsWideOpen] = useState(false);
  const [isEditing, setIsEditing] = useState(false);
  const [isCapturing, setIsCapturing] = useState(false);
  const cardRef = useRef<HTMLDivElement>(null);
  const reviewToChat = async () => {
    if (!onReviewToChat || !cardRef.current) return;
    setIsCapturing(true);
    try {
      onReviewToChat(await elementToPngFile(cardRef.current, imageName));
    } catch (error) {
      notifyError(m.reviewToChatImageError, error);
      onReviewToChat(null);
    } finally {
      setIsCapturing(false);
    }
  };
  const author = comment.author?.name ?? m.someone;
  const when = comment.createdAt && (
    <Text size="xs" c="dimmed" title={formatShortDate(comment.createdAt)}>
      {formatRelativeDate(comment.createdAt)}
    </Text>
  );
  return (
    <Group ref={cardRef} align="flex-start" gap="sm" wrap="nowrap" className={classes.comment}>
      <UserAvatar name={author} color={avatarColorOf(comment.author?.login ?? author)} size={28} />
      <Stack gap={2} miw={0} style={{ flex: 1 }}>
        <Group gap={6} wrap="nowrap">
          <Text size="sm" fw={600}>
            {author}
          </Text>
          {when}
          <Tooltip label={m.fullScreen} openDelay={400} withArrow>
            <ActionIcon
              variant="subtle"
              color="gray"
              size="sm"
              ml="auto"
              className={classes.expand}
              onClick={() => setIsWideOpen(true)}
              aria-label={m.commentFullScreenAriaLabel(author)}
              data-testid="comment-expand"
              {...{ [CAPTURE_HIDDEN_ATTRIBUTE]: true }}
            >
              <IconArrowsMaximize size={14} />
            </ActionIcon>
          </Tooltip>
          {comment.isMine && !isEditing && (
            <Tooltip label={m.editComment} openDelay={400}>
              <ActionIcon
                variant="subtle"
                color="gray"
                size="sm"
                className={classes.expand}
                onClick={() => setIsEditing(true)}
                aria-label={m.editComment}
                data-testid="comment-edit"
                {...{ [CAPTURE_HIDDEN_ATTRIBUTE]: true }}
              >
                <IconPencil size={14} />
              </ActionIcon>
            </Tooltip>
          )}
          {comment.isMine && <DeleteCommentButton conversationId={conversationId} comment={comment} />}
          {onReviewToChat && (
            <Tooltip label={m.reviewToChatHint} openDelay={400} withArrow multiline w={260}>
              <Button
                size="compact-xs"
                variant="light"
                leftSection={<IconMessage2Share size={14} />}
                loading={isCapturing}
                onClick={() => void reviewToChat()}
                style={{ flexShrink: 0 }}
                data-testid="comment-review-to-chat"
                {...{ [CAPTURE_HIDDEN_ATTRIBUTE]: true }}
              >
                {m.reviewToChat}
              </Button>
            </Tooltip>
          )}
        </Group>
        {isEditing ? (
          <Suspense fallback={<Loader size="xs" />}>
            <CommentEditor
              initialValue={comment.text}
              placeholder={m.commentPlaceholder}
              submitLabel={m.saveComment}
              submitError={m.editCommentError}
              onSubmit={async (text) => {
                await apply(conversationId, (id) => coreClient.editTaskComment(id, comment.id, text));
                setIsEditing(false);
              }}
              onCancel={() => setIsEditing(false)}
              autoFocus
              testId="edit-comment"
            />
          </Suspense>
        ) : (
          <MarkdownContent content={comment.text} />
        )}
      </Stack>
      <Modal
        opened={isWideOpen}
        onClose={() => setIsWideOpen(false)}
        // Do tamanho do conteúdo (ex.: a largura da tabela), até a largura da janela.
        size="auto"
        radius="lg"
        styles={{ content: { minWidth: 480, maxWidth: 'calc(100vw - 96px)' } }}
        title={
          <Group gap={8}>
            <UserAvatar name={author} color={avatarColorOf(comment.author?.login ?? author)} size={24} />
            <Text size="sm" fw={600}>
              {author}
            </Text>
            {when}
          </Group>
        }
        data-testid="comment-wide"
      >
        <MarkdownContent content={comment.text} />
      </Modal>
    </Group>
  );
}
