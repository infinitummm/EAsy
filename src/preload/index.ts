import { contextBridge, ipcRenderer } from 'electron';
import { IPC_CHANNELS } from '../shared/events';
import {
  AppSettings,
  RunePage,
  Role,
  PlatformRouting,
  RegionalRouting,
  LcuDetectionReport,
  LcuConnectionState,
  GameflowPhase,
  LcuStateInfo,
  TipoModo,
  OverlayState,
  DatosModoCampeon,
} from '../shared/types';

export const api = {
  // Configuración
  getSettings: (): Promise<AppSettings> => ipcRenderer.invoke(IPC_CHANNELS.SETTINGS_GET),
  saveSettings: (settings: Partial<AppSettings>): Promise<{ success: boolean }> =>
    ipcRenderer.invoke(IPC_CHANNELS.SETTINGS_SAVE, settings),

  // LCU
  getLcuState: (): Promise<LcuStateInfo> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_GET_STATE),
  testLcuDetection: (manualPath?: string): Promise<LcuDetectionReport> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_TEST_DETECTION, manualPath),
  selectFolder: (): Promise<string | null> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_SELECT_FOLDER),
  setAutoAccept: (params: { enabled: boolean; delaySeconds: number }): Promise<void> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_SET_AUTO_ACCEPT, params),
  getAutoAcceptStatus: () =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_GET_AUTO_ACCEPT_STATUS),
  getPickableChampions: (): Promise<number[]> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_GET_PICKABLE_CHAMPIONS),
  getChampSelectSession: (): Promise<any> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_GET_CHAMP_SELECT_SESSION),
  hoverChampion: (championId: number, actionType?: 'pick' | 'ban'): Promise<{ success: boolean; error?: string }> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_HOVER_CHAMPION, actionType ? { championId, actionType } : championId),
  banChampion: (championId: number, lock = false): Promise<{ success: boolean; error?: string }> =>
    ipcRenderer.invoke('lcu:ban-champion', { championId, lock }),
  applyRunes: (page: RunePage): Promise<{ success: boolean; error?: string }> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_APPLY_RUNES, page),
  applyBuild: (params: { championId: number; championKey?: string; opponentId?: number; role?: Role; title?: string; build: any }): Promise<{ success: boolean; filePath?: string; lcuApplied?: boolean; error?: string }> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_APPLY_BUILD, params),

  // Riot API
  validateKey: (apiKey: string) => ipcRenderer.invoke(IPC_CHANNELS.RIOT_VALIDATE_KEY, apiKey),
  syncAccount: (params: { gameName: string; tagLine: string; platform: PlatformRouting; regional: RegionalRouting }) =>
    ipcRenderer.invoke(IPC_CHANNELS.RIOT_SYNC_ACCOUNT, params),
  getProfile: (puuid: string) => ipcRenderer.invoke(IPC_CHANNELS.RIOT_GET_PROFILE, puuid),

  // Gemini AI & OP.GG Matchup & Draft
  validateAiKey: (apiKey: string): Promise<{ valid: boolean; statusCode: number; message: string }> =>
    ipcRenderer.invoke(IPC_CHANNELS.AI_VALIDATE_KEY, apiKey),
  getMatchupAdvice: (params: { championId: number; opponentId: number; role: Role; patch: string; allies: number[]; enemies: number[]; forceRefresh?: boolean; viewMode?: 'general' | 'matchup'; elo?: string; askAi?: boolean }) =>
    ipcRenderer.invoke(IPC_CHANNELS.AI_GET_MATCHUP_ADVICE, params),
  getDraftRecommendations: (params: { role: Role; patch: string; allies: number[]; enemies: number[]; bans: number[]; pickableChampionIds?: number[]; forceRefresh?: boolean }) =>
    ipcRenderer.invoke(IPC_CHANNELS.AI_GET_DRAFT_RECOMMENDATIONS, params),

  // Data Dragon Patch & Reload
  getChampionCatalog: () => ipcRenderer.invoke(IPC_CHANNELS.DDRAGON_GET_CATALOG),
  getPatchVersion: (): Promise<string> => ipcRenderer.invoke(IPC_CHANNELS.DDRAGON_GET_PATCH),
  refreshDataDragon: (): Promise<{ patch: string; championsCount: number; champions?: any[] }> =>
    ipcRenderer.invoke(IPC_CHANNELS.DDRAGON_REFRESH_DATA),
  getPatchDiff: (patch?: string) =>
    ipcRenderer.invoke(IPC_CHANNELS.PATCH_DIFF_GET, patch),
  getGroundingQuota: () =>
    ipcRenderer.invoke(IPC_CHANNELS.AI_GET_GROUNDING_QUOTA),
  getLaneMetaChampions: (forceRefresh?: boolean): Promise<any> =>
    ipcRenderer.invoke('opgg:get-lane-meta', forceRefresh),
  getOpGgMatchup: (params: { championId: number; opponentId?: number; role: Role; patch?: string; elo?: string; forceRefresh?: boolean; viewMode?: 'general' | 'matchup' }) =>
    ipcRenderer.invoke(IPC_CHANNELS.OPGG_GET_MATCHUP, params),
  cleanAppAssets: () =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_CLEAN_APP_ASSETS),
  getClientVersion: () =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_GET_CLIENT_VERSION),
  syncLocalAccount: () =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_SYNC_LOCAL_ACCOUNT),
  exportDiagnostic: () =>
    ipcRenderer.invoke(IPC_CHANNELS.SETTINGS_EXPORT_DIAGNOSTIC),

  // In-Game Overlay y Modos Especiales (ARAM Caos / Arena)
  overlayShow: (): Promise<{ success: boolean }> =>
    ipcRenderer.invoke(IPC_CHANNELS.OVERLAY_SHOW),
  overlayHide: (): Promise<{ success: boolean }> =>
    ipcRenderer.invoke(IPC_CHANNELS.OVERLAY_HIDE),
  overlayToggle: (): Promise<{ visible: boolean }> =>
    ipcRenderer.invoke(IPC_CHANNELS.OVERLAY_TOGGLE),
  overlayGetState: (): Promise<OverlayState> =>
    ipcRenderer.invoke(IPC_CHANNELS.OVERLAY_GET_STATE),
  getChampionAugments: (params: { championId: number; mode: TipoModo; patch?: string }): Promise<DatosModoCampeon> =>
    ipcRenderer.invoke(IPC_CHANNELS.MODES_GET_CHAMPION_AUGMENTS, params),
  checkBorderless: (installationPath?: string): Promise<{ isBorderless: boolean; windowMode: number; configPath: string }> =>
    ipcRenderer.invoke(IPC_CHANNELS.MODES_CHECK_BORDERLESS, installationPath),
  applyBorderless: (installationPath?: string): Promise<{ success: boolean; configPath: string; previousMode: number }> =>
    ipcRenderer.invoke(IPC_CHANNELS.MODES_APPLY_BORDERLESS, installationPath),
  getGameMode: (): Promise<TipoModo | null> =>
    ipcRenderer.invoke(IPC_CHANNELS.LCU_GET_GAME_MODE),
  onGameModeChanged: (cb: (mode: TipoModo | null) => void) => {
    const sub = (_: any, data: any) => cb(data);
    ipcRenderer.on(IPC_CHANNELS.LCU_GAME_MODE_CHANGED, sub);
    return () => ipcRenderer.removeListener(IPC_CHANNELS.LCU_GAME_MODE_CHANGED, sub);
  },
  setIgnoreMouseEvents: (ignore: boolean, options?: { forward: boolean }) =>
    ipcRenderer.send('overlay:set-ignore-mouse-events', ignore, options?.forward ?? true),
  reanalyzeScreenAugments: (): Promise<boolean> =>
    ipcRenderer.invoke('overlay:reanalyze'),
  onOverlayStateChanged: (cb: (state: OverlayState) => void) => {
    const sub = (_: any, data: any) => cb(data);
    ipcRenderer.on(IPC_CHANNELS.OVERLAY_STATE_CHANGED, sub);
    return () => ipcRenderer.removeListener(IPC_CHANNELS.OVERLAY_STATE_CHANGED, sub);
  },

  // AutoUpdater
  checkForUpdates: () => ipcRenderer.invoke('app:check-for-updates'),
  installUpdate: (downloadUrl?: string, assetName?: string) =>
    ipcRenderer.invoke('app:install-update', { downloadUrl, assetName }),
  getAppVersion: (): Promise<string> => ipcRenderer.invoke('app:get-version'),

  // Teamfight Tactics (TFT)
  getTftState: (): Promise<any> => ipcRenderer.invoke('tft:get-state'),
  getTftMetaComps: (forceRefresh?: boolean): Promise<any> =>
    ipcRenderer.invoke('tft:get-meta-comps', { forceRefresh: Boolean(forceRefresh) }),
  setTftOverlayVisible: (visible?: boolean): Promise<{ visible: boolean }> =>
    ipcRenderer.invoke('tft:set-overlay-visible', visible === undefined ? undefined : { visible }),
  setTftOverlayLayout: (params: {
    collapsed?: boolean;
    clickThrough?: boolean;
    dockSide?: 'left' | 'right';
  }): Promise<any> => ipcRenderer.invoke('tft:set-overlay-layout', params),
  setTftPinnedDeck: (deckId: string | null): Promise<any> =>
    ipcRenderer.invoke('tft:set-pinned-deck', { deckId }),
  onTftStateChanged: (cb: (state: any) => void) => {
    const sub = (_: any, data: any) => cb(data);
    ipcRenderer.on('tft:state-changed', sub);
    return () => ipcRenderer.removeListener('tft:state-changed', sub);
  },
  onUpdateAvailable: (cb: (info: { version: string; releaseDate?: string }) => void) => {
    const sub = (_: any, data: any) => cb(data);
    ipcRenderer.on('app:update-available', sub);
    return () => ipcRenderer.removeListener('app:update-available', sub);
  },
  onUpdateDownloaded: (cb: (info: { version: string }) => void) => {
    const sub = (_: any, data: any) => cb(data);
    ipcRenderer.on('app:update-downloaded', sub);
    return () => ipcRenderer.removeListener('app:update-downloaded', sub);
  },

  // Suscripción a Eventos de Main
  on: (channel: string, callback: (...args: any[]) => void) => {
    const subscription = (_event: any, ...args: any[]) => callback(...args);
    ipcRenderer.on(channel, subscription);
    return () => ipcRenderer.removeListener(channel, subscription);
  }
};

contextBridge.exposeInMainWorld('api', api);
contextBridge.exposeInMainWorld('electronAPI', api);

declare global {
  interface Window {
    api: typeof api;
    electronAPI: typeof api;
  }
}
