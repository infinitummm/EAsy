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
  appVersion = 'v2.2.1',
}) => {
  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#020A1F]/90 p-4">
      <div className="w-full max-w-md bg-[#04153B] border-2 border-[#1CE8FF] p3r-bevel p3r-shadow-cyan p-6 relative overflow-hidden">
        <div className="absolute left-0 top-0 bottom-0 w-1.5 bg-[#FF1E56]" aria-hidden="true" />
        <div
          className="absolute right-3 -bottom-4 text-6xl font-black font-p3r uppercase text-white/[0.06] pointer-events-none select-none"
          aria-hidden="true"
        >
          SEES
        </div>

        <div className="flex items-start justify-between mb-5 relative z-10 pl-1">
          <div className="flex items-center space-x-3">
            <div className="w-10 h-10 bg-white text-[#072B7A] p3r-bevel-sm flex items-center justify-center font-p3r font-black text-xl shadow-[3px_3px_0px_#FF1E56]">
              EA
            </div>
            <div>
              <div className="flex items-center space-x-2">
                <h2 className="font-p3r font-black text-2xl text-white tracking-wider">EAsy</h2>
                <P3rBadge label={appVersion} variant="white" />
              </div>
              <p className="text-[11px] font-mono text-[#C6F8FF]/85 mt-0.5">
                Asistente Táctico LoL • Parche 26.24 (P3R Edition)
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="text-[#C6F8FF] hover:text-[#FF1E56] p-1 cursor-pointer transition-colors"
            aria-label="Cerrar Acerca de"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <div className="space-y-3 text-xs text-[#C6F8FF] relative z-10 pl-1">
          <div className="bg-[#031233] border border-[#1C54C7] p-3.5 p3r-cut-tr flex items-start space-x-3">
            <Zap className="w-4 h-4 text-[#1CE8FF] shrink-0 mt-0.5" />
            <div>
              <strong className="text-white block uppercase font-p3r-head">
                Sincronización LCU y OP.GG Live
              </strong>
              <span className="text-[#92B8E6]">
                Auto-Accept con variación humana, Auto-Pick/Ban por rol y páginas de runas/builds oficiales del parche 26.24 en 1 clic.
              </span>
            </div>
          </div>

          <div className="bg-[#031233] border border-[#1C54C7] p-3.5 p3r-cut-tr flex items-start space-x-3">
            <Cpu className="w-4 h-4 text-[#00F0A8] shrink-0 mt-0.5" />
            <div>
              <strong className="text-white block uppercase font-p3r-head">
                Motor Tauri + Modo Ultra-Ligero
              </strong>
              <span className="text-[#92B8E6]">
                Sin procesos PowerShell cuando LoL está cerrado, caché SQLite WAL y captura OCR activada únicamente dentro de Arena / ARAM Caos.
              </span>
            </div>
          </div>

          <div className="bg-[#031233] border border-[#1C54C7] p-3.5 p3r-cut-tr flex items-start space-x-3">
            <ShieldCheck className="w-4 h-4 text-[#FFE277] shrink-0 mt-0.5" />
            <div>
              <strong className="text-white block uppercase font-p3r-head">
                100% Seguro &amp; Transparente
              </strong>
              <span className="text-[#92B8E6]">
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
