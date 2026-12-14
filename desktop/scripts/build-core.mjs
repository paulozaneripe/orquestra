// Compila o núcleo Rust e copia o binário para resources/core (usado no dev e no empacotamento).
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const desktopDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const coreDir = path.resolve(desktopDir, '..', 'core');
const binaryName = process.platform === 'win32' ? 'orquestra-core.exe' : 'orquestra-core';

// O linker MSVC falha com caminhos acima de 260 caracteres; em pastas profundas usamos um target curto.
const MAX_SAFE_PROJECT_PATH = 120;
const targetDir =
  process.env.CARGO_TARGET_DIR ??
  (coreDir.length > MAX_SAFE_PROJECT_PATH
    ? path.join(os.homedir(), '.orquestra', 'cargo-target')
    : path.join(coreDir, 'target'));

const cargo = process.platform === 'win32'
  ? path.join(os.homedir(), '.cargo', 'bin', 'cargo.exe')
  : 'cargo';

console.log(`[core] cargo build --release (target: ${targetDir})`);
const result = spawnSync(cargo, ['build', '--release', '--manifest-path', path.join(coreDir, 'Cargo.toml')], {
  stdio: 'inherit',
  env: { ...process.env, CARGO_TARGET_DIR: targetDir },
});
if (result.status !== 0) process.exit(result.status ?? 1);

const outDir = path.join(desktopDir, 'resources', 'core');
mkdirSync(outDir, { recursive: true });
copyFileSync(path.join(targetDir, 'release', binaryName), path.join(outDir, binaryName));
console.log(`[core] binário copiado para ${path.relative(desktopDir, outDir)}`);
