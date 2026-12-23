import { Badge, Button, Checkbox, Group, Loader, Radio, Select, Stack, Text, TextInput, Textarea } from '@mantine/core';
import { IconCheck, IconMessageQuestion, IconSend } from '@tabler/icons-react';
import { useMemo, useState } from 'react';

import { useMessages } from '../../../i18n';
import { errorMessage } from '../../../utils/errors';
import {
  MAX_RADIO_OPTIONS,
  OTHER_OPTION,
  answerValues,
  emptyAnswer,
  formatAnswers,
  isAnswered,
  parseQuestions,
  type Question,
  type QuestionAnswer,
} from '../../../utils/questions';
import classes from './QuestionCard.module.css';
import { RichBlockFrame } from './RichBlockFrame';
import { useRichBlockContext } from './RichBlockContext';

interface QuestionFieldProps {
  question: Question;
  answer: QuestionAnswer;
  onChange: (answer: QuestionAnswer) => void;
}

interface Choice {
  value: string;
  label: string;
  description?: string;
}

/** Texto de uma opção dentro do cartão selecionável. */
function ChoiceText({ choice }: { choice: Choice }) {
  return (
    <div>
      <Text component="div" className={classes.optionLabel}>
        {choice.label}
      </Text>
      {choice.description && (
        <Text component="div" className={classes.optionDescription}>
          {choice.description}
        </Text>
      )}
    </div>
  );
}

/** Campo de uma pergunta: cartões de opção (um ou vários), lista de seleção ou texto livre. */
function QuestionField({ question, answer, onChange }: QuestionFieldProps) {
  const t = useMessages().richContent.question;
  const choseOther = answer.selected.includes(OTHER_OPTION);
  const otherInput = question.allowOther && choseOther && (
    <TextInput
      mt={8}
      placeholder={question.placeholder ?? t.answerPlaceholder}
      value={answer.other}
      onChange={(event) => onChange({ ...answer, other: event.currentTarget.value })}
      autoFocus
    />
  );

  if (question.kind === 'text') {
    return (
      <Textarea
        autosize
        minRows={2}
        maxRows={8}
        placeholder={question.placeholder ?? t.answerPlaceholder}
        value={answer.other}
        onChange={(event) => onChange({ ...answer, other: event.currentTarget.value })}
      />
    );
  }

  const otherChoice: Choice[] = question.allowOther ? [{ value: OTHER_OPTION, label: t.otherLabel, description: t.otherDescription }] : [];
  const choices: Choice[] = [...question.options.map((o) => ({ ...o, value: o.label })), ...otherChoice];

  if (question.kind === 'multiple') {
    return (
      <>
        <Checkbox.Group value={answer.selected} onChange={(selected) => onChange({ ...answer, selected })}>
          <Stack gap={8}>
            {choices.map((choice) => (
              <Checkbox.Card key={choice.value} value={choice.value} className={classes.option} data-option={choice.value}>
                <Group wrap="nowrap" align="flex-start" gap="sm">
                  <Checkbox.Indicator mt={2} />
                  <ChoiceText choice={choice} />
                </Group>
              </Checkbox.Card>
            ))}
          </Stack>
        </Checkbox.Group>
        {otherInput}
      </>
    );
  }

  if (choices.length > MAX_RADIO_OPTIONS) {
    return (
      <>
        <Select
          searchable
          placeholder={t.chooseOption}
          data={choices.map((c) => ({ value: c.value, label: c.label }))}
          value={answer.selected[0] ?? null}
          onChange={(value) => onChange({ ...answer, selected: value ? [value] : [] })}
          comboboxProps={{ withinPortal: true }}
        />
        {otherInput}
      </>
    );
  }

  return (
    <>
      <Radio.Group value={answer.selected[0] ?? null} onChange={(value) => onChange({ ...answer, selected: [value] })}>
        <Stack gap={8}>
          {choices.map((choice) => (
            <Radio.Card key={choice.value} value={choice.value} className={classes.option} data-option={choice.value}>
              <Group wrap="nowrap" align="flex-start" gap="sm">
                <Radio.Indicator mt={2} />
                <ChoiceText choice={choice} />
              </Group>
            </Radio.Card>
          ))}
        </Stack>
      </Radio.Group>
      {otherInput}
    </>
  );
}

