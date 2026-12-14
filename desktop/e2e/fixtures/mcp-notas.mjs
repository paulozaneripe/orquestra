// Servidor MCP de teste (stdio): guarda notas em memória. Uma ferramenta marcada como só leitura e outra que altera.
// Usado pelos testes do núcleo e pelos testes E2E dos servidores personalizados. `NOTAS_PREFIXO` (opcional) vai na
// frente do texto de cada nota, para conferir que as variáveis do cadastro chegam ao processo.
import { createInterface } from 'node:readline';

const notes = ['comprar café'];
const prefix = process.env.NOTAS_PREFIXO ?? '';

const tools = [
  {
    name: 'listar_notas',
    description: 'Lista as notas guardadas.',
    inputSchema: { type: 'object', properties: {} },
    annotations: { readOnlyHint: true },
  },
  {
    name: 'gravar_nota',
    description: 'Guarda uma nota nova.',
    inputSchema: { type: 'object', properties: { texto: { type: 'string' } }, required: ['texto'] },
  },
];

const send = (message) => process.stdout.write(`${JSON.stringify(message)}\n`);
const text = (value) => ({ content: [{ type: 'text', text: value }] });

function handle(method, params) {
  if (method === 'initialize') return { protocolVersion: params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: 'notas', version: '1.0.0' } };
  if (method === 'tools/list') return { tools };
  if (method === 'tools/call' && params.name === 'listar_notas') return text(notes.join('\n'));
  if (method === 'tools/call' && params.name === 'gravar_nota') {
    notes.push(`${prefix}${params.arguments.texto}`);
    return text(`Nota guardada (${notes.length} no total).`);
  }
  if (method === 'tools/call') return { ...text(`Ferramenta desconhecida: ${params.name}`), isError: true };
  throw new Error(`Método não suportado: ${method}`);
}

createInterface({ input: process.stdin }).on('line', (line) => {
  const message = JSON.parse(line);
  if (message.id === undefined) return;
  try {
    send({ jsonrpc: '2.0', id: message.id, result: handle(message.method, message.params ?? {}) });
  } catch (error) {
    send({ jsonrpc: '2.0', id: message.id, error: { code: -32601, message: error.message } });
  }
});
console.error('servidor de notas pronto');
