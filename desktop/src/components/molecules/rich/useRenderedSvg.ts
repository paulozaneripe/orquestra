import { useEffect, useState } from 'react';

import { errorMessage } from '../../../utils/errors';

/** Gera o SVG de um diagrama de forma assíncrona; refaz quando o código ou o tema mudam. */
export function useRenderedSvg(render: () => Promise<string>, deps: unknown[]) {
  const [svg, setSvg] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let isCurrent = true;
    setError(null);
    render()
      .then((result) => isCurrent && setSvg(result))
      .catch((cause) => isCurrent && setError(errorMessage(cause)));
    return () => {
      isCurrent = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);

  return { svg, error };
}
