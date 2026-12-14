import type { ChangedFile } from '../core/types';

export interface FileTreeFolder {
  kind: 'folder';
  /** Nome na árvore: pastas com uma só subpasta se juntam (ex.: `main/java/br`). */
  name: string;
  /** Caminho completo, único: a chave para recolher a pasta. */
  path: string;
  children: FileTreeNode[];
}

export interface FileTreeFile {
  kind: 'file';
  name: string;
  file: ChangedFile;
}

export type FileTreeNode = FileTreeFolder | FileTreeFile;

/** Pasta juntada com mais trechos que isto mostra o começo, "…" e o fim (o caminho inteiro fica no título). */
const MAX_VISIBLE_SEGMENTS = 3;

const byKindThenName = (a: FileTreeNode, b: FileTreeNode) =>
  a.kind === b.kind ? a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }) : a.kind === 'folder' ? -1 : 1;

/** Pasta que só tem uma subpasta (e nenhum arquivo) vira uma linha só com ela. */
function compact(folder: FileTreeFolder): FileTreeFolder {
  let current = folder;
  while (current.children.length === 1 && current.children[0].kind === 'folder') {
    const only = current.children[0];
    current = { ...only, name: `${current.name}/${only.name}` };
  }
  return { ...current, children: current.children.map((child) => (child.kind === 'folder' ? compact(child) : child)) };
}

/** Árvore das pastas e dos arquivos alterados, como no GitLab: pastas antes dos arquivos, em ordem alfabética. */
export function buildFileTree(files: ChangedFile[]): FileTreeNode[] {
  const root: FileTreeFolder = { kind: 'folder', name: '', path: '', children: [] };
  for (const file of files) {
    const segments = file.path.split('/');
    let folder = root;
    segments.slice(0, -1).forEach((segment, index) => {
      const path = segments.slice(0, index + 1).join('/');
      let next = folder.children.find((child): child is FileTreeFolder => child.kind === 'folder' && child.path === path);
      if (!next) {
        next = { kind: 'folder', name: segment, path, children: [] };
        folder.children.push(next);
      }
      folder = next;
    });
    folder.children.push({ kind: 'file', name: segments[segments.length - 1], file });
  }
  const sortDeep = (nodes: FileTreeNode[]): FileTreeNode[] =>
    nodes.sort(byKindThenName).map((node) => (node.kind === 'folder' ? { ...node, children: sortDeep(node.children) } : node));
  return sortDeep(root.children).map((node) => (node.kind === 'folder' ? compact(node) : node));
}

/** Nome curto de uma pasta juntada longa, ex.: `main/java/…/gestaofinanceira`. */
export function shortFolderName(name: string): string {
  const segments = name.split('/');
  if (segments.length <= MAX_VISIBLE_SEGMENTS) return name;
  return [...segments.slice(0, 2), '…', segments[segments.length - 1]].join('/');
}
