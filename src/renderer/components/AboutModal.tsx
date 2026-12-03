import React from 'react';
import { X, Zap, ShieldCheck, Cpu } from 'lucide-react';
import { P3rButton } from './p3r/P3rButton';
import { P3rBadge } from './p3r/P3rBadge';

interface AboutModalProps {
  isOpen: boolean;
  onClose: () => void;
  appVersion?: string;
}

export const AboutModal: React.FC<AboutModalProps> = ({
  isOpen,
  onClose,
  appVersion = 'v2.1.0',
}) => {
  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#020A1B]/85 p-4">
      <div className="w-full max-w-md bg-[#061430] border-2 border-[#1CE8FF] p3r-bevel p3r-shadow-cyan p-6 relative overflow-hidden">
        <div
          className="absolute right-3 -bottom-4 text-6xl font-black font-p3r uppercase text-[#0B5CFF]/15 pointer-events-none select-none"
          aria-hidden="true"
        >
          SEES
        </div>

        <div className="flex items-start justify-between mb-4 relative z-10">
          <div className="flex items-center space-x-3">
            <div className="w-10 h-10 bg-[#1CE8FF] text-[#020A1B] p3r-bevel-sm flex items-center justify-center font-p3r font-black text-xl">
              EA
            </div>
            <div>
              <div className="flex items-center space-x-2">
                <h2 className="font-p3r font-black text-2xl text-white tracking-wider">EAsy</h2>
                <P3rBadge label={appVersion} variant="cyan" />
              </div>
              <p className="text-[11px] font-mono text-[#7DA8D6]">
                Asistente Táctico LoL • Parche 26.23 (P3R Edition)
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="text-[#7DA8D6] hover:text-white p-1 cursor-pointer"
            aria-label="Cerrar Acerca de"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <div className="space-y-3 text-xs text-[#C6F8FF] relative z-10">
          <div className="bg-[#020A1B] border border-[#184282] p-3 p3r-cut-tr flex items-start space-x-2.5">
            <Zap className="w-4 h-4 text-[#1CE8FF] shrink-0 mt-0.5" />
            <div>
              <strong className="text-white block uppercase font-p3r-head">
                Sincronización LCU y OP.GG Live
              </strong>
              <span className="text-[#7DA8D6]">
                Auto-Accept con variación humana, Auto-Pick/Ban por rol y páginas de runas/builds oficiales del parche 26.23 en 1 clic.
              </span>
            </div>
          </div>

          <div className="bg-[#020A1B] border border-[#184282] p-3 p3r-cut-tr flex items-start space-x-2.5">
            <Cpu className="w-4 h-4 text-[#00F0A8] shrink-0 mt-0.5" />
            <div>
              <strong className="text-white block uppercase font-p3r-head">
                Motor Tauri + Modo Ultra-Ligero
              </strong>
              <span className="text-[#7DA8D6]">
                Sin procesos PowerShell cuando LoL está cerrado, caché SQLite WAL y captura OCR activada únicamente dentro de Arena / ARAM Caos.
              </span>
            </div>
          </div>

          <div className="bg-[#020A1B] border border-[#184282] p-3 p3r-cut-tr flex items-start space-x-2.5">
            <ShieldCheck className="w-4 h-4 text-[#FFD836] shrink-0 mt-0.5" />
            <div>
              <strong className="text-white block uppercase font-p3r-head">
                100% Seguro &amp; Transparente
              </strong>
              <span className="text-[#7DA8D6]">
                Usa exclusivamente la API oficial local del cliente (LCU) y GameCfg sin inyecciones externas.
              </span>
            </div>
          </div>
        </div>

        <div className="mt-5 flex justify-end relative z-10">
          <P3rButton variant="cyan" size="md" onClick={onClose}>
            ENTENDIDO
          </P3rButton>
        </div>
      </div>
    </div>
  );
};
