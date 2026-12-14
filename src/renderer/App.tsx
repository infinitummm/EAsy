import React, { useState, useEffect, useCallback, useMemo, useRef, Suspense } from 'react';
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
  Crown,
} from 'lucide-react';
import type {
  LcuConnectionState,
  GameflowPhase,
  ChampSelectSession,
  AppSettings,
  TftClientState,
} from '../shared/types';
import { DEFAULT_APP_SETTINGS } from '../shared/constants';
import { DEFAULT_TFT_CLIENT_STATE, shouldShowTftTab } from '../shared/tftMeta';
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
const TftView = React.lazy(() =>
  import('./views/TftView').then((m) => ({ default: m.TftView }))
);

export type TabId = 'dashboard' | 'champ-select' | 'matchup' | 'profile' | 'settings' | 'tft';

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
    tftPreviewMode: loaded.tftPreviewMode ?? DEFAULT_APP_SETTINGS.tftPreviewMode,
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
  const [tftState, setTftState] = useState<TftClientState>(DEFAULT_TFT_CLIENT_STATE);
  const prevTftDetectedRef = useRef<boolean>(false);
  const [autoAcceptEnabled, setAutoAcceptEnabled] = useState(false);
  const [autoAcceptDelay, setAutoAcceptDelay] = useState(2);
  const [appVersion, setAppVersion] = useState('v2.3.0');
  const [patchVersion, setPatchVersion] = useState('16.24.1');
  const [showOnboarding, setShowOnboarding] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [toast, setToast] = useState<ActionToast | null>(null);
  const [updateInfo, setUpdateInfo] = useState<{
    available: boolean;
    latestVersion: string;
    downloadUrl?: string;
    assetName?: string;
  } | null>(null);
  const [updating, setUpdating] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);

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

      const [stateRes, settingsRes, aaRes, versionRes, patchRes, tftRes] = await Promise.allSettled([
        api.getLcuState(),
        api.getSettings(),
        api.getAutoAcceptStatus?.() ?? Promise.resolve(null),
        api.getAppVersion?.() ?? Promise.resolve('2.3.0'),
        api.getPatchVersion?.() ?? Promise.resolve('16.24.1'),
        api.getTftState?.() ?? Promise.resolve(DEFAULT_TFT_CLIENT_STATE),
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
      if (tftRes.status === 'fulfilled' && tftRes.value) {
        const nextTft = { ...DEFAULT_TFT_CLIENT_STATE, ...(tftRes.value as TftClientState) };
        setTftState(nextTft);
        if (nextTft.detected && !prevTftDetectedRef.current) {
          setActiveTab('tft');
        }
        prevTftDetectedRef.current = Boolean(nextTft.detected);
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

    const unsubTft = api.onTftStateChanged?.((next: TftClientState) => {
      if (!next) return;
      const mergedTft = { ...DEFAULT_TFT_CLIENT_STATE, ...next };
      setTftState(mergedTft);
      if (mergedTft.detected && !prevTftDetectedRef.current) {
        setActiveTab('tft');
      }
      prevTftDetectedRef.current = Boolean(mergedTft.detected);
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
      if (typeof unsubTft === 'function') unsubTft();
    };
  }, [fetchInitialData, applyLcuInfo]);

  const checkForUpdates = useCallback(async () => {
    try {
      const res: any = await window.api?.checkForUpdates?.();
      if (res?.available && res?.downloadUrl && res?.assetName) {
        setUpdateInfo({
          available: true,
          latestVersion: String(res.latestVersion || ''),
          downloadUrl: String(res.downloadUrl),
          assetName: String(res.assetName),
        });
      }
    } catch {
      // Silencioso: no bloquear la UI si no hay red
    }
  }, []);

  const handleInstallUpdate = useCallback(async () => {
    if (!updateInfo?.downloadUrl || !updateInfo?.assetName || updating) return;
    setUpdating(true);
    setUpdateError(null);
    try {
      await window.api?.installUpdate?.(updateInfo.downloadUrl, updateInfo.assetName);
    } catch (err: any) {
      setUpdateError(String(err?.message || err || 'Error descargando actualización'));
      setUpdating(false);
    }
  }, [updateInfo, updating]);

  useEffect(() => {
    const initialTimer = setTimeout(() => {
      checkForUpdates();
    }, 3000);
    const periodicTimer = setInterval(() => {
      if (typeof document !== 'undefined' && document.hidden) return;
      checkForUpdates();
    }, 30 * 60 * 1000);

    return () => {
      clearTimeout(initialTimer);
      clearInterval(periodicTimer);
    };
  }, [checkForUpdates]);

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
      <div className="bg-[#04153B] border-2 border-[#1CE8FF] p3r-bevel px-6 py-4 flex items-center space-x-3 p3r-shadow-hard">
        <span className="w-3 h-3 bg-[#FF1E56] transform rotate-45 animate-pulse" />
        <span className="font-p3r font-black uppercase tracking-widest text-xs text-white">
          INVOCANDO MÓDULO SEES...
        </span>
      </div>
    </div>
  );

  const isLcuConnected = lcuState === 'connected';
  const toastChamp = toast?.championId ? getChampionById(toast.championId) : null;
  const showTftTab = shouldShowTftTab(tftState, settings);

  // Si TFT se cierra y no hay modo vista previa, volver automáticamente a Comando para mantener limpio LoL
  useEffect(() => {
    if (!showTftTab && activeTab === 'tft') {
      setActiveTab('dashboard');
    }
  }, [showTftTab, activeTab]);

  const visibleNavItems = useMemo(() => {
    if (!showTftTab) return NAV_ITEMS;
    return [
      ...NAV_ITEMS,
      {
        id: 'tft' as TabId,
        num: '06',
        label: 'TFT META',
        sublabel: tftState.detected ? 'Cliente & Overlay' : 'Vista Previa TFT',
        icon: Crown,
      },
    ];
  }, [showTftTab, tftState.detected]);

  return (
    <div
      className={`h-screen w-screen overflow-hidden flex bg-[#031233] text-[#F4F9FF] font-sans select-none relative ${
        settings.lowResourceMode ? 'p3r-eco-mode' : ''
      }`}
    >
      {/* Fondo Cerúleo subacuático ultraligero (cero blur) */}
      <P3rWaterBackdrop ecoMode={Boolean(settings.lowResourceMode)} />

      {/* Sidebar estilo Menú Persona 3 Reload */}
      <aside className="relative z-20 w-[280px] shrink-0 h-full flex flex-col bg-[#031233] border-r-2 border-[#1C54C7] p3r-hatch overflow-hidden">
        {/* Tipografía fantasma vertical gigante "MENU" en el borde izquierdo */}
        <div
          className="p3r-ghost-vertical absolute left-0.5 top-20 bottom-20 font-p3r font-black text-[76px] leading-none tracking-[0.14em] text-white/[0.045] pointer-events-none select-none z-0"
          aria-hidden="true"
        >
          MENU
        </div>

        {/* Franja diagonal superior de identidad SEES */}
        <div className="relative z-10 px-5 pt-5 pb-4 border-b-2 border-[#1C54C7] bg-[#04153B] overflow-hidden">
          <div className="absolute -right-6 -top-8 w-24 h-28 bg-[#0B4CD6]/45 transform -skew-x-[18deg] pointer-events-none" />
          <div className="absolute right-0 top-0 bottom-0 w-1.5 bg-[#FF1E56] pointer-events-none" />

          <div className="flex items-center justify-between relative">
            <div className="flex items-center space-x-3">
              <div className="w-10 h-10 bg-white text-[#072B7A] p3r-bevel-sm flex items-center justify-center font-p3r font-black text-xl tracking-tighter shadow-[3px_3px_0px_#FF1E56]">
                EA
              </div>
              <div>
                <div className="flex items-center space-x-2">
                  <span className="font-p3r font-black text-xl tracking-wider text-white leading-none">
                    EAsy
                  </span>
                  <span className="text-[10px] font-mono font-black px-2 py-0.5 bg-[#060911] border border-[#1CE8FF] text-[#1CE8FF] p3r-skew">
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
            <span className="text-[#C6F8FF] uppercase tracking-wider font-bold">S.E.E.S. SYSTEM</span>
            <span
              className={`px-2 py-0.5 font-black uppercase border ${
                settings.lowResourceMode
                  ? 'bg-[#031F18] text-[#00F0A8] border-[#00F0A8]'
                  : 'bg-[#060911] text-[#1CE8FF] border-[#1CE8FF]/70'
              }`}
            >
              {settings.lowResourceMode ? 'MODO ECO ON' : 'P3R ENGINE'}
            </span>
          </div>
        </div>

        {/* Navegación principal estilo menú P3R (01..05, y 06 TFT solo cuando TFT está activo) */}
        <nav className="relative z-10 flex-1 py-4 pl-4 pr-3.5 space-y-2.5 overflow-y-auto custom-scrollbar">
          {visibleNavItems.map((item) => {
            const Icon = item.icon;
            const isActive = activeTab === item.id;
            const showDraftPulse =
              (item.id === 'champ-select' && gameflow === 'ChampSelect') ||
              (item.id === 'tft' && tftState.detected);

            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setActiveTab(item.id)}
                aria-current={isActive ? 'page' : undefined}
                className={`p3r-menu-btn w-full text-left px-3.5 py-2.5 flex items-center justify-between group cursor-pointer ${
                  isActive
                    ? 'p3r-menu-btn-active'
                    : 'bg-[#04153B]/80 hover:bg-[#072B7A] border border-[#1C54C7]/60 hover:border-[#1CE8FF]'
                }`}
              >
                <div className="p3r-menu-btn-content flex items-center space-x-2.5 min-w-0 pr-3">
                  <span
                    className={`font-p3r font-black text-[11px] tracking-tighter px-1.5 py-0.5 shrink-0 ${
                      isActive
                        ? 'bg-[#060911] text-white'
                        : 'text-[#1CE8FF] group-hover:text-white'
                    }`}
                  >
                    {item.num}
                  </span>
                  <div
                    className={`w-8 h-8 flex items-center justify-center shrink-0 p3r-bevel-sm ${
                      isActive
                        ? 'bg-[#072B7A] text-white'
                        : 'bg-[#031233] border border-[#1C54C7] text-[#1CE8FF] group-hover:border-white group-hover:text-white'
                    }`}
                  >
                    <Icon className="w-4 h-4" />
                  </div>
                  <div className="min-w-0">
                    <div
                      className={`font-p3r font-black text-sm tracking-wider uppercase truncate ${
                        isActive ? 'text-[#072B7A]' : 'text-white'
                      }`}
                    >
                      {item.label}
                    </div>
                    <div
                      className={`text-[10px] font-mono truncate ${
                        isActive ? 'text-[#072B7A]/80 font-bold' : 'text-[#92B8E6]'
                      }`}
                    >
                      {item.sublabel}
                    </div>
                  </div>
                </div>

                {showDraftPulse && (
                  <span className="p3r-menu-btn-content px-1.5 py-0.5 text-[9px] font-p3r font-black bg-[#FF1E56] text-white uppercase tracking-wider shrink-0 mr-2">
                    LIVE
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        {/* Tarjeta P3R estilo Party-Card para Estado LCU + Guía Rápida */}
        <div className="relative z-10 p-3.5 border-t-2 border-[#1C54C7] bg-[#031233] space-y-2.5">
          <div className="bg-[#04153B] border-2 border-[#1C54C7] p3r-cut-tr p-3 shadow-[4px_4px_0px_#020818] relative overflow-hidden">
            {/* Barra lateral estilo retrato Party P3R */}
            <div
              className={`absolute left-0 top-0 bottom-0 w-1.5 ${
                isLcuConnected
                  ? 'bg-[#00F0A8]'
                  : lcuState === 'connecting'
                    ? 'bg-[#FFE277]'
                    : 'bg-[#FF1E56]'
              }`}
            />
            <div className="pl-2">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center space-x-2 min-w-0">
                  <span
                    className={`w-2.5 h-2.5 transform rotate-45 shrink-0 ${
                      isLcuConnected
                        ? 'bg-[#00F0A8]'
                        : lcuState === 'connecting'
                          ? 'bg-[#FFE277]'
                          : 'bg-[#FF1E56]'
                    }`}
                  />
                  <span className="font-p3r font-black text-[11px] uppercase tracking-wider text-white truncate">
                    {isLcuConnected
                      ? 'LCU CONECTADO'
                      : lcuState === 'connecting'
                        ? 'CONECTANDO...'
                        : 'LOL EN ESPERA'}
                  </span>
                </div>
                <span className="text-[10px] font-mono font-bold px-1.5 py-0.5 bg-[#060911] text-[#1CE8FF] border border-[#1C54C7] shrink-0">
                  {gameflow}
                </span>
              </div>

              {/* Barra estilizada HP/SP de enlace LCU */}
              <div className="mt-2 h-1.5 w-full bg-[#060911] overflow-hidden flex">
                <div
                  className={`h-full transition-all duration-300 ${
                    isLcuConnected
                      ? 'w-full bg-[#00F0A8]'
                      : lcuState === 'connecting'
                        ? 'w-1/2 bg-[#FFE277]'
                        : 'w-1/5 bg-[#FF1E56]'
                  }`}
                />
              </div>

              {lcuSummonerName && (
                <div className="mt-1.5 text-[11px] font-mono font-bold text-[#FFE277] truncate">
                  {lcuSummonerName}
                </div>
              )}
            </div>
          </div>

          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={() => setShowOnboarding(true)}
              className="flex-1 flex items-center justify-center space-x-1.5 px-2.5 py-1.5 bg-[#04153B] hover:bg-white border border-[#1C54C7] hover:border-white text-[#C6F8FF] hover:text-[#072B7A] text-[11px] font-p3r font-black uppercase tracking-wider transition-colors cursor-pointer transform -skew-x-[8deg]"
            >
              <span className="transform skew-x-[8deg] inline-flex items-center space-x-1.5">
                <HelpCircle className="w-3.5 h-3.5 text-[#1CE8FF]" />
                <span>GUÍA</span>
              </span>
            </button>
            <button
              type="button"
              onClick={() => setShowAbout(true)}
              className="flex-1 flex items-center justify-center space-x-1.5 px-2.5 py-1.5 bg-[#060911] hover:bg-white border border-[#1C54C7] hover:border-white text-[#C6F8FF] hover:text-[#072B7A] text-[11px] font-p3r font-black uppercase tracking-wider transition-colors cursor-pointer transform -skew-x-[8deg]"
            >
              <span className="transform skew-x-[8deg] inline-flex items-center space-x-1.5">
                <Zap className="w-3.5 h-3.5 text-[#FFE277]" />
                <span>{appVersion}</span>
              </span>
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
              updateAvailable={Boolean(updateInfo?.available && updateInfo?.downloadUrl && updateInfo?.assetName)}
              updateVersion={updateInfo?.latestVersion}
              updating={updating}
              updateError={updateError}
              onInstallUpdate={handleInstallUpdate}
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

              {activeTab === 'tft' && showTftTab && (
                <TftView
                  tftState={tftState}
                  autoAcceptEnabled={autoAcceptEnabled}
                  autoAcceptDelay={autoAcceptDelay}
                  onToggleAutoAccept={handleToggleAutoAccept}
                  onChangeDelay={handleChangeAutoAcceptDelay}
                />
              )}
            </Suspense>
          </div>
        </main>
      </div>

      {/* Toast Táctico P3R de Acción Automática */}
      {toast && (
        <div className="fixed bottom-5 right-5 z-50 bg-white text-[#031233] border-2 border-white border-l-4 border-l-[#FF1E56] p3r-bevel shadow-[5px_5px_0px_#1CE8FF] px-4 py-3 flex items-center space-x-3 max-w-sm">
          <CheckCircle2 className="w-5 h-5 text-[#072B7A] shrink-0" />
          <div className="text-xs">
            <div className="font-p3r font-black uppercase tracking-wider text-[#072B7A]">
              {toast.tipo === 'ban' ? 'AUTO-BAN' : 'AUTO-PICK'} {toast.completada ? 'FIJADO' : 'HOVER'}
            </div>
            <div className="text-[#031233]/80 font-mono font-bold">
              {toastChamp ? toastChamp.name : `Campeón #${toast.championId}`}
            </div>
          </div>
          <button
            type="button"
            onClick={() => setToast(null)}
            className="text-[#072B7A] hover:text-[#FF1E56] p-1 cursor-pointer"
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
