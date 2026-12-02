import React from 'react';
import { P3rBadge } from './P3rBadge';

interface P3rViewHeaderProps {
  kicker: string;
  title: string;
  subtitle?: string;
  ghostWord: string;
  artSrc?: string;
  badgeLabel?: string;
  badgeVariant?: 'green' | 'red' | 'blue' | 'yellow' | 'cyan' | 'neutral';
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
    <div className="relative overflow-hidden bg-[#05122B] border-2 border-[#184282] p3r-bevel p3r-shadow-hard-lg">
      {/* Palabra fantasma gigante estilo menú Persona 3 Reload */}
      <div
        className="absolute right-4 -bottom-5 text-6xl md:text-8xl font-black font-p3r uppercase text-[#0B5CFF]/15 pointer-events-none select-none tracking-tighter leading-none"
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
          <div className="absolute inset-0 bg-gradient-to-r from-[#05122B] via-[#05122B]/30 to-transparent" />
        </div>
      )}

      {/* Franja luminosa izquierda */}
      <div className="absolute left-0 top-0 bottom-0 w-1.5 bg-gradient-to-b from-[#1CE8FF] via-[#0B5CFF] to-[#1CE8FF]" />

      <div className="absolute inset-0 p3r-hatch pointer-events-none opacity-65" />

      <div className="relative z-10 px-6 py-5 flex flex-col md:flex-row md:items-center justify-between gap-4">
        <div>
          <div className="flex flex-wrap items-center gap-2 mb-2">
            <span className="px-2.5 py-0.5 bg-[#0B5CFF] text-white text-[10px] font-black tracking-widest uppercase transform -skew-x-10 font-p3r-head p3r-shadow-blue border-l-2 border-white">
              <span className="transform skew-x-10 inline-block">{kicker}</span>
            </span>
            {badgeLabel && <P3rBadge label={badgeLabel} variant={badgeVariant} />}
          </div>

          <h1 className="text-3xl md:text-4xl font-black text-white tracking-wider font-p3r uppercase leading-none">
            {title}
          </h1>

          {subtitle && (
            <p className="text-xs text-[#89A8CC] mt-1.5 max-w-xl font-medium">
              {subtitle}
            </p>
          )}
        </div>

        {actions && <div className="relative z-20 flex flex-wrap items-center gap-2.5 shrink-0">{actions}</div>}
      </div>
    </div>
  );
};
