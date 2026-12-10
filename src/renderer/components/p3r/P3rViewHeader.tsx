import React from 'react';
import { P3rBadge } from './P3rBadge';

interface P3rViewHeaderProps {
  kicker: string;
  title: string;
  subtitle?: string;
  ghostWord: string;
  artSrc?: string;
  badgeLabel?: string;
  badgeVariant?: 'green' | 'red' | 'blue' | 'yellow' | 'cyan' | 'neutral' | 'white' | 'crimson' | 'black';
  actions?: React.ReactNode;
}

export const P3rViewHeader: React.FC<P3rViewHeaderProps> = ({
  kicker,
  title,
  subtitle,
  ghostWord,
  artSrc,
  badgeLabel,
  badgeVariant = 'cyan',
  actions,
}) => {
  return (
    <div className="relative overflow-hidden bg-gradient-to-r from-[#031233] via-[#072B7A] to-[#0B4CD6] border-2 border-[#1CE8FF]/60 p3r-bevel p3r-shadow-hard-lg">
      {/* Barra diagonal carmesí P3R en esquina derecha */}
      <div
        className="absolute right-0 top-0 bottom-0 w-3 bg-[#FF1E56] pointer-events-none"
        aria-hidden="true"
      />

      {/* Palabra fantasma gigante estilo menú Persona 3 Reload */}
      <div
        className="absolute right-6 -bottom-5 text-6xl md:text-8xl font-black font-p3r uppercase text-white/[0.08] pointer-events-none select-none tracking-tighter leading-none"
        aria-hidden="true"
      >
        {ghostWord}
      </div>

      {/* Corte diagonal con ilustración P3R */}
      {artSrc && (
        <div
          className="absolute right-0 top-0 bottom-0 w-1/2 md:w-5/12 pointer-events-none opacity-45 md:opacity-80 mix-blend-screen"
          style={{
            clipPath: 'polygon(24% 0, 100% 0, 100% 100%, 0% 100%)',
          }}
        >
          <img
            src={artSrc}
            alt=""
            className="w-full h-full object-cover object-left"
          />
          <div className="absolute inset-0 bg-gradient-to-r from-[#072B7A] via-[#072B7A]/35 to-transparent" />
        </div>
      )}

      {/* Franja luminosa izquierda blanca + carmesí */}
      <div className="absolute left-0 top-0 bottom-0 w-2 bg-gradient-to-b from-white via-[#1CE8FF] to-[#FF1E56]" />

      <div className="absolute inset-0 p3r-hatch pointer-events-none opacity-60" />

      <div className="relative z-10 px-6 py-5 flex flex-col md:flex-row md:items-center justify-between gap-4">
        <div>
          <div className="flex flex-wrap items-center gap-2.5 mb-2.5">
            <span className="px-3 py-0.5 bg-white text-[#072B7A] text-[10px] font-black tracking-widest uppercase transform -skew-x-[12deg] font-p3r-head shadow-[3px_3px_0px_#FF1E56] border-l-4 border-[#FF1E56]">
              <span className="transform skew-x-[12deg] inline-block">{kicker}</span>
            </span>
            {badgeLabel && <P3rBadge label={badgeLabel} variant={badgeVariant} />}
          </div>

          <h1 className="text-3xl md:text-4xl font-black text-white tracking-wider font-p3r uppercase leading-none drop-shadow-[2px_2px_0px_rgba(3,18,51,0.9)]">
            {title}
          </h1>

          {subtitle && (
            <p className="text-xs text-[#C6F8FF]/90 mt-2 max-w-xl font-medium">
              {subtitle}
            </p>
          )}
        </div>

        {actions && <div className="relative z-20 flex flex-wrap items-center gap-2.5 shrink-0">{actions}</div>}
      </div>
    </div>
  );
};