/** Pergunta já encerrada: só o que foi respondido, em destaque (sem controles apagados). */
function AnsweredSummary({ question, answer }: { question: Question; answer: QuestionAnswer | undefined }) {
  const t = useMessages().richContent.question;
  const values = answer ? answerValues(question, answer) : [];
  if (values.length === 0)
    return (
      <Text component="div" className={classes.unanswered}>
        {t.unanswered}
      </Text>
    );
  return (
    <Group gap={6}>
      {values.map((value) => (
        <span key={value} className={classes.answer}>
          <IconCheck size={14} className={classes.answerIcon} />
          {value}
        </span>
      ))}
    </Group>
  );
}

/** Perguntas do modelo num formulário; a resposta vai como a próxima mensagem do usuário. */
export function QuestionCard({ code }: { code: string }) {
  const t = useMessages().richContent.question;
  const { isStreaming, canAnswer, onAnswer, savedAnswer } = useRichBlockContext();
  const parsed = useMemo(() => {
    try {
      return { questions: parseQuestions(code), error: null };
    } catch (error) {
      return { questions: [], error: errorMessage(error) };
    }
  }, [code]);
  const [answers, setAnswers] = useState<QuestionAnswer[]>([]);
  const [isSent, setIsSent] = useState(false);

  if (isStreaming) {
    return (
      <div className={classes.preparing}>
        <Loader size="xs" type="dots" /> {t.preparing}
      </div>
    );
  }
  if (parsed.error) {
    return (
      <RichBlockFrame label={t.label} code={code} error={parsed.error}>
        {null}
      </RichBlockFrame>
    );
  }

  const saved = parsed.questions.map((q, i) => {
    const prefix = q.question + '\n→ ';
    const start = savedAnswer?.indexOf(prefix) ?? -1;
    if (!savedAnswer || start < 0) return;
    const rest = savedAnswer.slice(start + prefix.length);
    return parsed.questions[i + 1] ? rest.split('\n\n' + parsed.questions[i + 1].question + '\n→ ')[0] : rest;
  });
  const answered = isSent || saved.every(Boolean);
  const isLocked = !canAnswer || isSent;
  const isComplete = parsed.questions.every((q, i) => answers[i] && isAnswered(q, answers[i]));
  // O cartão nasce durante o streaming (JSON ainda incompleto): as respostas acompanham a lista final de perguntas.
  const updateAnswer = (index: number, answer: QuestionAnswer) =>
    setAnswers((all) => parsed.questions.map((_, i) => (i === index ? answer : (all[i] ?? emptyAnswer()))));
  const submit = () => {
    setIsSent(true);
    void onAnswer(formatAnswers(parsed.questions, answers)).then((ok) => {
      if (!ok) setIsSent(false);
    });
  };

  return (
    <div className={classes.card} data-testid="question-card">
      <div className={classes.header}>
        <IconMessageQuestion size={18} className={classes.headerIcon} />
        <span style={{ flex: 1 }}>{parsed.questions.length > 1 ? t.titleMultiple : t.titleSingle}</span>
        {isLocked && (
          <Badge size="sm" variant="light" color={answered ? 'green' : 'gray'}>
            {answered ? t.answered : t.closed}
          </Badge>
        )}
      </div>
      <Stack gap="lg" className={classes.body}>
        {parsed.questions.map((question, index) => (
          <div key={question.question}>
            {/* div, não p: o estilo de parágrafo do markdown não deve somar margens dentro do cartão. */}
            <Text component="div" className={classes.question}>
              {question.question}
            </Text>
            {isLocked ? (
              saved[index] && !answers[index] ? (
                <span className={classes.answer}>
                  <IconCheck size={14} />
                  {saved[index]}
                </span>
              ) : (
                <AnsweredSummary question={question} answer={answers[index]} />
              )
            ) : (
              <QuestionField question={question} answer={answers[index] ?? emptyAnswer()} onChange={(a) => updateAnswer(index, a)} />
            )}
          </div>
        ))}
      </Stack>
      {!isLocked && (
        <div className={classes.footer}>
          <Button leftSection={<IconSend size={16} />} disabled={!isComplete} onClick={submit} data-testid="question-submit">
            {t.submit}
          </Button>
        </div>
      )}
    </div>
  );
}
