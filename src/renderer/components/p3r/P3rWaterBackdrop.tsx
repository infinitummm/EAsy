import React from 'react';

interface P3rWaterBackdropProps {
  ecoMode?: boolean;
}

/**
 * Fondo geométrico subacuático ligero inspirado en el menú de Persona 3 Reload.
 * Cero JavaScript en bucle y cero filtros blur: solo SVG estático/GPU-friendly.
 */
export const P3rWaterBackdrop: React.FC<P3rWaterBackdropProps> = React.memo(({ ecoMode = false }) => {
  if (ecoMode) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 pointer-events-none overflow-hidden z-0 select-none"
      aria-hidden="true"
    >
      {/* Cuadrícula táctica Dark Hour */}
      <div className="absolute inset-0 p3r-grid-overlay opacity-75" />

      {/* Bandas diagonales características del menú principal de P3R */}
      <svg
        className="absolute right-0 top-0 h-full w-3/4 opacity-25"
        viewBox="0 0 1000 800"
        preserveAspectRatio="none"
      >
        <defs>
          <linearGradient id="p3rBeamA" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#1CE8FF" stopOpacity="0.28" />
            <stop offset="100%" stopColor="#0B5CFF" stopOpacity="0.02" />
          </linearGradient>
          <linearGradient id="p3rBeamB" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#0B5CFF" stopOpacity="0.32" />
            <stop offset="100%" stopColor="#020A1B" stopOpacity="0" />
          </linearGradient>
        </defs>
        <polygon points="360,0 640,0 320,800 40,800" fill="url(#p3rBeamB)" />
        <polygon points="690,0 850,0 530,800 370,800" fill="url(#p3rBeamA)" />
        <polygon points="885,0 930,0 610,800 565,800" fill="#1CE8FF" fillOpacity="0.1" />
        {/* Fragmentos triangulares flotantes */}
        <polygon points="860,120 915,90 900,155" fill="#1CE8FF" fillOpacity="0.25" />
        <polygon points="750,610 815,585 785,650" fill="#0B5CFF" fillOpacity="0.35" />
        <polygon points="480,680 515,655 505,705" fill="#1CE8FF" fillOpacity="0.18" />
      </svg>
    </div>
  );
});
