import { useId } from 'react';

interface YouTrackLogoProps {
  size: number;
}

/**
 * Marca do YouTrack no padrão dos ícones de produto da JetBrains (quadrado preto com sigla e traço brancos
 * sobre o degradê do produto), adaptada ao formato circular dos ícones de integração. Desenhada em SVG
 * porque as bibliotecas de logos abertas não distribuem o símbolo do YouTrack.
 */
export function YouTrackLogo({ size }: YouTrackLogoProps) {
  const gradientId = useId();
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" role="img" aria-label="YouTrack" style={{ display: 'block', flexShrink: 0 }}>
      <defs>
        <linearGradient id={gradientId} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#07C3F2" />
          <stop offset="0.5" stopColor="#905CFB" />
          <stop offset="1" stopColor="#FF318C" />
        </linearGradient>
      </defs>
      <circle cx="16" cy="16" r="16" fill={`url(#${gradientId})`} />
      <rect x="7" y="7" width="18" height="18" fill="#000000" />
      <text x="9" y="15.6" fill="#FFFFFF" fontSize="8.4" fontWeight={700} fontFamily="'Segoe UI', Arial, sans-serif">
        YT
      </text>
      <rect x="9" y="20.6" width="7" height="1.6" fill="#FFFFFF" />
    </svg>
  );
}
