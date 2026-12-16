/**
 * src/renderer/services/puenteNativo.ts
 * Adaptador unificado para Tauri v2 que expone la interfaz `window.api` / `window.electronAPI`,
 * con caché persistente para OP.GG, resolución dinámica de parche Data Dragon,
 * y soporte de fallback limpio en desarrollo web.
 */

import { invoke } from '@tauri-apps/api/core';
import { listen, emit, type UnlistenFn } from '@tauri-apps/api/event';
import { IPC_CHANNELS } from '../../shared/events';
import type {
  AppSettings,
  RunePage,
  Role,
  PlatformRouting,
  RegionalRouting,
  LcuDetectionReport,
  LcuStateInfo,
  TipoModo,
  OverlayState,
  DatosModoCampeon,
  GeminiMatchupRecommendation,
  TftClientState,
  TftMetaResponse,
} from '../../shared/types';
import { DEFAULT_APP_SETTINGS } from '../../shared/constants';
import { DEFAULT_TFT_CLIENT_STATE } from '../../shared/tftMeta';
import { formatDisplayPatch } from '../../shared/patchUtils';
import { OpGgClient } from '../../main/opgg/OpGgClient';
import { getChampionName, getChampionById, ALL_CHAMPIONS, registrarCampeones } from '../../shared/champions';
import { getAccurateFallbackRecommendation } from '../../shared/buildDatabase';
import {
  fetchMerakiChampionProfiles,
  fetchLiveDataDragonRuneIds,
  getLiveMetaSourcesStatus,
  isAllowedPublicJsonUrl,
  markOpGgSourceStatus,
} from '../../shared/realTimeMeta';

export const esEntornoTauri = (): boolean => {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
};

let cachedLivePatch = '16.24.1';
let cachedDisplayPatch = '26.24';
let lastPatchFetchMs = 0;

// Caché híbrida en memoria + respaldo en SQLite/localStorage para OpGgClient
const opggMemoryCache = new Map<string, { expiresAt: number; rec: GeminiMatchupRecommendation }>();
const OPGG_TTL_MS = 24 * 60 * 60 * 1000;

const puenteDbService: any = {
  getMatchupCache(key: string): GeminiMatchupRecommendation | null {
    const inMem = opggMemoryCache.get(key);
    if (inMem && inMem.expiresAt > Date.now()) {
      return inMem.rec;
    }
    if (!esEntornoTauri() && typeof localStorage !== 'undefined') {
      try {
        const raw = localStorage.getItem(`easy_opgg_${key}`);
        if (raw) {
          const parsed = JSON.parse(raw);
          if (parsed?.expiresAt > Date.now() && parsed?.rec) {
            opggMemoryCache.set(key, parsed);
            return parsed.rec;
          }
        }
      } catch {
        // Ignorar errores de storage
      }
    }
    return null;
  },
  setMatchupCache(key: string, rec: GeminiMatchupRecommendation, ttlSeconds = 86400): void {
    const entry = { expiresAt: Date.now() + ttlSeconds * 1000, rec };
    opggMemoryCache.set(key, entry);
    if (esEntornoTauri()) {
      invoke('opgg_cache_set', { payload: { key, data: entry } }).catch(() => {});
    } else if (typeof localStorage !== 'undefined') {
      try {
        localStorage.setItem(`easy_opgg_${key}`, JSON.stringify(entry));
      } catch {
        // Ignorar cuota excedida
      }
    }
  },
  recordApiCall(): void {},
  getApiCallCount(): number {
    return 0;
  },
};

async function prewarmSqliteOpGgKey(key: string): Promise<void> {
  if (!esEntornoTauri() || opggMemoryCache.has(key)) return;
  try {
    const cached: any = await invoke('opgg_cache_get', { payload: key });
    if (cached && cached.expiresAt > Date.now() && cached.rec) {
      opggMemoryCache.set(key, cached);
    }
  } catch {
    // Ignorar
  }
}

