// Instala nesta máquina, em silêncio, o instalador que o `npm run dist` acabou de gerar: atualiza o app instalado, o
// atalho na Área de Trabalho e o do menu Iniciar (o instalador cria os dois). A pasta e os dados do usuário continuam.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform !== 'win32') {
  console.log('[instalar] ignorado: disponível apenas no Windows');
  process.exit(0);
}

const desktopDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const { version } = JSON.parse(readFileSync(path.join(desktopDir, 'package.json'), 'utf8'));
const installer = path.join(desktopDir, 'release', `Orquestra-Setup-${version}.exe`);
if (!existsSync(installer)) {
  console.error(`[instalar] instalador não encontrado: ${path.relative(desktopDir, installer)}`);
  process.exit(1);
}

// /S: sem telas; reaproveita a pasta de uma instalação anterior.
const result = spawnSync(installer, ['/S'], { stdio: 'inherit' });
if (result.status !== 0) {
  console.error(`[instalar] o instalador terminou com o código ${result.status}`);
  process.exit(result.status ?? 1);
}
console.log(`[instalar] Orquestra ${version} instalado (atalhos na Área de Trabalho e no menu Iniciar)`);
