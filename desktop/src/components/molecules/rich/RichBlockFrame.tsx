import { ActionIcon, CopyButton, Tooltip } from '@mantine/core';
import { IconCheck, IconCode, IconCopy, IconDownload, IconPhoto } from '@tabler/icons-react';
import { useState, type ReactNode } from 'react';

import { useMessages } from '../../../i18n';
import classes from './RichBlock.module.css';

interface RichBlockFrameProps {
  label: string;
  code: string;
  /** Desenho pronto; null enquanto carrega ou quando falhou. */
  children: ReactNode;
  error?: string | null;
  onDownload?: () => void;
  downloadLabel?: string;
}

/** Moldura dos blocos desenhados: título, alternar desenho/código, copiar o código e baixar o desenho. */
export function RichBlockFrame({ label, code, children, error, onDownload, downloadLabel }: RichBlockFrameProps) {
  const m = useMessages();
  const t = m.richContent.blocks;
  const [isShowingCode, setIsShowingCode] = useState(false);
  const showCode = isShowingCode || Boolean(error);
  const toggleLabel = isShowingCode ? t.viewDrawing : t.viewCode;
  const download = downloadLabel ?? m.common.actions.download;

  return (
    <div className={classes.frame}>
      <div className={classes.header}>
        <span className={classes.headerLabel}>{label}</span>
        {!error && (
          <Tooltip label={toggleLabel} withArrow>
            <ActionIcon variant="subtle" color="gray" size="sm" onClick={() => setIsShowingCode((v) => !v)} aria-label={toggleLabel}>
              {isShowingCode ? <IconPhoto size={15} /> : <IconCode size={15} />}
            </ActionIcon>
          </Tooltip>
        )}
        <CopyButton value={code}>
          {({ copied, copy }) => (
            <Tooltip label={copied ? m.common.actions.copied : t.copyCode} withArrow>
              <ActionIcon variant="subtle" color="gray" size="sm" onClick={copy} aria-label={t.copyCode}>
                {copied ? <IconCheck size={15} /> : <IconCopy size={15} />}
              </ActionIcon>
            </Tooltip>
          )}
        </CopyButton>
        {onDownload && !error && (
          <Tooltip label={download} withArrow>
            <ActionIcon variant="subtle" color="gray" size="sm" onClick={onDownload} aria-label={download}>
              <IconDownload size={15} />
            </ActionIcon>
          </Tooltip>
        )}
      </div>
      {showCode && <pre className={classes.code}>{code}</pre>}
      {/* O desenho continua montado ao ver o código: gráficos guardam a instância presa ao elemento. */}
      <div className={classes.body} hidden={showCode}>
        {children}
      </div>
      {error && <div className={classes.error}>{t.renderError(error)}</div>}
    </div>
  );
}
