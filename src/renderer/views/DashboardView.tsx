import React, { useState, useEffect } from 'react';
import {
  CheckCircle2,
  XCircle,
  Clock,
  Shield,
  Zap,
  Monitor,
  Layers,
  Eye,
  Sword,
  BookOpen,
  User,
  Settings,
  Cpu,
  AlertTriangle,
  ArrowUpRight,
} from 'lucide-react';
import type { LcuConnectionState, GameflowPhase, TipoModo } from '../../shared/types';
import { formatGameflowPhase } from '../../shared/constants';
import { P3rViewHeader } from '../components/p3r/P3rViewHeader';
import { P3rButton } from '../components/p3r/P3rButton';
import { P3rBadge } from '../components/p3r/P3rBadge';
import char1Img from '../../assets/p3r/char1.png';

interface DashboardViewProps {
  lcuState: LcuConnectionState;
  gameflow: GameflowPhase;
  autoAcceptEnabled: boolean;
  autoAcceptDelay: number;
  displayPatch?: string;
  overlayEnabled?: boolean;
  lowResourceMode?: boolean;
  onToggleAutoAccept: () => void;
  onChangeDelay: (seconds: number) => void;
  onToggleOverlayEnabled?: (enabled: boolean) => void;
  onToggleLowResourceMode?: (enabled: boolean) => void;
  onNavigate?: (tab: 'dashboard' | 'champ-select' | 'matchup' | 'profile' | 'settings') => void;
}

const DELAY_PRESETS = [0, 1, 2, 3, 5];

