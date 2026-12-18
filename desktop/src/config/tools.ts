import type { MantineColor } from '@mantine/core';

import type { CodeHost, IntegrationKind, ToolAccess, ToolActivity, ToolCallStatus, ToolFamily } from '../core/types';
import { messages } from '../i18n';

/** Nome de cada integração na tela (nomes de produto: iguais em todos os idiomas). */
export const INTEGRATION_LABEL: Record<IntegrationKind, string> = { gitlab: 'GitLab', github: 'GitHub', youtrack: 'YouTrack' };

/** Hosts de código, na ordem da tela (espelha `IntegrationKind::CODE_HOSTS` do núcleo). */
export const CODE_HOSTS: CodeHost[] = ['gitlab', 'github'];

/**
 * Cor do ícone de cada servidor MCP personalizado, na ordem em que foram adicionados: o primeiro roxo, o segundo verde-
 * azulado e assim por diante, voltando ao começo depois do último. Fica de fora o que já tem dono na tela: o laranja do
 * GitLab, o azul do AGENTS.md e os cinzas.
 */
export const MCP_SERVER_COLORS = ['#8250DF', '#1B7C83', '#BF3989', '#BF8700', '#1A7F37', '#D97757', '#0969DA', '#CF222E'];

/** Cor do servidor MCP na posição dada da lista (a ordem em que foram adicionados). */
export const mcpServerColor = (position: number) => MCP_SERVER_COLORS[position % MCP_SERVER_COLORS.length];

export const isCodeHost = (kind: IntegrationKind): kind is CodeHost => (CODE_HOSTS as IntegrationKind[]).includes(kind);

/** Nome de cada grupo de ferramentas na tela, no idioma em uso. */
export function toolFamilyLabel(family: ToolFamily): string {
  return { ...messages().chat.tools.family, ...INTEGRATION_LABEL }[family];
}

/** De onde veio a chamada: o nome do servidor MCP personalizado ou o grupo da ferramenta. */
export function toolSourceLabel(call: ToolActivity): string {
  return call.family === 'mcp' && call.source ? call.source : toolFamilyLabel(call.family);
}

/** Rótulo lido na hora do uso: o idioma chega do núcleo depois do carregamento do módulo. */
const accessLabel = (access: ToolAccess) => messages().chat.tools.access[access];

export const TOOL_ACCESS: Record<ToolAccess, { readonly label: string; color: MantineColor }> = {
  read: {
    get label() {
      return accessLabel('read');
    },
    color: 'blue',
  },
  write: {
    get label() {
      return accessLabel('write');
    },
    color: 'orange',
  },
  edit: {
    get label() {
      return accessLabel('edit');
    },
    color: 'grape',
  },
  command: {
    get label() {
      return accessLabel('command');
    },
    color: 'teal',
  },
};

type OrquestraCreation = keyof ReturnType<typeof messages>['chat']['tools']['approval']['orquestra'];

/** Criação no próprio Orquestra pelo chat livre: o nome do que será criado vem no resumo da chamada. */
function orquestraRequest(call: ToolActivity): string {
  const texts = messages().chat.tools.approval;
  const describe = texts.orquestra[call.tool as OrquestraCreation];
  return describe ? describe(call.preview?.summary ?? '') : texts.service(call.tool, toolFamilyLabel(call.family));
}

/** O que o agente pede no cartão de aprovação. */
export function approvalRequest(call: ToolActivity): string {
  const texts = messages().chat.tools.approval;
  if (call.family === 'mcp') return texts.mcp(call.tool, toolSourceLabel(call));
  if (call.family === 'orquestra') return orquestraRequest(call);
  if (call.access === 'edit') return texts.edit;
  if (call.access === 'command') return texts.command(toolFamilyLabel(call.family));
  return texts.service(call.tool, toolFamilyLabel(call.family));
}

/** Cor da situação de uma chamada (o texto curto fica em `chat.tools.status`). */
export const TOOL_CALL_STATUS_COLOR: Record<ToolCallStatus, MantineColor> = {
  awaitingApproval: 'yellow',
  running: 'blue',
  done: 'green',
  failed: 'red',
  denied: 'gray',
};
