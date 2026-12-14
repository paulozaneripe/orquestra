import { ActionIcon, CopyButton, Tooltip } from '@mantine/core';
import { IconCheck, IconCopy } from '@tabler/icons-react';
import { useEffect, useState } from 'react';

import { useMessages } from '../../../i18n';
import { useActiveTheme } from '../../../theme/useActiveTheme';
import { errorMessage } from '../../../utils/errors';
import classes from './RichBlock.module.css';
import { useRichBlockContext } from './RichBlockContext';

const THEMES = { dark: 'github-dark-default', light: 'github-light-default' } as const;

type Highlighter = Awaited<ReturnType<typeof import('shiki').createHighlighter>>;
let highlighter: Promise<Highlighter> | null = null;

/**
 * Destacador único do Shiki, carregado sob demanda, com o motor de regex em JavaScript: o motor em WebAssembly
 * usa Response.bytes(), que o Chromium do Electron atual não tem. Linguagens entram conforme aparecem.
 */
function getHighlighter(): Promise<Highlighter> {
  highlighter ??= Promise.all([import('shiki'), import('shiki/engine/javascript')]).then(([shiki, engine]) =>
    shiki.createHighlighter({ themes: Object.values(THEMES), langs: [], engine: engine.createJavaScriptRegexEngine() }),
  );
  return highlighter;
}

/** Linguagem desconhecida fica como texto. */
async function highlight(code: string, language: string, scheme: 'light' | 'dark'): Promise<string> {
  const [{ bundledLanguages }, instance] = await Promise.all([import('shiki'), getHighlighter()]);
  const lang = language in bundledLanguages ? (language as keyof typeof bundledLanguages) : null;
  if (lang && !instance.getLoadedLanguages().includes(lang)) await instance.loadLanguage(lang);
  return instance.codeToHtml(code, { lang: lang ?? 'text', theme: THEMES[scheme] });
}

/** Bloco de código com cores de sintaxe (depois que a mensagem termina) e botão de copiar. */
export function CodeBlock({ code, language }: { code: string; language: string }) {
  const m = useMessages();
  const t = m.richContent.blocks;
  const { isStreaming } = useRichBlockContext();
  const { scheme } = useActiveTheme();
  const [html, setHtml] = useState<string | null>(null);

  useEffect(() => {
    if (isStreaming) return;
    let isCurrent = true;
    highlight(code, language, scheme)
      .then((result) => isCurrent && setHtml(result))
      .catch((error) => console.warn('Falha ao destacar código:', errorMessage(error)));
    return () => {
      isCurrent = false;
    };
  }, [code, language, scheme, isStreaming]);

  return (
    <div className={classes.frame}>
      <div className={classes.header}>
        <span className={classes.headerLabel}>{language || t.plainTextLanguage}</span>
        <CopyButton value={code}>
          {({ copied, copy }) => (
            <Tooltip label={copied ? m.common.actions.copied : t.copyCode} withArrow>
              <ActionIcon variant="subtle" color="gray" size="sm" onClick={copy} aria-label={t.copyCode}>
                {copied ? <IconCheck size={15} /> : <IconCopy size={15} />}
              </ActionIcon>
            </Tooltip>
          )}
        </CopyButton>
      </div>
      {html && !isStreaming ? (
        // O Shiki escapa o código; o HTML só tem os spans de cor.
        <div className={classes.highlighted} dangerouslySetInnerHTML={{ __html: html }} />
      ) : (
        <pre className={classes.code}>{code}</pre>
      )}
    </div>
  );
}
