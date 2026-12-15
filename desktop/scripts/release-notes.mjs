// Notas da release no GitHub, do changelog do app (a mesma fonte da janela de novidades), em português:
//   node scripts/release-notes.mjs 0.1.12 > notas.md
import { readFileSync } from 'node:fs';

const SECTIONS = [
  ['features', 'Novas funcionalidades'],
  ['improvements', 'Melhorias'],
  ['fixes', 'Correções'],
];

const version = process.argv[2];
const changelog = JSON.parse(readFileSync(new URL('../src/changelog.json', import.meta.url), 'utf8'));
const entry = changelog.find((candidate) => candidate.version === version);
if (!entry) {
  console.error(`A versão ${version ?? '(nenhuma)'} não está em src/changelog.json.`);
  process.exit(1);
}
const blocks = SECTIONS.filter(([key]) => entry[key]?.length).map(
  ([key, title]) => `## ${title}\n\n${entry[key].map((item) => `- ${item['pt-BR']}`).join('\n')}`,
);
process.stdout.write(`${blocks.join('\n\n')}\n`);
