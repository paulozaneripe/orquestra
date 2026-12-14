import { useState } from 'react';

import { errorMessage } from '../utils/errors';

/** Envio de formulário: estado de salvando, erro devolvido pelo núcleo e `onDone` só quando a ação dá certo. */
export function useSubmission(onDone: () => void) {
  const [isSaving, setIsSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = async (action: () => Promise<void>) => {
    setIsSaving(true);
    setError(null);
    try {
      await action();
      onDone();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setIsSaving(false);
    }
  };
  return { isSaving, error, run };
}
