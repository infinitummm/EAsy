import React, { useState, useEffect, useCallback, Suspense } from 'react';
import {
  Activity,
  Sword,
  BookOpen,
  User,
  Settings as SettingsIcon,
  HelpCircle,
  Zap,
  CheckCircle2,
  X,
} from 'lucide-react';
import type {
  LcuConnectionState,
  GameflowPhase,
  ChampSelectSession,
  AppSettings,
} from '../shared/types';
import { DEFAULT_APP_SETTINGS } from '../shared/constants';
import { IPC_CHANNELS } from '../shared/events';
import { formatDisplayPatch } from '../shared/patchUtils';
import { getChampionById } from '../shared/champions';
import { P3rWaterBackdrop } from './components/p3r/P3rWaterBackdrop';
import { P3rMoonHud } from './components/p3r/P3rMoonHud';
import { DashboardView } from './views/DashboardView';
import { OnboardingModal } from './components/OnboardingModal';
import { AboutModal } from './components/AboutModal';
import './services/puenteNativo';

const ChampSelectView = React.lazy(() =>
  import('./views/ChampSelectView').then((m) => ({ default: m.ChampSelectView }))
);
const MatchupView = React.lazy(() =>
  import('./views/MatchupView').then((m) => ({ default: m.MatchupView }))
);
const ProfileView = React.lazy(() =>
  import('./views/ProfileView').then((m) => ({ default: m.ProfileView }))
);
const SettingsView = React.lazy(() =>
  import('./views/SettingsView').then((m) => ({ default: m.SettingsView }))
);

export type TabId = 'dashboard' | 'champ-select' | 'matchup' | 'profile' | 'settings';

export function mergeSettings(loaded: any): AppSettings {
  if (!loaded || typeof loaded !== 'object') {
    return { ...DEFAULT_APP_SETTINGS };
  }
  return {
    ...DEFAULT_APP_SETTINGS,
    ...loaded,
    autoAccept: {
      ...DEFAULT_APP_SETTINGS.autoAccept,
      ...(loaded.autoAccept || {}),
    },
    autoChampSelect: {
      ...DEFAULT_APP_SETTINGS.autoChampSelect,
      ...(loaded.autoChampSelect || {}),
      rolePreferences: {
        ...DEFAULT_APP_SETTINGS.autoChampSelect.rolePreferences,
        ...(loaded.autoChampSelect?.rolePreferences || {}),
      },
    },
    apiKeys: {
      ...DEFAULT_APP_SETTINGS.apiKeys,
      ...(loaded.apiKeys || {}),
    },
    overlayEnabled: loaded.overlayEnabled ?? DEFAULT_APP_SETTINGS.overlayEnabled,
    lowResourceMode: loaded.lowResourceMode ?? DEFAULT_APP_SETTINGS.lowResourceMode,
  };
}

interface ActionToast {
  id: number;
  tipo: string;
  championId: number;
  completada: boolean;
}

const NAV_ITEMS: Array<{
  id: TabId;
  num: string;
  label: string;
  sublabel: string;
  icon: React.FC<{ className?: string }>;
}> = [
  { id: 'dashboard', num: '01', label: 'COMANDO', sublabel: 'Radar & Sistema', icon: Activity },
  { id: 'champ-select', num: '02', label: 'SELECCIÓN', sublabel: 'Draft & Auto-Pick', icon: Sword },
  { id: 'matchup', num: '03', label: 'META OP.GG', sublabel: 'Runas & Builds', icon: BookOpen },
  { id: 'profile', num: '04', label: 'INVOCADOR', sublabel: 'Historial & Rango', icon: User },
  { id: 'settings', num: '05', label: 'AJUSTES', sublabel: 'Roles & Modo Eco', icon: SettingsIcon },
];