export const DashboardView: React.FC<DashboardViewProps> = ({
  lcuState,
  gameflow,
  autoAcceptEnabled,
  autoAcceptDelay,
  displayPatch = '26.24',
  overlayEnabled = true,
  lowResourceMode = false,
  onToggleAutoAccept,
  onChangeDelay,
  onToggleOverlayEnabled,
  onToggleLowResourceMode,
  onNavigate,
}) => {
  const [borderlessStatus, setBorderlessStatus] = useState<{
    isBorderless: boolean;
    windowMode: number;
    configPath: string;
  } | null>(null);
  const [applyingBorderless, setApplyingBorderless] = useState(false);
  const [activeGameMode, setActiveGameMode] = useState<TipoModo | null>(null);
  const [overlayMsg, setOverlayMsg] = useState<string | null>(null);

  useEffect(() => {
    const api = window.api;
    if (!api) return;

    api.checkBorderless?.().then(setBorderlessStatus).catch(() => {});
    api.getGameMode?.().then(setActiveGameMode).catch(() => {});

    const unsubMode = api.onGameModeChanged?.((mode) => {
      setActiveGameMode(mode);
    });

    return () => {
      if (typeof unsubMode === 'function') unsubMode();
    };
  }, []);

  const handleApplyBorderless = async () => {
    if (!window.api?.applyBorderless) return;
    setApplyingBorderless(true);
    setOverlayMsg(null);
    try {
      const res = await window.api.applyBorderless();
      if (res.success) {
        setBorderlessStatus((prev) => ({
          isBorderless: true,
          windowMode: 2,
          configPath: res.configPath || prev?.configPath || 'game.cfg',
        }));
        setOverlayMsg('Modo Sin Bordes aplicado correctamente en game.cfg.');
      }
    } catch {
      setOverlayMsg('No se pudo modificar game.cfg automáticamente.');
    } finally {
      setApplyingBorderless(false);
    }
  };

  const handleToggleOverlayPreview = async () => {
    if (!window.api?.overlayToggle) return;
    try {
      const res = await window.api.overlayToggle();
      setOverlayMsg(
        res.visible
          ? 'Overlay activado en pantalla (Ctrl+Shift+O para alternar).'
          : 'Overlay ocultado.'
      );
    } catch {
      setOverlayMsg('Overlay disponible dentro de partidas LoL en curso.');
    }
  };

  const isConnected = lcuState === 'connected';
  const isConnecting = lcuState === 'connecting';

  const quickModules: Array<{
    id: 'champ-select' | 'matchup' | 'profile' | 'settings';
    num: string;
    title: string;
    desc: string;
    tag: string;
    icon: React.FC<{ className?: string }>;
    accent: string;
  }> = [
    {
      id: 'champ-select',
      num: '02',
      title: 'Draft & Auto-Pick',
      desc: 'Counters OP.GG en vivo, hover y lock automático por rol.',
      tag: gameflow === 'ChampSelect' ? 'EN CURSO' : 'LISTO',
      icon: Sword,
      accent: 'border-[#1CE8FF]/70 hover:border-white',
    },
    {
      id: 'matchup',
      num: '03',
      title: 'Meta & Runas OP.GG',
      desc: `Parche ${displayPatch} actualizado con builds, órdenes e items.`,
      tag: `PARCHE ${displayPatch}`,
      icon: BookOpen,
      accent: 'border-[#1C54C7] hover:border-[#1CE8FF]',
    },
    {
      id: 'profile',
      num: '04',
      title: 'Perfil de Invocador',
      desc: 'Rango, maestrías e historial de partidas con objetos.',
      tag: 'SYNC LCU',
      icon: User,
      accent: 'border-[#1C54C7] hover:border-[#1CE8FF]',
    },
    {
      id: 'settings',
      num: '05',
      title: 'Preferencias & Eco',
      desc: 'Prioridad de campeones, hechizos D/F y modo ultra-ligero.',
      tag: lowResourceMode ? 'ECO ACTIVO' : 'CONFIG',
      icon: Settings,
      accent: 'border-[#1C54C7] hover:border-[#1CE8FF]',
    },
  ];

  return (
    <div className="space-y-6 animate-p3r-wipe">
      <P3rViewHeader
        kicker="S.E.E.S. COMANDO"
        title="PANEL TÁCTICO"
        subtitle="Supervisión en tiempo real del cliente LCU, auto-aceptación humana, meta OP.GG y asistencia in-game."
        ghostWord="COMMAND"
        artSrc={char1Img}
        badgeLabel={isConnected ? 'LCU ONLINE' : isConnecting ? 'ENLAZANDO' : 'EN ESPERA'}
        badgeVariant={isConnected ? 'green' : isConnecting ? 'blue' : 'yellow'}
        actions={
          onNavigate && (
            <P3rButton
              variant="cyan"
              size="md"
              icon={<Sword className="w-4 h-4" />}
              onClick={() => onNavigate('champ-select')}
            >
              IR A SELECCIÓN
            </P3rButton>
          )
        }
      />

      {/* Fila Principal de Telemetría (3 tarjetas P3R ordenadas) */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        {/* Tarjeta 1: Enlace Cliente LoL */}
        <div className="p3r-card p3r-bevel p3r-shadow-hard p-5 relative overflow-hidden">
          <div
            className={`absolute top-0 left-0 right-0 h-1 ${
              isConnected ? 'bg-[#00F0A8]' : isConnecting ? 'bg-[#FFE277]' : 'bg-[#FF1E56]'
            }`}
          />
          <div className="flex items-center justify-between mb-3">
            <span className="px-2 py-0.5 bg-white text-[#072B7A] text-[10px] font-p3r-head font-black uppercase tracking-widest transform -skew-x-[10deg]">
              <span className="transform skew-x-[10deg] inline-block">ENLACE LCU</span>
            </span>
            {isConnected ? (
              <CheckCircle2 className="w-5 h-5 text-[#00F0A8]" />
            ) : (
              <XCircle className="w-5 h-5 text-[#FF1E56]" />
            )}
          </div>
          <div className="text-2xl font-p3r font-black uppercase tracking-wider text-white">
            {isConnected ? 'CONECTADO' : isConnecting ? 'CONECTANDO...' : 'SIN CLIENTE'}
          </div>
          <p className="text-xs text-[#C6F8FF]/80 mt-2 font-mono">
            {isConnected
              ? 'Escucha pasiva activa vía lockfile local.'
              : 'Modo reposo ultra-ligero (0 procesos PowerShell).'}
          </p>
        </div>

        {/* Tarjeta 2: Fase y Parche */}
        <div className="p3r-card p3r-bevel p3r-shadow-hard p-5 relative overflow-hidden">
          <div className="absolute top-0 left-0 right-0 h-1 bg-[#1CE8FF]" />
          <div className="flex items-center justify-between mb-3">
            <span className="px-2 py-0.5 bg-white text-[#072B7A] text-[10px] font-p3r-head font-black uppercase tracking-widest transform -skew-x-[10deg]">
              <span className="transform skew-x-[10deg] inline-block">FASE / META</span>
            </span>
            <Shield className="w-5 h-5 text-[#1CE8FF]" />
          </div>
          <div className="text-2xl font-p3r font-black uppercase tracking-wider text-[#1CE8FF] truncate">
            {formatGameflowPhase(gameflow)}
          </div>
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
            <P3rBadge label={`OP.GG PARCHE ${displayPatch}`} variant="black" />
            {activeGameMode && (
              <P3rBadge
                label={activeGameMode === 'arena' ? 'ARENA' : 'ARAM CAOS'}
                variant="yellow"
              />
            )}
          </div>
        </div>

        {/* Tarjeta 3: Perfil de Rendimiento */}
        <div className="p3r-card p3r-bevel p3r-shadow-hard p-5 relative overflow-hidden flex flex-col justify-between">
          <div
            className={`absolute top-0 left-0 right-0 h-1 ${
              lowResourceMode ? 'bg-[#00F0A8]' : 'bg-[#FFE277]'
            }`}
          />
          <div>
            <div className="flex items-center justify-between mb-3">
              <span className="px-2 py-0.5 bg-white text-[#072B7A] text-[10px] font-p3r-head font-black uppercase tracking-widest transform -skew-x-[10deg]">
                <span className="transform skew-x-[10deg] inline-block">RENDIMIENTO</span>
              </span>
              <Cpu className="w-5 h-5 text-[#FFE277]" />
            </div>
            <div className="text-xl font-p3r font-black uppercase tracking-wider text-white">
              {lowResourceMode ? 'MODO ULTRA-LIGERO' : 'MOTOR P3R FLUIDO'}
            </div>
            <p className="text-xs text-[#C6F8FF]/80 mt-1.5">
              {lowResourceMode
                ? 'Animaciones y overlays pausados para mínimos FPS/RAM.'
                : 'GPU ligera sin blur; OCR solo activo en Arena/ARAM Caos.'}
            </p>
          </div>
          {onToggleLowResourceMode && (
            <button
              type="button"
              onClick={() => onToggleLowResourceMode(!lowResourceMode)}
              className={`mt-3 w-full py-1.5 px-3 border text-[11px] font-p3r-head font-black uppercase tracking-wider transition-colors cursor-pointer ${
                lowResourceMode
                  ? 'bg-[#031F18] border-[#00F0A8] text-[#00F0A8] hover:bg-[#053327]'
                  : 'bg-[#060911] border-[#1C54C7] text-[#C6F8FF] hover:border-white hover:bg-white hover:text-[#072B7A]'
              }`}
            >
              {lowResourceMode ? 'DESACTIVAR MODO ECO' : 'ACTIVAR MODO ULTRA-LIGERO'}
            </button>
          )}
        </div>
      </div>

      {/* Accesos Tácticos Rápidos */}
      {onNavigate && (
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
          {quickModules.map((mod) => {
            const Icon = mod.icon;
            return (
              <button
                key={mod.id}
                type="button"
                onClick={() => onNavigate(mod.id)}
                className={`group text-left bg-[#04153B] hover:bg-[#072B7A] border-2 ${mod.accent} p3r-bevel-sm p-4 transition-all hover:-translate-y-0.5 p3r-shadow-hard cursor-pointer relative overflow-hidden`}
              >
                <div className="flex items-center justify-between mb-2.5">
                  <span className="font-p3r font-black text-xs px-2 py-0.5 bg-[#060911] text-[#1CE8FF] border border-[#1C54C7] tracking-widest">
                    {mod.num}
                  </span>
                  <span className="text-[10px] font-mono font-black px-2 py-0.5 bg-[#031233] border border-[#1C54C7] text-white group-hover:border-[#FF1E56]">
                    {mod.tag}
                  </span>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center space-x-2 min-w-0">
                    <Icon className="w-4 h-4 text-[#1CE8FF] shrink-0" />
                    <span className="font-p3r font-black text-sm uppercase tracking-wider text-white group-hover:text-[#FFE277] transition-colors truncate">
                      {mod.title}
                    </span>
                  </div>
                  <ArrowUpRight className="w-4 h-4 text-[#92B8E6] group-hover:text-white transition-transform group-hover:translate-x-0.5 group-hover:-translate-y-0.5 shrink-0" />
                </div>
                <p className="text-[11px] text-[#C6F8FF]/75 mt-2 leading-relaxed">{mod.desc}</p>
              </button>
            );
          })}
        </div>
      )}

      {/* Control de Auto-Accept y Overlay In-Game */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-5">
        {/* Auto-Accept Card */}
        <div className="p3r-card p3r-bevel p3r-shadow-hard p-6 space-y-5">
          <div className="flex items-start justify-between gap-4">
            <div className="flex items-start space-x-3">
              <div className="w-10 h-10 bg-white text-[#072B7A] p3r-bevel-sm flex items-center justify-center shrink-0 shadow-[3px_3px_0px_#FF1E56]">
                <Zap className="w-5 h-5" />
              </div>
              <div>
                <h2 className="font-p3r font-black text-lg uppercase tracking-wider text-white">
                  AUTO-ACEPTACIÓN HUMANA
                </h2>
                <p className="text-xs text-[#C6F8FF]/80 mt-0.5">
                  Acepta el ReadyCheck automáticamente con un retardo configurable y variación natural.
                </p>
              </div>
            </div>

            <button
              type="button"
              onClick={onToggleAutoAccept}
              className={`px-4 py-1.5 border-2 font-p3r font-black text-xs uppercase tracking-wider transform -skew-x-[10deg] transition-colors cursor-pointer shrink-0 shadow-[3px_3px_0px_#020818] ${
                autoAcceptEnabled
                  ? 'bg-white text-[#072B7A] border-white border-l-4 border-l-[#00C853]'
                  : 'bg-[#060911] text-[#92B8E6] border-[#1C54C7] hover:border-[#FF1E56] hover:text-white'
              }`}
            >
              <span className="transform skew-x-[10deg] inline-block">
                {autoAcceptEnabled ? 'ACTIVO' : 'INACTIVO'}
              </span>
            </button>
          </div>

          <div className="bg-[#031233] border border-[#1C54C7] p-4 space-y-3 p3r-cut-tr">
            <div className="flex items-center justify-between text-xs">
              <span className="flex items-center space-x-1.5 text-[#C6F8FF] font-bold uppercase font-p3r-head">
                <Clock className="w-3.5 h-3.5 text-[#1CE8FF]" />
                <span>Retardo de respuesta</span>
              </span>
              <span className="font-mono font-black text-[#FFE277] text-sm">
                {autoAcceptDelay}s
              </span>
            </div>

            <input
              type="range"
              min="0"
              max="8"
              step="1"
              value={autoAcceptDelay}
              onChange={(e) => onChangeDelay(Number(e.target.value))}
              className="w-full accent-[#1CE8FF] cursor-pointer"
            />

            <div className="flex items-center justify-between gap-2 pt-1">
              {DELAY_PRESETS.map((preset) => (
                <button
                  key={preset}
                  type="button"
                  onClick={() => onChangeDelay(preset)}
                  className={`flex-1 py-1.5 text-xs font-mono font-black border transition-colors cursor-pointer ${
                    autoAcceptDelay === preset
                      ? 'bg-white text-[#072B7A] border-white shadow-[2px_2px_0px_#FF1E56]'
                      : 'bg-[#04153B] text-[#C6F8FF] border-[#1C54C7] hover:border-[#1CE8FF] hover:text-white'
                  }`}
                >
                  {preset}s
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Overlay Arena / ARAM Caos & Borderless */}
        <div className="p3r-card p3r-bevel p3r-shadow-hard p-6 space-y-4">
          <div className="flex items-start justify-between gap-4">
            <div className="flex items-start space-x-3">
              <div className="w-10 h-10 bg-[#060911] border border-[#FFE277] p3r-bevel-sm flex items-center justify-center shrink-0 shadow-[3px_3px_0px_#0B4CD6]">
                <Layers className="w-5 h-5 text-[#FFE277]" />
              </div>
              <div>
                <h2 className="font-p3r font-black text-lg uppercase tracking-wider text-white">
                  OVERLAY IN-GAME (ARENA / ARAM)
                </h2>
                <p className="text-xs text-[#C6F8FF]/80 mt-0.5">
                  Lee aumentos en pantalla mediante OCR bajo demanda. Pulsa{' '}
                  <kbd className="px-1.5 py-0.5 bg-[#060911] border border-[#1C54C7] text-[#1CE8FF] font-mono">
                    Ctrl+Shift+O
                  </kbd>{' '}
                  para mostrar u ocultar.
                </p>
              </div>
            </div>

            {onToggleOverlayEnabled && (
              <button
                type="button"
                onClick={() => onToggleOverlayEnabled(!overlayEnabled)}
                className={`px-3 py-1.5 border font-p3r font-black text-[11px] uppercase tracking-wider cursor-pointer shrink-0 transform -skew-x-[10deg] ${
                  overlayEnabled
                    ? 'bg-white border-white text-[#072B7A] border-l-4 border-l-[#1CE8FF]'
                    : 'bg-[#060911] border-[#1C54C7] text-[#92B8E6] hover:text-white'
                }`}
              >
                <span className="transform skew-x-[10deg] inline-block">
                  {overlayEnabled ? 'HABILITADO' : 'DESACTIVADO'}
                </span>
              </button>
            )}
          </div>

          <div className="bg-[#031233] border border-[#1C54C7] p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3 p3r-cut-tr">
            <div className="flex items-start space-x-2.5">
              <Monitor
                className={`w-4 h-4 mt-0.5 shrink-0 ${
                  borderlessStatus?.isBorderless ? 'text-[#00F0A8]' : 'text-[#FFE277]'
                }`}
              />
              <div className="text-xs">
                <div className="font-bold text-white flex items-center space-x-1.5">
                  <span>
                    {borderlessStatus?.isBorderless
                      ? 'Cliente configurado en Ventana Sin Bordes'
                      : 'Requiere modo Ventana Sin Bordes'}
                  </span>
                  {!borderlessStatus?.isBorderless && borderlessStatus && (
                    <AlertTriangle className="w-3.5 h-3.5 text-[#FFE277]" />
                  )}
                </div>
                <div className="text-[11px] text-[#92B8E6] font-mono mt-0.5 truncate max-w-xs">
                  {borderlessStatus?.configPath || 'Detectando ruta Config/game.cfg...'}
                </div>
              </div>
            </div>

            <div className="flex items-center space-x-2 shrink-0">
              {!borderlessStatus?.isBorderless && (
                <P3rButton
                  variant="gold"
                  size="sm"
                  onClick={handleApplyBorderless}
                  disabled={applyingBorderless}
                >
                  {applyingBorderless ? 'APLICANDO...' : 'SIN BORDES 1-CLICK'}
                </P3rButton>
              )}
              <P3rButton
                variant="secondary"
                size="sm"
                icon={<Eye className="w-3.5 h-3.5" />}
                onClick={handleToggleOverlayPreview}
              >
                PROBAR OVERLAY
              </P3rButton>
            </div>
          </div>

          {overlayMsg && (
            <div className="text-xs font-mono px-3 py-2 bg-[#060911] border-l-4 border-[#1CE8FF] text-[#C6F8FF]">
              {overlayMsg}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
