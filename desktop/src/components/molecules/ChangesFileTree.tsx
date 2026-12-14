import { UnstyledButton } from '@mantine/core';
import {
  IconBraces,
  IconBrandCss3,
  IconBrandHtml5,
  IconBrandJavascript,
  IconBrandPython,
  IconBrandRust,
  IconBrandSass,
  IconBrandTypescript,
  IconChevronRight,
  IconCoffee,
  IconDatabase,
  IconFile,
  IconFileCode,
  IconFolder,
  IconFolderOpen,
  IconMarkdown,
  IconSquareArrowRight,
  IconSquareDot,
  IconSquareMinus,
  IconSquarePlus,
  type Icon,
} from '@tabler/icons-react';
import { useMemo, useState } from 'react';

import type { ChangedFile, FileChangeKind } from '../../core/types';
import { useMessages } from '../../i18n';
import { buildFileTree, shortFolderName, type FileTreeNode } from '../../utils/fileTree';
import classes from './ChangesFileTree.module.css';

interface ChangesFileTreeProps {
  files: ChangedFile[];
  /** Arquivo mostrado por último (destacado na árvore). */
  selectedPath: string | null;
  onSelect: (path: string) => void;
}

/** Ícone e cor de cada tipo de arquivo, pela extensão. */
const FILE_TYPE_ICON: Record<string, { icon: Icon; color: string }> = {
  java: { icon: IconCoffee, color: 'var(--mantine-color-red-6)' },
  ts: { icon: IconBrandTypescript, color: 'var(--mantine-color-blue-5)' },
  tsx: { icon: IconBrandTypescript, color: 'var(--mantine-color-blue-5)' },
  js: { icon: IconBrandJavascript, color: 'var(--mantine-color-yellow-5)' },
  mjs: { icon: IconBrandJavascript, color: 'var(--mantine-color-yellow-5)' },
  html: { icon: IconBrandHtml5, color: 'var(--mantine-color-orange-6)' },
  css: { icon: IconBrandCss3, color: 'var(--mantine-color-blue-6)' },
  scss: { icon: IconBrandSass, color: 'var(--mantine-color-pink-5)' },
  md: { icon: IconMarkdown, color: 'var(--mantine-color-blue-4)' },
  sql: { icon: IconDatabase, color: 'var(--mantine-color-yellow-6)' },
  json: { icon: IconBraces, color: 'var(--mantine-color-yellow-5)' },
  py: { icon: IconBrandPython, color: 'var(--mantine-color-blue-5)' },
  rs: { icon: IconBrandRust, color: 'var(--mantine-color-orange-7)' },
  xml: { icon: IconFileCode, color: 'var(--mantine-color-orange-5)' },
  dsl: { icon: IconFileCode, color: 'var(--mantine-color-gray-5)' },
};
const DEFAULT_FILE_ICON = { icon: IconFile, color: 'var(--o-text-dimmed)' };

/** Situação do arquivo na árvore, como no GitLab: alterado, novo, removido ou renomeado (o nome vem de `panels.fileTree.status`). */
const CHANGE_STATUS: Record<FileChangeKind, { icon: Icon; color: string }> = {
  modified: { icon: IconSquareDot, color: 'var(--mantine-color-orange-6)' },
  added: { icon: IconSquarePlus, color: 'var(--mantine-color-green-6)' },
  deleted: { icon: IconSquareMinus, color: 'var(--mantine-color-red-6)' },
  renamed: { icon: IconSquareArrowRight, color: 'var(--o-text-dimmed)' },
};

/** Caracteres do fim do nome que ficam sempre visíveis (o meio é que some, ex.: `Agrupa…toDao.java`). */
const NAME_TAIL_CHARS = 10;
/** Nome com menos letras que isto antes do fim não se divide: só encolhe no fim, se precisar. */
const MIN_NAME_HEAD_CHARS = 6;

const fileIconOf = (name: string) => FILE_TYPE_ICON[name.split('.').pop()?.toLowerCase() ?? ''] ?? DEFAULT_FILE_ICON;

/** Árvore das pastas e dos arquivos alterados ao lado do diff: o clique num arquivo abre e mostra o diff dele. */
export function ChangesFileTree({ files, selectedPath, onSelect }: ChangesFileTreeProps) {
  const m = useMessages().panels.fileTree;
  const tree = useMemo(() => buildFileTree(files), [files]);
  const [collapsedFolders, setCollapsedFolders] = useState<ReadonlySet<string>>(() => new Set());
  const toggleFolder = (path: string) =>
    setCollapsedFolders((current) => {
      const next = new Set(current);
      if (!next.delete(path)) next.add(path);
      return next;
    });

  const renderNodes = (nodes: FileTreeNode[], depth: number) =>
    nodes.map((node) => {
      const indent = { paddingLeft: 8 + depth * 12 };
      if (node.kind === 'folder') {
        const isOpen = !collapsedFolders.has(node.path);
        const FolderIcon = isOpen ? IconFolderOpen : IconFolder;
        return (
          <div key={node.path} role="group">
            <UnstyledButton
              className={classes.row}
              style={indent}
              onClick={() => toggleFolder(node.path)}
              title={node.path}
              aria-expanded={isOpen}
            >
              <IconChevronRight size={12} className={classes.chevron} data-open={isOpen || undefined} />
              <FolderIcon size={14} className={classes.folderIcon} />
              <span className={classes.name}>{shortFolderName(node.name)}</span>
            </UnstyledButton>
            {isOpen && renderNodes(node.children, depth + 1)}
          </div>
        );
      }
      const { file } = node;
      const { icon: FileIcon, color } = fileIconOf(node.name);
      const status = CHANGE_STATUS[file.kind];
      const StatusIcon = status.icon;
      const tailStart = node.name.length - NAME_TAIL_CHARS;
      const cut = tailStart >= MIN_NAME_HEAD_CHARS ? tailStart : node.name.length;
      return (
        <UnstyledButton
          key={file.path}
          className={classes.row}
          style={indent}
          data-selected={file.path === selectedPath || undefined}
          onClick={() => onSelect(file.path)}
          title={file.oldPath ? `${file.oldPath} → ${file.path}` : file.path}
          data-testid="changes-tree-file"
        >
          <span className={classes.chevronSpace} />
          <FileIcon size={14} color={color} className={classes.fileIcon} />
          {/* O começo encolhe com reticências; o fim (com a extensão) fica sempre à vista. */}
          <span className={classes.fileName}>
            <span className={classes.nameHead}>{node.name.slice(0, cut)}</span>
            {cut < node.name.length && <span className={classes.nameTail}>{node.name.slice(cut)}</span>}
          </span>
          <span className={classes.additions}>+{file.additions}</span>
          <span className={classes.deletions}>−{file.deletions}</span>
          <StatusIcon size={14} color={status.color} className={classes.status} aria-label={m.status[file.kind]} />
        </UnstyledButton>
      );
    });

  return (
    <nav className={classes.tree} aria-label={m.ariaLabel} data-testid="changes-tree">
      {renderNodes(tree, 0)}
    </nav>
  );
}