export function App() {
  const [activeTab, setActiveTab] = useState<TabId>('dashboard');
  const [lcuState, setLcuState] = useState<LcuConnectionState>('disconnected');
  const [lcuSummonerName, setLcuSummonerName] = useState<string>('');
  const [gameflow, setGameflow] = useState<GameflowPhase>('None');
  const [champSelectSession, setChampSelectSession] = useState<ChampSelectSession | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_APP_SETTINGS);
  const [autoAcceptEnabled, setAutoAcceptEnabled] = useState(false);
  const [autoAcceptDelay, setAutoAcceptDelay] = useState(2);
  const [appVersion, setAppVersion] = useState('v2.1.0');
  const [patchVersion, setPatchVersion] = useState('16.23.1');
  const [showOnboarding, setShowOnboarding] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [toast, setToast] = useState<ActionToast | null>(null);

  const displayPatch = formatDisplayPatch(patchVersion);

  const applyLcuInfo = useCallback((info: any) => {
    if (!info) return;
    if (typeof info === 'string') {
      setLcuState(info as LcuConnectionState);
      return;
    }
    if (info.state) {
      setLcuState(info.state as LcuConnectionState);
    } else if (typeof info.connected === 'boolean') {
      setLcuState(info.connected ? 'connected' : 'disconnected');
    }
    if (info.gameflow) {
      setGameflow(info.gameflow as GameflowPhase);
    } else if (info.phase) {
      setGameflow(info.phase as GameflowPhase);
    }
    if (info.summonerName) {
      setLcuSummonerName(String(info.summonerName));
    }
  }, []);

  const fetchInitialData = useCallback(async () => {
    try {
      const api = window.api;
      if (!api) return;

      const [stateRes, settingsRes, aaRes, versionRes, patchRes] = await Promise.allSettled([
        api.getLcuState(),
        api.getSettings(),
        api.getAutoAcceptStatus?.() ?? Promise.resolve(null),
        api.getAppVersion?.() ?? Promise.resolve('2.1.0'),
        api.getPatchVersion?.() ?? Promise.resolve('16.23.1'),
      ]);

      if (stateRes.status === 'fulfilled' && stateRes.value) {
        applyLcuInfo(stateRes.value);
      }
      if (settingsRes.status === 'fulfilled' && settingsRes.value) {
        const merged = mergeSettings(settingsRes.value);
        setSettings(merged);
        setAutoAcceptEnabled(Boolean(merged.autoAccept?.enabled ?? true));
        setAutoAcceptDelay(merged.autoAccept?.delaySeconds ?? 2);
      }
      if (aaRes.status === 'fulfilled' && aaRes.value) {
        const aa: any = aaRes.value;
        if (aa.enabled !== undefined) setAutoAcceptEnabled(Boolean(aa.enabled));
        if (aa.delaySeconds !== undefined) setAutoAcceptDelay(Number(aa.delaySeconds));
      }
      if (versionRes.status === 'fulfilled' && versionRes.value) {
        const cleanV = String(versionRes.value).replace(/^v/i, '');
        setAppVersion(`v${cleanV}`);
      }
      if (patchRes.status === 'fulfilled' && patchRes.value) {
        setPatchVersion(String(patchRes.value));
      }

      // Sincronización no bloqueante de Data Dragon y catálogo
      api.getClientVersion?.().catch(() => {});
      api.getChampionCatalog?.().catch(() => {});

      const seenOnboarding = localStorage.getItem('easy_onboarding_seen');
      if (!seenOnboarding) {
        setShowOnboarding(true);
      }
    } catch (err) {
      console.error('Error cargando estado inicial en App:', err);
    }
  }, [applyLcuInfo]);

  useEffect(() => {
    fetchInitialData();
    const api = window.api;
    if (!api?.on) return;

    const unsubLcu = api.on(IPC_CHANNELS.LCU_STATE_CHANGED, (payload: any) => {
      applyLcuInfo(payload);
    });

    const unsubGf = api.on(IPC_CHANNELS.LCU_GAMEFLOW_CHANGED, (phase: GameflowPhase) => {
      if (!phase) return;
      setGameflow(phase);
      if (phase === 'ChampSelect') {
        setActiveTab('champ-select');
      } else if (phase !== 'InProgress') {
        setChampSelectSession(null);
      }
    });

    const unsubCs = api.on(IPC_CHANNELS.LCU_CHAMP_SELECT_SESSION, (session: ChampSelectSession | null) => {
      setChampSelectSession(session);
    });

    const handleAutoAcceptEvt = (status: any) => {
      if (!status) return;
      const enabled = status.enabled ?? status.habilitado;
      const delay = status.delaySeconds ?? status.retrasoSegundos;
      if (enabled !== undefined) setAutoAcceptEnabled(Boolean(enabled));
      if (delay !== undefined) setAutoAcceptDelay(Number(delay));
    };

    const unsubAa1 = api.on(IPC_CHANNELS.LCU_AUTO_ACCEPT_EVENT, handleAutoAcceptEvt);
    const unsubAa2 = api.on('lcu:auto-accept-status', handleAutoAcceptEvt);

    const unsubAction = api.on('champ-select:action-executed', (payload: any) => {
      if (!payload) return;
      setToast({
        id: Date.now(),
        tipo: String(payload.tipo || 'pick'),
        championId: Number(payload.championId || 0),
        completada: Boolean(payload.completada),
      });
    });

    // Polling de respaldo ultra-espaciado (12s) y pausado cuando la ventana está oculta
    const interval = setInterval(() => {
      if (typeof document !== 'undefined' && document.hidden) return;
      api.getLcuState().then(applyLcuInfo).catch(() => {});
    }, 12000);

    return () => {
      clearInterval(interval);
      if (typeof unsubLcu === 'function') unsubLcu();
      if (typeof unsubGf === 'function') unsubGf();
      if (typeof unsubCs === 'function') unsubCs();
      if (typeof unsubAa1 === 'function') unsubAa1();
      if (typeof unsubAa2 === 'function') unsubAa2();
      if (typeof unsubAction === 'function') unsubAction();
    };
  }, [fetchInitialData, applyLcuInfo]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 4500);
    return () => clearTimeout(t);
  }, [toast]);

  const handleSaveSettings = async (nextSettings: Partial<AppSettings>) => {
    const merged = mergeSettings({ ...settings, ...nextSettings });
    setSettings(merged);
    if (nextSettings.autoAccept?.enabled !== undefined) {
      setAutoAcceptEnabled(Boolean(nextSettings.autoAccept.enabled));
    }
    if (nextSettings.autoAccept?.delaySeconds !== undefined) {
      setAutoAcceptDelay(nextSettings.autoAccept.delaySeconds);
    }
    await window.api?.saveSettings?.(nextSettings);
  };

  const handleToggleAutoAccept = async () => {
    const next = !autoAcceptEnabled;
    setAutoAcceptEnabled(next);
    const updatedAutoAccept = {
      ...(settings.autoAccept || DEFAULT_APP_SETTINGS.autoAccept),
      enabled: next,
    };
    setSettings((prev) => ({ ...prev, autoAccept: updatedAutoAccept }));
    await window.api?.setAutoAccept?.({ enabled: next, delaySeconds: autoAcceptDelay });
    await window.api?.saveSettings?.({ autoAccept: updatedAutoAccept });
  };

  const handleChangeAutoAcceptDelay = async (seconds: number) => {
    setAutoAcceptDelay(seconds);
    const updatedAutoAccept = {
      ...(settings.autoAccept || DEFAULT_APP_SETTINGS.autoAccept),
      delaySeconds: seconds,
    };
    setSettings((prev) => ({ ...prev, autoAccept: updatedAutoAccept }));
    await window.api?.setAutoAccept?.({ enabled: autoAcceptEnabled, delaySeconds: seconds });
    await window.api?.saveSettings?.({ autoAccept: updatedAutoAccept });
  };

  const handleToggleOverlayEnabled = async (enabled: boolean) => {
    await handleSaveSettings({ overlayEnabled: enabled });
  };

  const handleToggleLowResourceMode = async (enabled: boolean) => {
    await handleSaveSettings({ lowResourceMode: enabled });
  };

  const handleCloseOnboarding = () => {
    localStorage.setItem('easy_onboarding_seen', 'true');
    setShowOnboarding(false);
  };

  const renderFallback = () => (
    <div className="h-full flex items-center justify-center p-10">
      <div className="bg-[#061430] border-2 border-[#184282] p3r-bevel px-6 py-4 flex items-center space-x-3 p3r-shadow-hard">
        <span className="w-3 h-3 bg-[#1CE8FF] transform rotate-45 animate-pulse" />
        <span className="font-p3r font-black uppercase tracking-widest text-xs text-[#1CE8FF]">
          INVOCANDO MÓDULO SEES...
        </span>
      </div>
    </div>
  );

  const isLcuConnected = lcuState === 'connected';
  const toastChamp = toast?.championId ? getChampionById(toast.championId) : null;

  return (
    <div
      className={`h-screen w-screen overflow-hidden flex bg-[#020A1B] text-[#F4F9FF] font-sans select-none relative ${
        settings.lowResourceMode ? 'p3r-eco-mode' : ''
      }`}
    >
      {/* Fondo Dark Hour ultraligero */}
      <P3rWaterBackdrop ecoMode={Boolean(settings.lowResourceMode)} />

      {/* Sidebar estilo Menú Persona 3 Reload */}
      <aside className="relative z-20 w-[272px] shrink-0 h-full flex flex-col bg-[#030D24]/95 border-r-2 border-[#184282] p3r-hatch">
        {/* Franja diagonal superior de identidad SEES */}
        <div className="relative px-5 pt-5 pb-4 border-b-2 border-[#184282] overflow-hidden">
          <div className="absolute -right-8 -top-6 w-28 h-28 bg-[#0A62D0]/20 transform rotate-12 pointer-events-none" />
          <div className="flex items-center justify-between">
            <div className="flex items-center space-x-3">
              <div className="w-10 h-10 bg-[#1CE8FF] text-[#020A1B] p3r-bevel-sm flex items-center justify-center font-p3r font-black text-xl tracking-tighter shadow-[3px_3px_0px_#01050D]">
                EA
              </div>
              <div>
                <div className="flex items-center space-x-2">
                  <span className="font-p3r font-black text-xl tracking-wider text-white leading-none">
                    EAsy
                  </span>
                  <span className="text-[10px] font-mono font-bold px-1.5 py-0.5 bg-[#0A62D0] text-white p3r-skew">
                    <span className="p3r-unskew inline-block">{displayPatch}</span>
                  </span>
                </div>
                <p className="text-[10px] font-mono uppercase tracking-[0.2em] text-[#7DA8D6] mt-1">
                  TACTICAL ASSIST
                </p>
              </div>
            </div>
          </div>

          {/* Indicador de modo activo */}
          <div className="mt-3 flex items-center justify-between text-[10px] font-mono">
            <span className="text-[#7DA8D6] uppercase tracking-wider">S.E.E.S. SYSTEM</span>
            <span
              className={`px-2 py-0.5 font-bold uppercase ${
                settings.lowResourceMode
                  ? 'bg-[#00F0A8]/15 text-[#00F0A8] border border-[#00F0A8]/50'
                  : 'bg-[#1CE8FF]/15 text-[#1CE8FF] border border-[#1CE8FF]/40'
              }`}
            >
              {settings.lowResourceMode ? 'MODO ECO ON' : 'P3R ENGINE'}
            </span>
          </div>
        </div>

        {/* Navegación principal estilo menú P3R */}
        <nav className="flex-1 py-4 px-3 space-y-2 overflow-y-auto custom-scrollbar">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const isActive = activeTab === item.id;
            const showDraftPulse = item.id === 'champ-select' && gameflow === 'ChampSelect';

            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setActiveTab(item.id)}
                aria-current={isActive ? 'page' : undefined}
                className={`p3r-menu-btn w-full text-left px-3.5 py-2.5 flex items-center justify-between group cursor-pointer ${
                  isActive
                    ? 'p3r-menu-btn-active'
                    : 'hover:bg-[#081D45]/75 border border-transparent hover:border-[#184282]'
                }`}
              >
                <div className="p3r-menu-btn-content flex items-center space-x-3 min-w-0">
                  <span
                    className={`font-p3r font-black text-xs tracking-tighter w-6 shrink-0 ${
                      isActive ? 'text-[#020A1B]/75' : 'text-[#4C719B] group-hover:text-[#1CE8FF]'
                    }`}
                  >
                    {item.num}
                  </span>
                  <div
                    className={`w-8 h-8 flex items-center justify-center shrink-0 p3r-bevel-sm ${
                      isActive
                        ? 'bg-[#020A1B] text-[#1CE8FF]'
                        : 'bg-[#061430] border border-[#184282] text-[#7DA8D6] group-hover:text-[#1CE8FF] group-hover:border-[#1CE8FF]'
                    }`}
                  >
                    <Icon className="w-4 h-4" />
                  </div>
                  <div className="min-w-0">
                    <div
                      className={`font-p3r font-black text-sm tracking-wider uppercase truncate ${
                        isActive ? 'text-[#020A1B]' : 'text-[#F4F9FF]'
                      }`}
                    >
                      {item.label}
                    </div>
                    <div
                      className={`text-[10px] font-mono truncate ${
                        isActive ? 'text-[#020A1B]/80 font-bold' : 'text-[#7DA8D6]'
                      }`}
                    >
                      {item.sublabel}
                    </div>
                  </div>
                </div>

                {showDraftPulse && (
                  <span className="p3r-menu-btn-content px-1.5 py-0.5 text-[9px] font-p3r font-black bg-[#FF2352] text-white uppercase tracking-wider shrink-0">
                    LIVE
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        {/* Tarjeta inferior de Estado LCU + Guía Rápida */}
        <div className="p-3.5 border-t-2 border-[#184282] bg-[#020A1B]/90 space-y-2.5">
          <div className="bg-[#061430] border border-[#184282] p3r-bevel-sm px-3 py-2.5">
            <div className="flex items-center justify-between">
              <div className="flex items-center space-x-2">
                <span
                  className={`w-2.5 h-2.5 transform rotate-45 ${
                    isLcuConnected
                      ? 'bg-[#00F0A8]'
                      : lcuState === 'connecting'
                        ? 'bg-[#FFD836]'
                        : 'bg-[#FF2352]'
                  }`}
                />
                <span className="font-p3r font-black text-[11px] uppercase tracking-wider text-white">
                  {isLcuConnected
                    ? 'LCU CONECTADO'
                    : lcuState === 'connecting'
                      ? 'CONECTANDO...'
                      : 'LOL EN ESPERA'}
                </span>
              </div>
              <span className="text-[10px] font-mono text-[#7DA8D6]">{gameflow}</span>
            </div>
            {lcuSummonerName && (
              <div className="mt-1.5 text-[11px] font-mono text-[#1CE8FF] truncate">
                {lcuSummonerName}
              </div>
            )}
          </div>

          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={() => setShowOnboarding(true)}
              className="flex-1 flex items-center justify-center space-x-1.5 px-2.5 py-1.5 bg-[#061430] hover:bg-[#0D2B63] border border-[#184282] hover:border-[#1CE8FF] text-[#7DA8D6] hover:text-white text-[11px] font-p3r font-bold uppercase tracking-wider transition-colors cursor-pointer"
            >
              <HelpCircle className="w-3.5 h-3.5 text-[#1CE8FF]" />
              <span>GUÍA</span>
            </button>
            <button
              type="button"
              onClick={() => setShowAbout(true)}
              className="flex-1 flex items-center justify-center space-x-1.5 px-2.5 py-1.5 bg-[#061430] hover:bg-[#0D2B63] border border-[#184282] hover:border-[#1CE8FF] text-[#7DA8D6] hover:text-white text-[11px] font-p3r font-bold uppercase tracking-wider transition-colors cursor-pointer"
            >
              <Zap className="w-3.5 h-3.5 text-[#FFD836]" />
              <span>{appVersion}</span>
            </button>
          </div>
        </div>
      </aside>

      {/* Área Principal */}
      <div className="relative z-10 flex-1 flex flex-col min-w-0 h-full overflow-hidden">
        <main className="flex-1 overflow-y-auto custom-scrollbar">
          <div className="px-6 pt-5 pb-8 max-w-[1440px] mx-auto">
            {/* Top Dark Hour Moon HUD */}
            <P3rMoonHud
              lcuState={lcuState}
              gameflow={gameflow}
              displayPatch={displayPatch}
              autoAcceptEnabled={autoAcceptEnabled}
              onToggleAutoAccept={handleToggleAutoAccept}
            />

            <Suspense fallback={renderFallback()}>
              {activeTab === 'dashboard' && (
                <DashboardView
                  lcuState={lcuState}
                  gameflow={gameflow}
                  autoAcceptEnabled={autoAcceptEnabled}
                  autoAcceptDelay={autoAcceptDelay}
                  displayPatch={displayPatch}
                  overlayEnabled={settings.overlayEnabled ?? true}
                  lowResourceMode={settings.lowResourceMode ?? false}
                  onToggleAutoAccept={handleToggleAutoAccept}
                  onChangeDelay={handleChangeAutoAcceptDelay}
                  onToggleOverlayEnabled={handleToggleOverlayEnabled}
                  onToggleLowResourceMode={handleToggleLowResourceMode}
                  onNavigate={setActiveTab}
                />
              )}

              {activeTab === 'champ-select' && (
                <ChampSelectView
                  settings={settings}
                  onSaveSettings={handleSaveSettings}
                  patchVersion={patchVersion}
                  displayPatch={displayPatch}
                />
              )}

              {activeTab === 'matchup' && (
                <MatchupView patchVersion={patchVersion} displayPatch={displayPatch} />
              )}

              {activeTab === 'profile' && (
                <ProfileView
                  settings={settings}
                  onSaveSettings={handleSaveSettings}
                  patchVersion={patchVersion}
                />
              )}

              {activeTab === 'settings' && (
                <SettingsView
                  settings={settings}
                  onSaveSettings={handleSaveSettings}
                  mainLcuState={lcuState}
                  lcuState={lcuState}
                  patchVersion={patchVersion}
                  displayPatch={displayPatch}
                />
              )}
            </Suspense>
          </div>
        </main>
      </div>

      {/* Toast Táctico P3R de Acción Automática */}
      {toast && (
        <div className="fixed bottom-5 right-5 z-50 bg-[#061430] border-2 border-[#1CE8FF] p3r-bevel p3r-shadow-cyan px-4 py-3 flex items-center space-x-3 max-w-sm">
          <CheckCircle2 className="w-5 h-5 text-[#00F0A8] shrink-0" />
          <div className="text-xs">
            <div className="font-p3r font-black uppercase tracking-wider text-white">
              {toast.tipo === 'ban' ? 'AUTO-BAN' : 'AUTO-PICK'} {toast.completada ? 'FIJADO' : 'HOVER'}
            </div>
            <div className="text-[#7DA8D6] font-mono">
              {toastChamp ? toastChamp.name : `Campeón #${toast.championId}`}
            </div>
          </div>
          <button
            type="button"
            onClick={() => setToast(null)}
            className="text-[#7DA8D6] hover:text-white p-1 cursor-pointer"
            aria-label="Cerrar notificación"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* Modales */}
      <OnboardingModal
        isOpen={showOnboarding}
        onClose={handleCloseOnboarding}
        onGoToSettings={() => {
          handleCloseOnboarding();
          setActiveTab('settings');
        }}
      />
      <AboutModal
        isOpen={showAbout}
        onClose={() => setShowAbout(false)}
        appVersion={appVersion}
      />
    </div>
  );
}

export default App;