const fetchViaTauri = async (url: string | URL | Request, init?: RequestInit): Promise<Response> => {
  if (esEntornoTauri()) {
    try {
      const body = typeof init?.body === 'string' ? init.body : JSON.stringify(init?.body || {});
      const res: any = await invoke('opgg_mcp_raw_call', { payload: body });
      if (res && typeof res === 'object') {
        const text = typeof res.text === 'string' ? res.text : JSON.stringify(res);
        const status = typeof res.status === 'number' ? res.status : 200;
        return new Response(text, {
          status,
          headers: { 'Content-Type': 'application/json' },
        });
      }
    } catch (err) {
      console.warn('[PuenteNativo] Error en puente HTTP opgg_mcp_raw_call:', err);
    }
  }
  return fetch(url, init);
};

const opggClientInstancia = new OpGgClient({
  fetchImpl: fetchViaTauri as any,
  dbService: puenteDbService,
});

async function resolveDynamicPatch(): Promise<{ patch: string; displayPatch: string }> {
  if (Date.now() - lastPatchFetchMs < 6 * 60 * 60 * 1000 && lastPatchFetchMs > 0) {
    return { patch: cachedLivePatch, displayPatch: cachedDisplayPatch };
  }
  try {
    if (esEntornoTauri()) {
      const p: string = await invoke('ddragon_get_patch');
      if (p) {
        cachedLivePatch = p;
        cachedDisplayPatch = formatDisplayPatch(p);
        lastPatchFetchMs = Date.now();
        return { patch: cachedLivePatch, displayPatch: cachedDisplayPatch };
      }
    } else {
      const res = await fetch('https://ddragon.leagueoflegends.com/api/versions.json');
      if (res.ok) {
        const versions: string[] = await res.json();
        if (versions?.[0]) {
          cachedLivePatch = versions[0];
          cachedDisplayPatch = formatDisplayPatch(versions[0]);
          lastPatchFetchMs = Date.now();
          return { patch: cachedLivePatch, displayPatch: cachedDisplayPatch };
        }
      }
    }
  } catch {
    // Mantener fallback actual 16.24.1 / 26.24
  }
  return { patch: cachedLivePatch, displayPatch: cachedDisplayPatch };
}

