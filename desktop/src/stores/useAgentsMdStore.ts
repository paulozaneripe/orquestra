import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { AgentsMdSettings, AgentsMdSource, ProviderAgentsMd } from '../core/types';
import { countCharacters } from '../utils/text';

interface AgentsMdState {
  /** Estado do núcleo (fonte da verdade); null até a primeira leitura. */
  settings: AgentsMdSettings | null;
  load: () => Promise<void>;
  saveGlobal: (content: string) => Promise<void>;
  saveProvider: (providerId: string, source: AgentsMdSource, content: string) => Promise<void>;
}

export const useAgentsMdStore = create<AgentsMdState>()((set) => ({
  settings: null,
  load: async () => set({ settings: await coreClient.getAgentsMd() }),
  saveGlobal: async (content) => set({ settings: await coreClient.setGlobalAgentsMd(content) }),
  saveProvider: async (providerId, source, content) => set({ settings: await coreClient.setProviderAgentsMd(providerId, source, content) }),
}));

/** Conta como o núcleo: caracteres, não unidades UTF-16. */
export const countAgentsMdChars = countCharacters;

const GLOBAL_CHOICE: ProviderAgentsMd = { source: 'global', content: '' };

/** Escolha do provedor; sem escolha gravada, ele usa o global. */
export const providerAgentsMd = (settings: AgentsMdSettings, providerId: string): ProviderAgentsMd =>
  settings.providers[providerId] ?? GLOBAL_CHOICE;
