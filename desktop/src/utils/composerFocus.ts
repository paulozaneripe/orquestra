/** Quadros que o foco espera o campo de mensagem aceitar (ele é montado de novo ou sai de `inert` depois do redesenho). */
const FOCUS_ATTEMPTS = 20;

/** Põe o foco no campo de mensagem da conversa aberta (atalho Ctrl+L, "Solicitar ajuste"...). */
export function focusComposer(attempt = 0) {
  requestAnimationFrame(() => {
    const input = document.querySelector<HTMLTextAreaElement>('[data-testid="composer-input"]');
    input?.focus();
    if (document.activeElement !== input && attempt < FOCUS_ATTEMPTS) focusComposer(attempt + 1);
  });
}
