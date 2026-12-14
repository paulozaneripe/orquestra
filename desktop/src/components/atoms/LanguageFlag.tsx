import { useId } from 'react';

import type { Locale } from '../../i18n';

interface LanguageFlagProps {
  locale: Locale;
  /** Largura em px; a altura segue a proporção da bandeira desenhada (20 x 13). */
  width?: number;
}

/** Listras vermelhas da bandeira dos Estados Unidos: as 7 de cima a baixo, uma sim, outra não, entre as 13. */
const US_RED_STRIPES = Array.from({ length: 7 }, (_, index) => index * 2);

/**
 * Bandeira do país de cada idioma, desenhada aqui: o Windows não tem emoji de bandeira (mostra só as letras "BR").
 * Simplificada para o tamanho de ícone, sem estrelas nem faixa.
 */
export function LanguageFlag({ locale, width = 18 }: LanguageFlagProps) {
  const clipId = useId();
  return (
    <svg width={width} height={(width * 13) / 20} viewBox="0 0 20 13" aria-hidden style={{ display: 'block', flexShrink: 0 }}>
      <clipPath id={clipId}>
        <rect width="20" height="13" rx="2" />
      </clipPath>
      <g clipPath={`url(#${clipId})`}>
        {locale === 'pt-BR' ? (
          <>
            <rect width="20" height="13" fill="#229E45" />
            <path d="M10 1.6 18.2 6.5 10 11.4 1.8 6.5Z" fill="#F8E509" />
            <circle cx="10" cy="6.5" r="2.9" fill="#2B49A3" />
          </>
        ) : (
          <>
            <rect width="20" height="13" fill="#FFFFFF" />
            {US_RED_STRIPES.map((y) => (
              <rect key={y} y={y} width="20" height="1" fill="#B22234" />
            ))}
            <rect width="8.5" height="7" fill="#3C3B6E" />
          </>
        )}
        <rect width="20" height="13" rx="2" fill="none" stroke="rgba(0, 0, 0, 0.25)" strokeWidth="0.6" />
      </g>
    </svg>
  );
}
