import React from 'react';
import type { LcuConnectionState, GameflowPhase } from '../../../shared/types';
import { formatGameflowPhase } from '../../../shared/constants';

interface P3rMoonHudProps {
  lcuState: LcuConnectionState;
  gameflow: GameflowPhase;
  displayPatch: string;
  autoAcceptEnabled: boolean;
  onToggleAutoAccept: () => void;
}

const WEEKDAYS_ES = ['DOM', 'LUN', 'MAR', 'MIÉ', 'JUE', 'VIE', 'SÁB'];

export const P3rMoonHud: React.FC<P3rMoonHudProps> = React.memo(({
  lcuState,
  gameflow,
  displayPatch,
  autoAcceptEnabled,
  onToggleAutoAccept,
}) => {
  const now = new Date();
  const month = now.getMonth() + 1;
  const day = now.getDate();
  const weekday = WEEKDAYS_ES[now.getDay()] || 'LUN';

  const isConnected = lcuState === 'connected';
  const isInDraft = gameflow === 'ChampSelect' || gameflow === 'ReadyCheck';
  const phaseTag = gameflow === 'None' ? 'DARK HOUR' : formatGameflowPhase(gameflow).toUpperCase();

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 mb-5 pb-3 border-b border-[#184282]/70 select-none">
      {/* Izquierda: Fecha y Fase estilo Calendario Persona 3 Reload */}
      <div className="flex items-center space-x-3">
        <div className="bg-[#061430] border-2 border-[#184282] px-3.5 py-1.5 transform -skew-x-10 p3r-shadow-blue flex items-center space-x-3">
          <div className="transform skew-x-10 flex items-baseline space-x-1.5">
            <span className="text-lg font-black font-p3r text-white leading-none">
              {month}/{day}
            </span>
            <span className="text-[11px] font-black font-p3r-head text-[#1CE8FF] tracking-widest">
              {weekday}
            </span>
          </div>
          <span className="transform skew-x-10 h-4 w-[1.5px] bg-[#184282]" />
          <div className="transform skew-x-10 flex items-center space-x-1.5">
            <span
              className={`w-2 h-2 transform rotate-45 ${
                isInDraft ? 'bg-[#FFE277]' : isConnected ? 'bg-[#00E676]' : 'bg-[#1CE8FF]'
              }`}
            />
            <span className="text-[11px] font-mono font-bold text-[#C6F8FF] tracking-wider">
              {phaseTag}
            </span>
          </div>
        </div>

        {/* Luna P3R */}
        <div
          className="hidden sm:flex items-center space-x-2 bg-[#040E24] border border-[#184282] px-3 py-1.5 p3r-cut-tr"
          title={isConnected ? 'Enlace LCU activo' : 'Esperando cliente de LoL'}
        >
          <svg className="w-4 h-4" viewBox="0 0 24 24" fill="none">
            <circle cx="12" cy="12" r="9" fill="#0B1E42" stroke="#1CE8FF" strokeWidth="1.5" />
            <path
              d={isConnected ? 'M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z' : 'M13.5 3.2A9 9 0 1 0 20.8 14 7 7 0 0 1 13.5 3.2z'}
              fill={isInDraft ? '#FFE277' : isConnected ? '#1CE8FF' : '#4E6B90'}
            />
          </svg>
          <span className="text-[10px] font-mono font-bold text-[#89A8CC] uppercase tracking-wider">
            {isConnected ? 'SEES ONLINE' : 'STANDBY'}
          </span>
        </div>
      </div>

      {/* Derecha: Parche en vivo y Toggle rápido Auto-Accept */}
      <div className="flex items-center space-x-2.5">
        <div className="bg-[#061430] border border-[#1CE8FF]/50 px-3 py-1 transform -skew-x-10 text-[11px] font-mono font-black text-[#1CE8FF]">
          <span className="transform skew-x-10 inline-block">
            PARCHE {displayPatch} • OP.GG LIVE
          </span>
        </div>

        <button
          type="button"
          onClick={onToggleAutoAccept}
          title="Activar o desactivar Auto-Accept al instante"
          className={`px-3 py-1 border text-[11px] font-black uppercase tracking-wider transform -skew-x-10 transition cursor-pointer font-p3r-head ${
            autoAcceptEnabled
              ? 'bg-[#00E676]/15 border-[#00E676] text-[#00E676] hover:bg-[#00E676]/25'
              : 'bg-[#061430] border-[#184282] text-[#89A8CC] hover:text-white hover:border-[#1CE8FF]'
          }`}
        >
          <span className="transform skew-x-10 inline-flex items-center space-x-1.5">
            <span className={`w-1.5 h-1.5 rounded-full ${autoAcceptEnabled ? 'bg-[#00E676]' : 'bg-[#4E6B90]'}`} />
            <span>AUTO-ACCEPT: {autoAcceptEnabled ? 'ON' : 'OFF'}</span>
          </span>
        </button>
      </div>
    </div>
  );
});
