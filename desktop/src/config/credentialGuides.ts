import type { IntegrationKind } from '../core/types';
import type { Messages } from '../i18n';

export interface CredentialGuide {
  /** Rótulo do campo do segredo. */
  secretLabel: string;
  /** Onde e como gerar a credencial. */
  hint: string;
  /** Página onde a credencial é criada; recebe a URL base quando o serviço é self-hosted. */
  helpUrl: (baseUrl: string) => string | null;
}

/** Página de criação do token de cada integração (os textos ficam em `settings.integrations.guides`). No GitLab, o
 * caminho `/-/profile` é o das versões que ainda não têm `/-/user_settings`; as novas redirecionam dele. */
const HELP_URLS: Record<IntegrationKind, CredentialGuide['helpUrl']> = {
  gitlab: (baseUrl) => (baseUrl ? `${baseUrl}/-/profile/personal_access_tokens` : null),
  github: (baseUrl) => `${baseUrl || 'https://github.com'}/settings/tokens`,
  youtrack: (baseUrl) => (baseUrl ? `${baseUrl}/users/me?tab=account-security` : null),
};

/** Fonte única das orientações de tokens das integrações exibidas no passo a passo e nas configurações. */
export const integrationGuide = (kind: IntegrationKind, m: Messages): CredentialGuide => ({
  ...m.settings.integrations.guides[kind],
  helpUrl: HELP_URLS[kind],
});