export function crearPuenteNativo() {
  const eventSubscriptions = new Map<string, Set<(...args: any[]) => void>>();
  const tauriUnlistenMap = new Map<string, Promise<UnlistenFn>>();

  const on = (channel: string, callback: (...args: any[]) => void) => {
    if (!eventSubscriptions.has(channel)) {
      eventSubscriptions.set(channel, new Set());
    }
    const callbacks = eventSubscriptions.get(channel)!;
    callbacks.add(callback);

    if (esEntornoTauri() && !tauriUnlistenMap.has(channel)) {
      const promise = listen(channel, (event) => {
        const subs = eventSubscriptions.get(channel);
        if (subs) {
          subs.forEach((cb) => cb(event.payload));
        }
      });
      tauriUnlistenMap.set(channel, promise);
    }

    return () => {
      const subs = eventSubscriptions.get(channel);
      if (subs) {
        subs.delete(callback);
        if (subs.size === 0) {
          eventSubscriptions.delete(channel);
          const unlistenPromise = tauriUnlistenMap.get(channel);
          if (unlistenPromise) {
            unlistenPromise.then((unlisten) => unlisten());
            tauriUnlistenMap.delete(channel);
          }
        }
      }
    };
  };

  const genericInvoke = async (channel: string, ...args: any[]): Promise<any> => {
    if (!esEntornoTauri()) {
      return fallbackMock(channel, args);
    }
    try {
      const cmd = channel.replace(/[:-]/g, '_');
      return await invoke(cmd, { payload: args[0], args });
    } catch (err: any) {
      console.error(`[PuenteNativo] Error en invocación Tauri de "${channel}":`, err);
      throw err;
    }
  };

  const send = async (channel: string, ...args: any[]): Promise<void> => {
    if (esEntornoTauri()) {
      try {
        await emit(channel, args.length === 1 ? args[0] : args);
      } catch (err) {
        console.error(`[PuenteNativo] Error al emitir evento Tauri "${channel}":`, err);
      }
    }
  };

  const api = {
    on,
    invoke: genericInvoke,
    send,

    getAppVersion: async (): Promise<string> => {
      if (esEntornoTauri()) {
        try {
          return await invoke('app_get_version');
        } catch {
          return '2.3.2';
        }
      }
      return '2.3.2';
    },

    checkForUpdates: async () => {
      if (esEntornoTauri()) {
        try {
          return await invoke('app_check_update');
        } catch {
          return { available: false, currentVersion: '2.3.2', latestVersion: '2.3.2' };
        }
      }
      return { available: false, currentVersion: '2.3.2', latestVersion: '2.3.2' };
    },

    installUpdate: async (downloadUrl?: string, assetName?: string) => {
      if (esEntornoTauri() && downloadUrl && assetName) {
        return await invoke('app_install_update', {
          payload: { downloadUrl, assetName },
        });
      }
      return null;
    },

    getSettings: (): Promise<AppSettings> => genericInvoke(IPC_CHANNELS.SETTINGS_GET),
    saveSettings: async (settings: Partial<AppSettings>): Promise<{ success: boolean }> => {
      if (!esEntornoTauri() && typeof localStorage !== 'undefined') {
        try {
          const prev = JSON.parse(localStorage.getItem('easy_web_settings') || '{}');
          localStorage.setItem('easy_web_settings', JSON.stringify({ ...prev, ...settings }));
        } catch {
          // Ignorar
        }
      }
      return genericInvoke(IPC_CHANNELS.SETTINGS_SAVE, settings);
    },

    // LCU
    getLcuState: (): Promise<LcuStateInfo> => genericInvoke(IPC_CHANNELS.LCU_GET_STATE),
    testLcuDetection: (manualPath?: string): Promise<LcuDetectionReport> =>
      genericInvoke(IPC_CHANNELS.LCU_TEST_DETECTION, manualPath),
    selectFolder: (): Promise<string | null> => genericInvoke(IPC_CHANNELS.LCU_SELECT_FOLDER),
    setAutoAccept: (params: { enabled: boolean; delaySeconds: number }): Promise<void> =>
      genericInvoke(IPC_CHANNELS.LCU_SET_AUTO_ACCEPT, params),
    getAutoAcceptStatus: () => genericInvoke(IPC_CHANNELS.LCU_GET_AUTO_ACCEPT_STATUS),
    getPickableChampions: (): Promise<number[]> =>
      genericInvoke(IPC_CHANNELS.LCU_GET_PICKABLE_CHAMPIONS),
    getChampSelectSession: (): Promise<any> =>
      genericInvoke(IPC_CHANNELS.LCU_GET_CHAMP_SELECT_SESSION),
    hoverChampion: (
      championId: number,
      actionType?: 'pick' | 'ban'
    ): Promise<{ success: boolean; error?: string }> =>
      genericInvoke(
        IPC_CHANNELS.LCU_HOVER_CHAMPION,
        actionType ? { championId, actionType } : championId
      ),
    banChampion: (
      championId: number,
      lock = false
    ): Promise<{ success: boolean; error?: string }> =>
      genericInvoke('lcu:ban-champion', { championId, lock }),
    applyRunes: (page: RunePage): Promise<{ success: boolean; error?: string }> =>
      genericInvoke(IPC_CHANNELS.LCU_APPLY_RUNES, page),
    applyBuild: (params: {
      championId: number;
      championKey?: string;
      opponentId?: number;
      role?: Role;
      title?: string;
      build: any;
    }): Promise<{ success: boolean; filePath?: string; lcuApplied?: boolean; error?: string }> =>
      genericInvoke(IPC_CHANNELS.LCU_APPLY_BUILD, params),

    // Riot API
    validateKey: (apiKey: string) => genericInvoke(IPC_CHANNELS.RIOT_VALIDATE_KEY, apiKey),
    validateAiKey: (apiKey: string): Promise<{ valid: boolean; statusCode: number; message: string }> =>
      genericInvoke(IPC_CHANNELS.AI_VALIDATE_KEY, apiKey),
    syncAccount: (params: {
      gameName: string;
      tagLine: string;
      platform: PlatformRouting;
      regional: RegionalRouting;
    }) => genericInvoke(IPC_CHANNELS.RIOT_SYNC_ACCOUNT, params),
    getProfile: (puuid: string) => genericInvoke(IPC_CHANNELS.RIOT_GET_PROFILE, puuid),

    // Matchup y Recomendaciones
    getMatchupAdvice: async (params: {
      championId: number;
      opponentId: number;
      role: Role;
      patch: string;
      allies: number[];
      enemies: number[];
      forceRefresh?: boolean;
      viewMode?: 'general' | 'matchup';
      elo?: string;
      askAi?: boolean;
    }) => {
      const { displayPatch } = await resolveDynamicPatch();
      const targetPatch = params.patch ? formatDisplayPatch(params.patch) : displayPatch;
      const elo = params.elo || 'emerald_plus';
      try {
        const isMirrorOrMissing = !params.opponentId || params.opponentId <= 0 || params.opponentId === params.championId;
        const isGeneral = params.viewMode === 'general' || isMirrorOrMissing;
        const effectiveOpponentId = isMirrorOrMissing ? 0 : params.opponentId;
        const key = isGeneral
          ? opggClientInstancia.construirClaveGeneral(params.championId, params.role, elo, targetPatch)
          : opggClientInstancia.construirClaveMatchup(params.championId, params.role, effectiveOpponentId, targetPatch);

        if (!params.forceRefresh) {
          await prewarmSqliteOpGgKey(key);
        }

        let opggData;
        if (isGeneral) {
          const baseAnalysis = await opggClientInstancia.getChampionAnalysis({
            championId: params.championId,
            role: params.role,
            elo,
            patch: targetPatch,
            forceRefresh: params.forceRefresh,
          });
          opggData = await opggClientInstancia.enrichGeneralWithMultiBuilds(baseAnalysis);
        } else {
          opggData = await opggClientInstancia.getLaneMatchupGuide({
            championId: params.championId,
            opponentId: effectiveOpponentId,
            role: params.role,
            patch: targetPatch,
            elo,
            forceRefresh: params.forceRefresh,
          });
        }

        const champName = getChampionName(params.championId);
        const rec = opggClientInstancia.construirRecomendacionDeterminista(
          opggData,
          champName,
          params.role,
          targetPatch,
          isGeneral
        );
        return rec;
      } catch (err) {
        console.warn('[PuenteNativo] Error consultando OP.GG MCP, usando fallback táctico:', err);
        return getAccurateFallbackRecommendation({
          championId: params.championId,
          opponentId: params.opponentId,
          role: params.role,
          patch: targetPatch,
        });
      }
    },

    getDraftRecommendations: async (params: {
      role: Role;
      patch: string;
      allies: number[];
      enemies: number[];
      bans: number[];
      pickableChampionIds?: number[];
      forceRefresh?: boolean;
    }) => {
      try {
        const meta = await opggClientInstancia.getLaneMetaChampions(Boolean(params.forceRefresh));
        const lanePool = meta[params.role] || meta.MIDDLE || [];
        const excluded = new Set([
          ...(params.allies || []),
          ...(params.enemies || []),
          ...(params.bans || []),
        ]);
        const pickableSet =
          params.pickableChampionIds && params.pickableChampionIds.length > 0
            ? new Set(params.pickableChampionIds)
            : null;

        const candidates = lanePool
          .filter(
            (c) =>
              !excluded.has(c.championId) &&
              (!pickableSet || pickableSet.has(c.championId))
          )
          .sort((a, b) => {
            if (a.tier !== b.tier) return a.tier - b.tier;
            return b.winRate - a.winRate;
          })
          .slice(0, 3);

        const picks = candidates.map((c) => {
          const wrPct = c.winRate <= 1 ? (c.winRate * 100).toFixed(1) : c.winRate.toFixed(1);
          return {
            championId: c.championId,
            championName: c.championName,
            role: params.role,
            fitReason: `Tier ${c.tier} en OP.GG con ${wrPct}% de victoria en ${c.play.toLocaleString()} partidas.`,
            localWinrate: Number(wrPct),
            localMatches: c.play,
          };
        });

        const recommendedBans = [...lanePool]
          .filter((c) => !excluded.has(c.championId))
          .sort((a, b) => b.banScore - a.banScore)
          .slice(0, 3)
          .map((c) => ({
            championId: c.championId,
            championName: c.championName,
            reason: `Alta prioridad de bloqueo en el parche (${(c.banRate * 100).toFixed(1)}% ban rate).`,
          }));

        return {
          assignedRole: params.role,
          picks,
          recommendedBans,
          allyCompAnalysis: {
            damageProfile: 'BALANCED',
            hasFrontline: true,
            hasEngage: true,
            hasHardCc: true,
            summary: 'Sugerencias calculadas en tiempo real desde OP.GG Meta Tier List.',
          },
          source: 'ai',
          modelUsed: 'opgg-live-meta',
          generatedAt: Date.now(),
          debugInfo: {
            lcuStatus: 'Sincronizado con OP.GG MCP',
          },
        };
      } catch (err: any) {
        return {
          assignedRole: params.role,
          picks: [],
          source: 'fallback',
          fallbackReason: err?.message || 'Sin conexión a OP.GG MCP',
          generatedAt: Date.now(),
        };
      }
    },

    // Data Dragon
    getChampionCatalog: async () => {
      if (esEntornoTauri()) {
        const res = await genericInvoke(IPC_CHANNELS.DDRAGON_GET_CATALOG);
        if (res?.champions?.length) {
          registrarCampeones(res.champions);
        }
        return res;
      }
      const { patch, displayPatch } = await resolveDynamicPatch();
      return {
        patch,
        displayPatch,
        champions: ALL_CHAMPIONS,
        count: ALL_CHAMPIONS.length,
      };
    },
    getPatchVersion: async (): Promise<string> => {
      const { patch } = await resolveDynamicPatch();
      return patch;
    },
    refreshDataDragon: async (): Promise<{ patch: string; championsCount: number; champions?: any[] }> => {
      if (esEntornoTauri()) {
        const res = await genericInvoke(IPC_CHANNELS.DDRAGON_REFRESH_DATA);
        if (res?.champions?.length) {
          registrarCampeones(res.champions);
        }
        if (res?.patch) {
          cachedLivePatch = res.patch;
          cachedDisplayPatch = formatDisplayPatch(res.patch);
          lastPatchFetchMs = Date.now();
        }
        return res;
      }
      lastPatchFetchMs = 0;
      const { patch } = await resolveDynamicPatch();
      return { patch, championsCount: ALL_CHAMPIONS.length, champions: ALL_CHAMPIONS };
    },
    getPatchDiff: (patch?: string) => genericInvoke(IPC_CHANNELS.PATCH_DIFF_GET, patch),
    getGroundingQuota: () => genericInvoke(IPC_CHANNELS.AI_GET_GROUNDING_QUOTA),
    getLaneMetaChampions: async (forceRefresh = false) => {
      const data = await opggClientInstancia.getLaneMetaChampions(forceRefresh);
      markOpGgSourceStatus('live', 'Meta Tier List OP.GG sincronizada', cachedDisplayPatch);
      return data;
    },
    getChampionSynergies: async (params: {
      championId: number;
      allyRole: Role;
      myRole: Role;
      forceRefresh?: boolean;
    }) => {
      const res = await opggClientInstancia.getChampionSynergies(params);
      markOpGgSourceStatus('live', 'Counters y sinergias OP.GG en vivo', cachedDisplayPatch);
      return res;
    },
    fetchPublicJson: async (url: string) => {
      if (!isAllowedPublicJsonUrl(url)) {
        throw new Error(`URL pública no autorizada: ${url}`);
      }
      if (esEntornoTauri()) {
        return await invoke('http_get_public_json', { payload: url });
      }
      const controller = typeof AbortController !== 'undefined' ? new AbortController() : null;
      const timer = controller ? setTimeout(() => controller.abort(), 8000) : null;
      try {
        const res = await fetch(url, { method: 'GET', signal: controller?.signal });
        if (!res.ok) {
          throw new Error(`HTTP ${res.status} consultando ${url}`);
        }
        return await res.json();
      } finally {
        if (timer) clearTimeout(timer);
      }
    },
    getMerakiProfiles: async (forceRefresh = false) => {
      return await fetchMerakiChampionProfiles(forceRefresh);
    },
    getLiveMetaSourcesStatus: () => {
      return getLiveMetaSourcesStatus();
    },
    refreshLiveMetaSources: async (forceRefresh = false) => {
      await Promise.allSettled([
        fetchMerakiChampionProfiles(forceRefresh),
        fetchLiveDataDragonRuneIds(cachedLivePatch, forceRefresh),
        opggClientInstancia.getLaneMetaChampions(forceRefresh).then(() => {
          markOpGgSourceStatus('live', 'OP.GG MCP activo', cachedDisplayPatch);
        }),
      ]);
      return getLiveMetaSourcesStatus();
    },
    getOpGgMatchup: async (params: {
      championId: number;
      opponentId?: number;
      role: Role;
      patch?: string;
      elo?: string;
      forceRefresh?: boolean;
      viewMode?: 'general' | 'matchup';
    }) => {
      try {
        const isMirrorOrMissing = !params.opponentId || params.opponentId <= 0 || params.opponentId === params.championId;
        if (params.viewMode === 'general' || isMirrorOrMissing) {
          const res = await opggClientInstancia.getChampionAnalysis({
            championId: params.championId,
            role: params.role,
            elo: params.elo,
            patch: params.patch,
            forceRefresh: params.forceRefresh,
          });
          markOpGgSourceStatus('live', 'Análisis y counters OP.GG en vivo', cachedDisplayPatch);
          return res;
        }
        const res = await opggClientInstancia.getLaneMatchupGuide(params as any);
        markOpGgSourceStatus('live', 'Matchup OP.GG en vivo', cachedDisplayPatch);
        return res;
      } catch {
        return genericInvoke(IPC_CHANNELS.OPGG_GET_MATCHUP, params);
      }
    },
    cleanAppAssets: () => genericInvoke(IPC_CHANNELS.LCU_CLEAN_APP_ASSETS),
    getClientVersion: async () => {
      if (esEntornoTauri()) {
        return genericInvoke(IPC_CHANNELS.LCU_GET_CLIENT_VERSION);
      }
      const { patch, displayPatch } = await resolveDynamicPatch();
      return {
        clientVersion: patch,
        ddragonVersion: patch,
        matches: true,
        displayPatch,
      };
    },
    syncLocalAccount: () => genericInvoke(IPC_CHANNELS.LCU_SYNC_LOCAL_ACCOUNT),
    exportDiagnostic: () => genericInvoke(IPC_CHANNELS.SETTINGS_EXPORT_DIAGNOSTIC),

    // In-Game Overlay y Modos
    overlayShow: (): Promise<{ success: boolean }> => genericInvoke(IPC_CHANNELS.OVERLAY_SHOW),
    overlayHide: (): Promise<{ success: boolean }> => genericInvoke(IPC_CHANNELS.OVERLAY_HIDE),
    overlayToggle: (): Promise<{ visible: boolean }> => genericInvoke(IPC_CHANNELS.OVERLAY_TOGGLE),
    overlayGetState: (): Promise<OverlayState> => genericInvoke(IPC_CHANNELS.OVERLAY_GET_STATE),
    getChampionAugments: (params: {
      championId: number;
      mode: TipoModo;
      patch?: string;
    }): Promise<DatosModoCampeon> => genericInvoke(IPC_CHANNELS.MODES_GET_CHAMPION_AUGMENTS, params),
    checkBorderless: (
      installationPath?: string
    ): Promise<{ isBorderless: boolean; windowMode: number; configPath: string }> =>
      genericInvoke(IPC_CHANNELS.MODES_CHECK_BORDERLESS, installationPath),
    applyBorderless: (
      installationPath?: string
    ): Promise<{ success: boolean; configPath: string; previousMode: number }> =>
      genericInvoke(IPC_CHANNELS.MODES_APPLY_BORDERLESS, installationPath),
    getGameMode: (): Promise<TipoModo | null> => genericInvoke(IPC_CHANNELS.LCU_GET_GAME_MODE),
    onGameModeChanged: (cb: (mode: TipoModo | null) => void) => on(IPC_CHANNELS.LCU_GAME_MODE_CHANGED, cb),
    setIgnoreMouseEvents: (ignore: boolean, options?: { forward: boolean }) =>
      send('overlay:set-ignore-mouse-events', { ignore, forward: options?.forward ?? true }),
    reanalyzeScreenAugments: (): Promise<boolean> => genericInvoke('overlay:reanalyze'),
    onOverlayStateChanged: (cb: (state: OverlayState) => void) =>
      on(IPC_CHANNELS.OVERLAY_STATE_CHANGED, cb),

    // Teamfight Tactics (TFT) - Cliente Independiente + Meta + Overlay Acoplado
    getTftState: (): Promise<TftClientState> => genericInvoke(IPC_CHANNELS.TFT_GET_STATE),
    getTftMetaComps: (forceRefresh = false): Promise<TftMetaResponse> =>
      genericInvoke(IPC_CHANNELS.TFT_GET_META_COMPS, { forceRefresh }),
    setTftOverlayVisible: (visible?: boolean): Promise<{ visible: boolean }> =>
      genericInvoke(
        IPC_CHANNELS.TFT_SET_OVERLAY_VISIBLE,
        visible === undefined ? undefined : { visible }
      ),
    setTftOverlayLayout: (params: {
      collapsed?: boolean;
      clickThrough?: boolean;
      dockSide?: 'left' | 'right';
    }): Promise<TftClientState> => genericInvoke(IPC_CHANNELS.TFT_SET_OVERLAY_LAYOUT, params),
    setTftPinnedDeck: (deckId: string | null): Promise<TftClientState> =>
      genericInvoke(IPC_CHANNELS.TFT_SET_PINNED_DECK, { deckId }),
    onTftStateChanged: (cb: (state: TftClientState) => void) =>
      on(IPC_CHANNELS.TFT_STATE_CHANGED, cb),
  };

  return api;
}

