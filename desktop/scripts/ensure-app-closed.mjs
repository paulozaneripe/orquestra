// Falha rápido se o Orquestra empacotado estiver aberto: os arquivos em release/ ficam travados
// e o electron-builder ficaria parado esperando para sobrescrevê-los.
import { execFileSync } from 'node:child_process';

if (process.platform !== 'win32') process.exit(0);

const processes = execFileSync('tasklist', ['/FO', 'CSV', '/NH'], { encoding: 'utf8' });
const isAppRunning = /^"Orquestra\.exe"/im.test(processes);
if (isAppRunning) {
  console.error('[dist] O Orquestra está aberto. Feche o app antes de gerar o build.');
  process.exit(1);
}
