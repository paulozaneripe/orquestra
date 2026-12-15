import { useEffect } from 'react';

import { changelogSince } from '../config/changelog';
import { useCoreStore } from '../stores/useCoreStore';
import { useSettingsStore } from '../stores/useSettingsStore';
import { useSetupStore } from '../stores/useSetupStore';
import { useWhatsNewStore } from '../stores/useWhatsNewStore';

/**
 * Janela de novidades depois de uma atualização: abre uma vez por versão nova, com o que veio desde a última versão vista.
 * Com a configuração inicial por fazer (quem acabou de instalar), a versão só fica marcada como vista: não há o que contar.
 */
export function useWhatsNew() {
  const appVersion = useCoreStore((s) => s.appInfo?.appVersion ?? null);
  const isSetupCompleted = useSetupStore((s) => s.status?.completed ?? null);

  useEffect(() => {
    if (!appVersion || isSetupCompleted === null) return;
    const { lastSeenVersion, markVersionSeen } = useSettingsStore.getState();
    if (lastSeenVersion === appVersion) return;
    markVersionSeen(appVersion);
    if (!isSetupCompleted) return;
    const entries = changelogSince(lastSeenVersion, appVersion);
    if (entries.length > 0) useWhatsNewStore.getState().open(entries, 'update');
  }, [appVersion, isSetupCompleted]);
}
