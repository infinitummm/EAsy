import React from 'react';
import type { LcuConnectionState, GameflowPhase } from '../../../shared/types';
import { formatGameflowPhase } from '../../../shared/constants';

interface P3rMoonHudProps {
  lcuState: LcuConnectionState;
  gameflow: GameflowPhase;
  displayPatch: string;
  autoAcceptEnabled: boolean;
  onToggleAutoAccept: () => void;
  updateAvailable?: boolean;
  updateVersion?: string;
  updating?: boolean;
  updateError?: string | null;
  onInstallUpdate?: () => void;
}

const WEEKDAYS_ES = ['DOM', 'LUN', 'MAR', 'MIÉ', 'JUE', 'VIE', 'SÁB'];

export const P3rMoonHud: React.FC<P3rMoonHudProps> = React.memo(({
  lcuState,
  gameflow,
  displayPatch,
  autoAcceptEnabled,
  onToggleAutoAccept,
  updateAvailable = false,
  updateVersion,
  updating = false,
  updateError = null,
  onInstallUpdate,
}) => {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, '0');
  const day = String(now.getDate()).padStart(2, '0');
  const weekday = WEEKDAYS_ES[now.getDay()] || 'LUN';

  const isConnected = lcuState === 'connected';
  const isInDraft = gameflow === 'ChampSelect' || gameflow === 'ReadyCheck';
  const phaseTag = gameflow === 'None' ? 'DARK HOUR' : formatGameflowPhase(gameflow).toUpperCase();

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 mb-5 pb-3.5 border-b-2 border-[#1C54C7]/60 select-none">
      {/* Izquierda: Cinta de Fecha P3R (blanco / negro / carmesí) + Luna */}
      <div className="flex items-center space-x-3">
        <div className="flex items-stretch transform -skew-x-[12deg] shadow-[4px_4px_0px_#020818]">
          {/* Bloque fecha blanco sólido */}
          <div className="bg-white text-[#031233] px-3.5 py-1.5 border-l-4 border-[#FF1E56] flex items-baseline space-x-1.5">
            <span className="transform skew-x-[12deg] inline-block text-lg font-black font-p3r leading-none">
              {month}/{day}
            </span>
            <span className="transform skew-x-[12deg] inline-block text-[11px] font-black font-p3r-head text-[#0B4CD6] tracking-widest">
              {weekday}
            </span>
          </div>

          {/* Slash carmesí divisor */}
          <div className="w-2 bg-[#FF1E56]" />

          {/* Bloque fase negro azabache */}
          <div className="bg-[#060911] border border-[#1C54C7] border-l-0 px-3 py-1.5 flex items-center space-x-2">
            <span
              className={`transform skew-x-[12deg] w-2 h-2 rotate-45 inline-block ${
                isInDraft ? 'bg-[#FFE277]' : isConnected ? 'bg-[#00F0A8]' : 'bg-[#1CE8FF]'
              }`}
            />
            <span className="transform skew-x-[12deg] inline-block text-[11px] font-mono font-bold text-[#C6F8FF] tracking-wider">
              {phaseTag}
            </span>
          </div>
        </div>

        {/* Luna P3R luminosa (SVG en capas, sin blur CSS) */}
        <div
          className="hidden sm:flex items-center space-x-2.5 bg-[#060911] border border-[#1C54C7] px-3 py-1.5 p3r-cut-tr shadow-[3px_3px_0px_#020818]"
          title={isConnected ? 'Enlace LCU activo' : 'Esperando cliente de LoL'}
        >
          <svg className="w-5 h-5" viewBox="0 0 28 28" fill="none">
            {/* Halo concéntrico estático sin blur */}
            <circle
              cx="14"
              cy="14"
              r="12"
              stroke={isInDraft ? '#FFE277' : '#1CE8FF'}
              strokeOpacity="0.28"
              strokeWidth="1.2"
              strokeDasharray="3 2"
            />
            <circle cx="14" cy="14" r="9" fill="#031233" stroke="#1CE8FF" strokeWidth="1.5" />
            {isConnected ? (
              <circle
                cx="14"
                cy="14"
                r="6.5"
                fill={isInDraft ? '#FFE277' : '#1CE8FF'}
              />
            ) : (
              <path
                d="M15.4 6.2A7.8 7.8 0 1 0 21.8 16.5 6.4 6.4 0 0 1 15.4 6.2z"
                fill="#FFE277"
              />
            )}
          </svg>
          <div className="leading-none">
            <span className="block text-[9px] font-mono text-[#7DA8D6] tracking-widest uppercase">
              LUNAR SYNC
            </span>
            <span
              className={`text-[10px] font-p3r-head font-black tracking-wider uppercase ${
                isInDraft ? 'text-[#FFE277]' : isConnected ? 'text-[#1CE8FF]' : 'text-white'
              }`}
            >
              {isConnected ? 'SEES ONLINE' : 'STANDBY'}
            </span>
          </div>
        </div>
      </div>

      {/* Derecha: Parche en vivo + Botón Auto-Accept 1-clic + Botón Actualizar */}
      <div className="flex flex-wrap items-center justify-end gap-2.5">
        <div className="bg-[#060911] border border-[#1CE8FF]/80 px-3 py-1.5 transform -skew-x-[10deg] text-[11px] font-mono font-black text-[#1CE8FF] shadow-[3px_3px_0px_#0B4CD6]">
          <span className="transform skew-x-[10deg] inline-flex items-center space-x-1.5">
            <span className="w-1.5 h-1.5 bg-[#FFE277] transform rotate-45 inline-block" />
            <span>PARCHE {displayPatch} • OP.GG LIVE</span>
          </span>
        </div>

        <button
          type="button"
          onClick={onToggleAutoAccept}
          title="Activar o desactivar Auto-Accept al instante"
          className={`px-3.5 py-1.5 border text-[11px] font-black uppercase tracking-wider transform -skew-x-[10deg] transition-colors cursor-pointer font-p3r-head shadow-[3px_3px_0px_#020818] ${
            autoAcceptEnabled
              ? 'bg-white border-white text-[#072B7A] hover:bg-[#E3FBFF] border-l-4 border-l-[#00E676]'
              : 'bg-[#060911] border-[#1C54C7] text-[#C6F8FF] hover:text-white hover:border-[#FF1E56] border-l-4 border-l-[#FF1E56]'
          }`}
        >
          <span className="transform skew-x-[10deg] inline-flex items-center space-x-1.5">
            <span
              className={`w-2 h-2 transform rotate-45 ${
                autoAcceptEnabled ? 'bg-[#00C853]' : 'bg-[#FF1E56]'
              }`}
            />
            <span>AUTO-ACCEPT: {autoAcceptEnabled ? 'ON' : 'OFF'}</span>
          </span>
        </button>

        {updateAvailable && (
          <button
            type="button"
            disabled={updating}
            onClick={onInstallUpdate}
            title={
              updateError
                ? `Error: ${updateError} — Click para reintentar`
                : `Descargar e instalar EAsy${updateVersion ? ` v${updateVersion}` : ''}`
            }
            className="px-3.5 py-1.5 border border-[#1CE8FF] hover:border-white border-l-4 border-l-[#FF1E56] bg-[#1CE8FF] hover:bg-white text-[#031233] text-[11px] font-black uppercase tracking-wider transform -skew-x-[10deg] transition-colors cursor-pointer font-p3r-head shadow-[3px_3px_0px_#020818] disabled:opacity-60 disabled:cursor-wait"
          >
            <span className="transform skew-x-[10deg] inline-flex items-center space-x-1.5">
              <span className="w-2 h-2 bg-[#FF1E56] transform rotate-45 animate-pulse inline-block" />
              <span>
                {updating
                  ? 'DESCARGANDO...'
                  : updateVersion
                    ? `CLICK PARA ACTUALIZAR (v${updateVersion})`
                    : 'CLICK PARA ACTUALIZAR'}
              </span>
            </span>
          </button>
        )}
      </div>
    </div>
  );
});
