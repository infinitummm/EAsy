import React from 'react';
import { X, Sword, BookOpen, Settings, Sparkles } from 'lucide-react';
import { P3rButton } from './p3r/P3rButton';
import { P3rBadge } from './p3r/P3rBadge';

interface OnboardingModalProps {
  isOpen: boolean;
  onClose: () => void;
  onGoToSettings?: () => void;
}

export const OnboardingModal: React.FC<OnboardingModalProps> = ({
  isOpen,
  onClose,
  onGoToSettings,
}) => {
  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#020A1F]/90 p-4">
      <div className="w-full max-w-lg bg-[#04153B] border-2 border-[#1CE8FF] p3r-bevel p3r-shadow-cyan p-6 relative overflow-hidden">
        <div className="absolute left-0 top-0 bottom-0 w-1.5 bg-[#FF1E56]" aria-hidden="true" />
        <div
          className="absolute right-4 -bottom-4 text-7xl font-black font-p3r uppercase text-white/[0.06] pointer-events-none select-none"
          aria-hidden="true"
        >
          START
        </div>

        <div className="flex items-start justify-between mb-5 relative z-10 pl-1">
          <div>
            <div className="flex items-center space-x-2 mb-1.5">
              <P3rBadge label="BIENVENIDO A EAsy 2.0" variant="white" />
              <P3rBadge label="PARCHE 26.24" variant="crimson" />
            </div>
            <h2 className="font-p3r font-black text-2xl text-white uppercase tracking-wider">
              GUÍA TÁCTICA RÁPIDA
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="text-[#C6F8FF] hover:text-[#FF1E56] p-1 cursor-pointer transition-colors"
            aria-label="Cerrar guía"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <div className="space-y-3 text-xs relative z-10 pl-1">
          <div className="bg-[#031233] border border-[#1C54C7] p-3.5 p3r-cut-tr flex items-start space-x-3">
            <Sword className="w-5 h-5 text-[#1CE8FF] shrink-0 mt-0.5" />
            <div>
              <h3 className="font-p3r font-black text-sm text-white uppercase">
                1. Auto-Accept, Picks y Bans por Rol
              </h3>
              <p className="text-[#92B8E6] mt-0.5">
                Configura tus campeones preferidos, de respaldo y bloqueos prioritarios por línea. EAsy los ejecuta automáticamente cuando llega tu turno.
              </p>
            </div>
          </div>

          <div className="bg-[#031233] border border-[#1C54C7] p-3.5 p3r-cut-tr flex items-start space-x-3">
            <BookOpen className="w-5 h-5 text-[#FFE277] shrink-0 mt-0.5" />
            <div>
              <h3 className="font-p3r font-black text-sm text-white uppercase">
                2. Runas y Builds en Vivo (OP.GG 26.24)
              </h3>
              <p className="text-[#92B8E6] mt-0.5">
                Al fijar campeón, consulta variantes reales de OP.GG y envía runas e items directo al cliente con un clic.
              </p>
            </div>
          </div>

          <div className="bg-[#031233] border border-[#1C54C7] p-3.5 p3r-cut-tr flex items-start space-x-3">
            <Sparkles className="w-5 h-5 text-[#00F0A8] shrink-0 mt-0.5" />
            <div>
              <h3 className="font-p3r font-black text-sm text-white uppercase">
                3. Consumo Mínimo + Overlay Arena/ARAM
              </h3>
              <p className="text-[#92B8E6] mt-0.5">
                En <strong>Ajustes</strong> puedes activar el <em>Modo Ultra-Ligero</em> para PC modestos o alternar el overlay in-game con <kbd className="px-1 bg-[#060911] border border-[#1C54C7] text-[#1CE8FF]">Ctrl+Shift+O</kbd>.
              </p>
            </div>
          </div>
        </div>

        <div className="mt-6 flex flex-wrap items-center justify-end gap-3 relative z-10">
          {onGoToSettings && (
            <P3rButton
              variant="secondary"
              size="md"
              icon={<Settings className="w-4 h-4" />}
              onClick={onGoToSettings}
            >
              CONFIGURAR ROLES
            </P3rButton>
          )}
          <P3rButton variant="cyan" size="md" onClick={onClose}>
            EMPEZAR AHORA
          </P3rButton>
        </div>
      </div>
    </div>
  );
};
