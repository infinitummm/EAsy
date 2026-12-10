import React from 'react';

interface P3rWaterBackdropProps {
  ecoMode?: boolean;
}

/**
 * Fondo subacuático luminoso inspirado en el menú de Persona 3 Reload.
 * Solo CSS/SVG estático GPU-friendly: cero bucles JS y cero filtros blur.
 */
export const P3rWaterBackdrop: React.FC<P3rWaterBackdropProps> = React.memo(({ ecoMode = false }) => {
  if (ecoMode) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 pointer-events-none overflow-hidden z-0 select-none p3r-bg-cerulean"
      aria-hidden="true"
    >
      {/* Cuadrícula táctica sutil */}
      <div className="absolute inset-0 p3r-grid-overlay opacity-70" />

      {/* Caústicas subacuáticas estáticas + haces de luz diagonales + arco orbital */}
      <svg
        className="absolute inset-0 w-full h-full"
        viewBox="0 0 1440 900"
        preserveAspectRatio="xMidYMid slice"
      >
        <defs>
          <linearGradient id="p3rShaftPrimary" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.16" />
            <stop offset="45%" stopColor="#1CE8FF" stopOpacity="0.12" />
            <stop offset="100%" stopColor="#072B7A" stopOpacity="0" />
          </linearGradient>
          <linearGradient id="p3rShaftSecondary" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#1CE8FF" stopOpacity="0.18" />
            <stop offset="100%" stopColor="#031233" stopOpacity="0" />
          </linearGradient>
          <linearGradient id="p3rCausticStroke" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#1CE8FF" stopOpacity="0" />
            <stop offset="35%" stopColor="#1CE8FF" stopOpacity="0.22" />
            <stop offset="70%" stopColor="#FFFFFF" stopOpacity="0.14" />
            <stop offset="100%" stopColor="#0B4CD6" stopOpacity="0" />
          </linearGradient>
        </defs>

        {/* Haces diagonales de luz subacuática */}
        <polygon points="620,0 870,0 440,900 190,900" fill="url(#p3rShaftSecondary)" />
        <polygon points="940,0 1160,0 730,900 510,900" fill="url(#p3rShaftPrimary)" />
        <polygon points="1220,0 1310,0 880,900 790,900" fill="#1CE8FF" fillOpacity="0.06" />

        {/* Arco orbital gigante estilo Dark Hour / reloj Tartarus */}
        <g opacity="0.22">
          <circle
            cx="1210"
            cy="210"
            r="390"
            fill="none"
            stroke="#1CE8FF"
            strokeWidth="1.5"
            strokeDasharray="10 8"
          />
          <circle
            cx="1210"
            cy="210"
            r="348"
            fill="none"
            stroke="#FFFFFF"
            strokeOpacity="0.55"
            strokeWidth="1"
          />
          <circle
            cx="1210"
            cy="210"
            r="438"
            fill="none"
            stroke="#0B4CD6"
            strokeWidth="2"
            strokeDasharray="32 18"
          />
        </g>

        {/* Ondas cáusticas subacuáticas estáticas */}
        <path
          d="M-40 620 C 240 540, 480 690, 790 610 C 1060 540, 1260 650, 1500 580"
          fill="none"
          stroke="url(#p3rCausticStroke)"
          strokeWidth="2.5"
        />
        <path
          d="M-60 675 C 210 615, 510 740, 820 665 C 1100 598, 1290 700, 1510 635"
          fill="none"
          stroke="url(#p3rCausticStroke)"
          strokeWidth="1.5"
          opacity="0.7"
        />
        <path
          d="M120 140 C 390 85, 650 185, 950 120 C 1180 70, 1340 140, 1480 105"
          fill="none"
          stroke="url(#p3rCausticStroke)"
          strokeWidth="1.5"
          opacity="0.65"
        />

        {/* Fragmentos geométricos P3R */}
        <polygon points="1180,105 1235,76 1218,142" fill="#1CE8FF" fillOpacity="0.16" />
        <polygon points="990,720 1060,692 1028,760" fill="#FFFFFF" fillOpacity="0.1" />
        <polygon points="410,775 450,745 440,805" fill="#1CE8FF" fillOpacity="0.14" />
      </svg>
    </div>
  );
});
