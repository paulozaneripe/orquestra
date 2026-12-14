import { useMessages } from '../../i18n';
import { providerAgentsMd, useAgentsMdStore } from '../../stores/useAgentsMdStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { useUiStore, type AgentsMdEditorTarget } from '../../stores/useUiStore';
import { MarkdownEditorDialog } from './MarkdownEditorDialog';

const targetKey = (target: AgentsMdEditorTarget) => (target.scope === 'global' ? 'global' : target.providerId);

/** Editor grande de AGENTS.md (90% da janela), aberto a partir da aba AGENTS.md dos provedores. */
export function AgentsMdEditorModal() {
  const target = useUiStore((s) => s.agentsMdEditor);
  const closeEditor = useUiStore((s) => s.closeAgentsMdEditor);
  const settings = useAgentsMdStore((s) => s.settings);
  const providers = useCoreStore((s) => s.providers);
  const m = useMessages();
  if (!target || !settings) return null;

  const t = m.settings.agentsMd;

  const { saveGlobal, saveProvider } = useAgentsMdStore.getState();
  if (target.scope === 'global')
    return (
      <MarkdownEditorDialog
        key={targetKey(target)}
        title={t.globalTitle}
        ariaLabel={t.editorAriaLabel}
        testId="agents-md-editor"
        initialValue={settings.global}
        maxChars={settings.maxChars}
        placeholder={t.globalPlaceholder}
        onSave={saveGlobal}
        onClose={closeEditor}
      />
    );

  const provider = providers.find((p) => p.id === target.providerId);
  if (!provider) return null;
  return (
    <MarkdownEditorDialog
      key={targetKey(target)}
      title={t.customTitle(provider.name)}
      ariaLabel={t.editorAriaLabel}
      testId="agents-md-editor"
      initialValue={providerAgentsMd(settings, provider.id).content}
      maxChars={settings.maxChars}
      placeholder={t.customPlaceholder(provider.name)}
      onSave={(content) => saveProvider(provider.id, 'custom', content)}
      onClose={closeEditor}
    />
  );
}
