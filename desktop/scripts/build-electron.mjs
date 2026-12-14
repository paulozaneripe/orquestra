// Empacota main e preload do Electron com esbuild (CommonJS, Node).
import { build } from 'esbuild';

export async function buildElectron({ dev = false } = {}) {
  const common = {
    bundle: true,
    platform: 'node',
    target: 'node20',
    format: 'cjs',
    external: ['electron'],
    sourcemap: dev ? 'inline' : false,
    minify: !dev,
    logLevel: 'info',
  };
  await Promise.all([
    build({ ...common, entryPoints: ['electron/main.ts'], outfile: 'dist-electron/main.js' }),
    build({ ...common, entryPoints: ['electron/preload.ts'], outfile: 'dist-electron/preload.js' }),
  ]);
}

const isDirectRun = process.argv[1]?.endsWith('build-electron.mjs');
if (isDirectRun) await buildElectron();