/**
 * Mock seguro para ejecuciones en desarrollo web puro o vitest sin Tauri activo.
 */
function fallbackMock(channel: string, args: any[]): any {
  void args;
  if (channel === IPC_CHANNELS.OVERLAY_GET_STATE) {
    return Promise.resolve({
      visible: false,
      championId: 0,
      championName: 'Desconocido',
      mode: 'aram_mayhem',
      cards: [],
      bestCardIndex: null,
      isAnalyzing: false,
    });
  }
  if (channel === IPC_CHANNELS.SETTINGS_GET) {
    let saved: any = {};
    if (typeof localStorage !== 'undefined') {
      try {
        saved = JSON.parse(localStorage.getItem('easy_web_settings') || '{}');
      } catch {
        saved = {};
      }
    }
    return Promise.resolve({
      ...DEFAULT_APP_SETTINGS,
      onboardingCompleted: true,
      ...saved,
    });
  }
  if (channel === IPC_CHANNELS.LCU_GET_STATE) {
    return Promise.resolve({
      state: 'disconnected',
      connected: false,
      gameflow: 'None',
      phase: 'None',
      isPermissionError: false,
    });
  }
  if (channel === IPC_CHANNELS.LCU_GET_GAME_MODE) {
    return Promise.resolve(null);
  }
  if (channel === IPC_CHANNELS.LCU_GET_AUTO_ACCEPT_STATUS) {
    return Promise.resolve({
      enabled: true,
      delaySeconds: 2,
      humanVariance: true,
      lastAction: 'En espera de partida (Vista previa web)',
      lastActionTimestamp: Date.now(),
    });
  }
  if (channel === IPC_CHANNELS.MODES_CHECK_BORDERLESS) {
    return Promise.resolve({
      isBorderless: true,
      windowMode: 1,
      configPath: 'Config/game.cfg (Preview)',
    });
  }
  if (channel === IPC_CHANNELS.AI_GET_GROUNDING_QUOTA) {
    return Promise.resolve({
      groundingAvailable: true,
      quotaNote: 'OP.GG MCP activo sin consumo de cuota IA',
      groundingUsedToday: 0,
      standardRequestsToday: 0,
      standardDailyLimit: 1500,
    });
  }
  if (channel === IPC_CHANNELS.RIOT_GET_PROFILE) {
    return Promise.resolve({
      account: {
        puuid: 'preview-puuid',
        gameName: 'Invocador',
        tagLine: 'LAN',
        platform: 'la1',
        regional: 'americas',
        profileIconId: 588,
        summonerLevel: 184,
        tier: 'EMERALD',
        rank: 'II',
        leaguePoints: 68,
        updatedAt: Date.now(),
      },
      matches: [
        {
          matchId: 'LA1_1001',
          puuid: 'preview-puuid',
          gameCreation: Date.now() - 3600000,
          gameDuration: 1840,
          gameVersion: cachedLivePatch,
          queueId: 420,
          championId: 103,
          championName: 'Ahri',
          role: 'MIDDLE',
          win: true,
          kills: 9,
          deaths: 2,
          assists: 7,
          kda: 8.0,
          cs: 224,
          csPerMinute: 7.3,
          goldEarned: 14500,
          damageDealt: 26800,
          items: [3118, 4645, 3157, 3089, 3020],
          primaryStyleId: 8100,
          subStyleId: 8300,
          selectedPerks: [8112, 8139, 8140, 8106, 8304, 8345, 5008, 5008, 5011],
        },
        {
          matchId: 'LA1_1002',
          puuid: 'preview-puuid',
          gameCreation: Date.now() - 7200000,
          gameDuration: 1650,
          gameVersion: cachedLivePatch,
          queueId: 420,
          championId: 24,
          championName: 'Jax',
          role: 'TOP',
          win: false,
          kills: 4,
          deaths: 5,
          assists: 3,
          kda: 1.4,
          cs: 182,
          csPerMinute: 6.6,
          goldEarned: 10400,
          damageDealt: 15200,
          items: [3078, 6610, 3053, 3047],
          primaryStyleId: 8000,
          subStyleId: 8400,
          selectedPerks: [8010, 9111, 9104, 8299, 8446, 8451, 5005, 5008, 5011],
        },
      ],
    });
  }
  if (channel === IPC_CHANNELS.LCU_GET_PICKABLE_CHAMPIONS) {
    return Promise.resolve([]);
  }
  if (channel === IPC_CHANNELS.LCU_GET_CHAMP_SELECT_SESSION) {
    return Promise.resolve(null);
  }
  if (channel === IPC_CHANNELS.TFT_GET_STATE) {
    return Promise.resolve({ ...DEFAULT_TFT_CLIENT_STATE });
  }
  if (channel === IPC_CHANNELS.TFT_SET_OVERLAY_VISIBLE) {
    return Promise.resolve({ visible: Boolean(args[0]?.visible ?? true) });
  }
  if (channel === IPC_CHANNELS.TFT_SET_OVERLAY_LAYOUT || channel === IPC_CHANNELS.TFT_SET_PINNED_DECK) {
    return Promise.resolve({
      ...DEFAULT_TFT_CLIENT_STATE,
      ...(args[0]?.collapsed !== undefined ? { overlayCollapsed: Boolean(args[0].collapsed) } : {}),
      ...(args[0]?.clickThrough !== undefined ? { overlayClickThrough: Boolean(args[0].clickThrough) } : {}),
      ...(args[0]?.deckId !== undefined ? { pinnedDeckId: args[0].deckId } : {}),
    });
  }
  if (channel === IPC_CHANNELS.TFT_GET_META_COMPS) {
    return Promise.resolve({
      setNumber: 19,
      patch: '19.1c',
      ddragonVersion: cachedLivePatch,
      source: 'web_preview',
      updatedAt: Date.now(),
      decks: [],
    } satisfies TftMetaResponse);
  }
  return Promise.resolve({ success: true });
}

// Inyectar en el entorno global de forma inmediata si estamos en el navegador
if (typeof window !== 'undefined') {
  const puente = crearPuenteNativo();
  (window as any).api = puente;
  (window as any).electronAPI = puente;
}
