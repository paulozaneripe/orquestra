import type { ProviderInfo } from '../core/types';
import type { Messages } from '../i18n';

export interface ProviderAccountGuide {
  /** CLI oficial pela qual o Orquestra usa o provedor. */
  cliName: string;
  /** Conta exigida, como o usuário a conhece. */
  account: string;
  /** Página oficial de instalação da CLI. */
  installUrl: string;
}

type AccountKey = keyof Messages['settings']['providers']['accounts'];

/** Fonte única das orientações de conta dos provedores (chave = id do provedor no núcleo; a conta fica no dicionário). */
const PROVIDER_ACCOUNT_GUIDES: Record<string, Omit<ProviderAccountGuide, 'account'> & { account: AccountKey }> = {
  anthropic: {
    cliName: 'Claude Code',
    account: 'anthropic',
    installUrl: 'https://code.claude.com/docs/en/setup',
  },
  openai: {
    cliName: 'Codex CLI',
    account: 'openai',
    installUrl: 'https://developers.openai.com/codex/cli',
  },
};

/** Orientação de conta do provedor no idioma em uso; `undefined` para provedores sem CLI oficial conhecida. */
export function providerAccountGuide(providerId: string, m: Messages): ProviderAccountGuide | undefined {
  const guide = PROVIDER_ACCOUNT_GUIDES[providerId];
  if (!guide) return undefined;
  return { ...guide, account: m.settings.providers.accounts[guide.account] };
}

/** Nome do plano como as próprias empresas o escrevem: a CLI informa em minúsculas ("max", "plus"). */
export function providerPlanName(plan: string): string {
  return plan.charAt(0).toUpperCase() + plan.slice(1);
}

/** Provedores que usam a conta do usuário numa CLI oficial (a demonstração local fica de fora das contas e do AGENTS.md). */
export const usesUserAccount = (provider: ProviderInfo) => provider.requiresAccount;
