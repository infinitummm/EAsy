import React, { useMemo } from 'react';
import type { TftDeckUnit } from '../../shared/types';
import { buildHexBoardGrid, getUnitCostTheme } from '../../shared/tftMeta';

interface TftHexBoardProps {
  units: TftDeckUnit[];
  compact?: boolean;
}

/**
 * Tablero táctico 7x4 de TFT (ultraligero, cero blur, sin SVG pesados).
 * Fila superior = Primera línea (Frontline, cellY=4), fila inferior = Retaguardia (Backline, cellY=1).
 */
export const TftHexBoard: React.FC<TftHexBoardProps> = ({ units, compact = false }) => {
  const grid = useMemo(() => buildHexBoardGrid(units), [units]);

  return (
    <div
      className={`bg-[#030C22] border border-[#1C54C7]/80 ${
        compact ? 'p-2' : 'p-3'
      } select-none`}
    >
      <div className="flex items-center justify-between mb-1.5 px-0.5">
        <span className="text-[9px] font-mono font-bold uppercase tracking-widest text-[#7DA8D6]">
          FRONTLINE ▲
        </span>
        <span className="text-[9px] font-mono text-[#1CE8FF]/80 uppercase">
          TABLERO 7×4
        </span>
      </div>

      <div className={compact ? 'space-y-1' : 'space-y-1.5'}>
        {grid.map((row, rowIdx) => {
          // Desplazamiento hexagonal sutil en filas impares
          const offsetClass = rowIdx % 2 === 1 ? (compact ? 'pl-3' : 'pl-4') : '';
          return (
            <div key={rowIdx} className={`grid grid-cols-7 gap-1 ${offsetClass}`}>
              {row.map((unit, colIdx) => {
                if (!unit) {
                  return (
                    <div
                      key={`${rowIdx}-${colIdx}`}
                      className={`${
                        compact ? 'h-9' : 'h-12'
                      } bg-[#061536]/75 border border-[#13326E]/70 flex items-center justify-center`}
                    >
                      <span className="w-1 h-1 bg-[#1C54C7]/45 transform rotate-45" />
                    </div>
                  );
                }

                const costTheme = getUnitCostTheme(unit.cost);
                const stars = unit.starTier >= 3 ? '★★★' : unit.starTier === 2 ? '★★' : '';

                return (
                  <div
                    key={`${rowIdx}-${colIdx}-${unit.key}`}
                    title={`${unit.name} (${costTheme.label})${
                      unit.items.length > 0
                        ? ` • ${unit.items.map((i) => i.name).join(', ')}`
                        : ''
                    }`}
                    className={`relative ${
                      compact ? 'h-9' : 'h-12'
                    } bg-[#04153B] border-2 ${costTheme.border} overflow-hidden flex flex-col items-center justify-end`}
                  >
                    <img
                      src={unit.iconUrl}
                      alt={unit.name}
                      loading="lazy"
                      className="absolute inset-0 w-full h-full object-cover"
                      onError={(e) => {
                        (e.currentTarget as HTMLImageElement).style.opacity = '0';
                      }}
                    />
                    <div className="absolute inset-x-0 bottom-0 bg-[#030A1C]/88 px-0.5 py-[1px] text-center">
                      <div
                        className={`${
                          compact ? 'text-[8px]' : 'text-[9px]'
                        } font-bold text-white leading-tight truncate`}
                      >
                        {unit.name}
                      </div>
                    </div>

                    {stars && (
                      <div
                        className={`absolute top-0 left-0 right-0 text-center leading-none ${
                          unit.starTier >= 3 ? 'text-[#FFE277]' : 'text-[#E2E8F0]'
                        } ${compact ? 'text-[7px]' : 'text-[8px]'} font-black bg-[#030A1C]/75 py-[1px]`}
                      >
                        {stars}
                      </div>
                    )}

                    {unit.items.length > 0 && (
                      <div className="absolute top-0.5 right-0.5 flex flex-col gap-[1px]">
                        {unit.items.slice(0, 3).map((it, idx) => (
                          <img
                            key={`${it.key}-${idx}`}
                            src={it.iconUrl}
                            alt={it.name}
                            title={
                              it.composition.length > 0
                                ? `${it.name} (${it.composition.join(' + ')})`
                                : it.name
                            }
                            className={`${
                              compact ? 'w-2.5 h-2.5' : 'w-3.5 h-3.5'
                            } border border-[#030A1C] bg-[#061536]`}
                          />
                        ))}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          );
        })}
      </div>

      <div className="flex items-center justify-end mt-1 px-0.5">
        <span className="text-[9px] font-mono font-bold uppercase tracking-widest text-[#7DA8D6]">
          ▼ BACKLINE
        </span>
      </div>
    </div>
  );
};
