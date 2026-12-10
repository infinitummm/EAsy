/**
 * Capa de Meta en Tiempo Real Multi-Fuente (cero API keys requeridas).
 * Agrega 4 fuentes vivas con caché TTL:
 * 1. OP.GG MCP live (meta tier list, análisis de campeón, counters, sinergias)
 * 2. Riot Data Dragon live (versions.json, runesReforged.json, item.json)
 * 3. CommunityDragon live (es_mx/v1/perks.json)
 * 4. Meraki Analytics live (cdn.merakianalytics.com/.../champions.json)
 */

import { getChampionById } from './champions';
import { getChampionArchetypeRole } from './roleDetection';
import { toDdragonVersion } from './patchUtils';

export type LiveSourceId = 'opgg' | 'ddragon' | 'cdragon' | 'meraki';

export type LiveSourceState = 'live' | 'cached' | 'fallback' | 'idle';

export interface LiveMetaSourceStatus {
  id: LiveSourceId;
  name: string;
  state: LiveSourceState;
  lastUpdated: number | null;
  patch?: string;
  details?: string;
}

export interface LiveMetaSourcesStatus {
  sources: Record<LiveSourceId, LiveMetaSourceStatus>;
  liveCount: number;
  totalCount: number;
  summaryLabel: string;
  updatedAt: number;
}

export type ChampionDamageType = 'AD' | 'AP' | 'HYBRID' | 'TANK';

export type TacticalClassTag =
  | 'TANK'
  | 'FIGHTER'
  | 'ASSASSIN'
  | 'MAGE'
  | 'MARKSMAN'
  | 'SUPPORT'
  | 'ENCHANTER'
  | 'DIVER'
  | 'POKE'
  | 'ENGAGE'
  | 'PEEL'
  | 'CC_HEAVY';

export interface MerakiChampionProfile {
  id: number;
  key: string;
  name: string;
  roles: string[];
  positions: string[];
  attackType: 'MELEE' | 'RANGED';
  adaptiveType: 'PHYSICAL_DAMAGE' | 'MAGIC_DAMAGE' | 'MIXED_DAMAGE';
  resource: string;
}

export interface ChampionTacticalProfile {
  championId: number;
  championName: string;
  damageType: ChampionDamageType;
  primaryClass: TacticalClassTag;
  tags: TacticalClassTag[];
  rangeType: 'MELEE' | 'RANGED';
  hasHardCc: boolean;
  isFrontline: boolean;
  isEngage: boolean;
  isDiveOrAssassin: boolean;
  isPoke: boolean;
  source: 'meraki_live' | 'static_fallback';
}

export interface LiveDataDragonSnapshot {
  patch: string;
  runeIds: number[];
  styleIds: number[];
  itemCount: number;
  cdragonPerkIds: number[];
  fetchedAt: number;
}

const ALLOWED_PUBLIC_HOSTS = new Set([
  'ddragon.leagueoflegends.com',
  'raw.communitydragon.org',
  'cdn.merakianalytics.com',
]);

const MERAKI_URL = 'https://cdn.merakianalytics.com/riot/lol/resources/latest/en-US/champions.json';
const CDRAGON_PERKS_URL =
  'https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/es_mx/v1/perks.json';
const DDRAGON_VERSIONS_URL = 'https://ddragon.leagueoflegends.com/api/versions.json';

const MERAKI_TTL_MS = 6 * 60 * 60 * 1000;
const DDRAGON_TTL_MS = 6 * 60 * 60 * 1000;

let merakiCache: { expiresAt: number; profiles: Record<number, MerakiChampionProfile> } | null = null;
let ddragonCache: { expiresAt: number; snapshot: LiveDataDragonSnapshot } | null = null;

const sourceStatusMap: Record<LiveSourceId, LiveMetaSourceStatus> = {
  opgg: {
    id: 'opgg',
    name: 'OP.GG MCP',
    state: 'idle',
    lastUpdated: null,
    details: 'Listo para consultar',
  },
  ddragon: {
    id: 'ddragon',
    name: 'Riot Data Dragon',
    state: 'idle',
    lastUpdated: null,
    patch: '16.24.1',
    details: 'Sin consultar aún',
  },
  cdragon: {
    id: 'cdragon',
    name: 'CommunityDragon',
    state: 'idle',
    lastUpdated: null,
    details: 'Sin consultar aún',
  },
  meraki: {
    id: 'meraki',
    name: 'Meraki Analytics',
    state: 'idle',
    lastUpdated: null,
    details: 'Sin consultar aún',
  },
};

export function markOpGgSourceStatus(state: LiveSourceState, details?: string, patch?: string): void {
  sourceStatusMap.opgg = {
    ...sourceStatusMap.opgg,
    state,
    lastUpdated: Date.now(),
    patch: patch || sourceStatusMap.opgg.patch,
    details: details || sourceStatusMap.opgg.details,
  };
}

export function isAllowedPublicJsonUrl(rawUrl: string): boolean {
  try {
    const parsed = new URL(rawUrl.trim());
    if (parsed.protocol !== 'https:') return false;
    if (parsed.username || parsed.password || parsed.port) return false;
    return ALLOWED_PUBLIC_HOSTS.has(parsed.hostname.toLowerCase());
  } catch {
    return false;
  }
}

export async function fetchAllowedPublicJson<T = any>(url: string): Promise<T> {
  if (!isAllowedPublicJsonUrl(url)) {
    throw new Error(`URL pública no permitida: ${url}`);
  }

  if (typeof window !== 'undefined') {
    const apiAny = (window as any).api;
    if (apiAny && typeof apiAny.fetchPublicJson === 'function') {
      return (await apiAny.fetchPublicJson(url)) as T;
    }

    if ('__TAURI_INTERNALS__' in window) {
      const { invoke } = await import('@tauri-apps/api/core');
      return (await invoke('http_get_public_json', { payload: url })) as T;
    }
  }

  const controller = typeof AbortController !== 'undefined' ? new AbortController() : null;
  const timeoutId = controller ? setTimeout(() => controller.abort(), 8000) : null;
  try {
    const res = await fetch(url, {
      method: 'GET',
      signal: controller?.signal,
    });
    if (!res.ok) {
      throw new Error(`HTTP ${res.status} consultando ${url}`);
    }
    return (await res.json()) as T;
  } finally {
    if (timeoutId) clearTimeout(timeoutId);
  }
}

/**
 * Descarga y cachea perfiles tácticos de campeones desde Meraki Analytics CDN.
 */
export async function fetchMerakiChampionProfiles(
  forceRefresh = false
): Promise<Record<number, MerakiChampionProfile>> {
  if (!forceRefresh && merakiCache && merakiCache.expiresAt > Date.now()) {
    return merakiCache.profiles;
  }

  try {
    const raw = await fetchAllowedPublicJson<Record<string, any> | any[]>(MERAKI_URL);
    const profiles: Record<number, MerakiChampionProfile> = {};
    const entries = Array.isArray(raw) ? raw : Object.values(raw || {});

    for (const item of entries) {
      if (!item || typeof item !== 'object') continue;
      const id = Number(item.id);
      if (!id || Number.isNaN(id)) continue;

      const rawAdaptive = String(item.adaptiveType || item.damageType || '').toUpperCase();
      const adaptiveType: MerakiChampionProfile['adaptiveType'] = rawAdaptive.includes('MAGIC')
        ? 'MAGIC_DAMAGE'
        : rawAdaptive.includes('MIXED')
        ? 'MIXED_DAMAGE'
        : 'PHYSICAL_DAMAGE';

      const rawAttack = String(item.attackType || '').toUpperCase();
      const attackType: MerakiChampionProfile['attackType'] =
        rawAttack === 'RANGED' ? 'RANGED' : 'MELEE';

      const roles: string[] = Array.isArray(item.roles)
        ? item.roles.map((r: any) => String(r).toUpperCase())
        : [];
      const positions: string[] = Array.isArray(item.positions)
        ? item.positions.map((p: any) => String(p).toUpperCase())
        : [];

      profiles[id] = {
        id,
        key: String(item.key || ''),
        name: String(item.name || getChampionById(id)?.name || `Champion ${id}`),
        roles,
        positions,
        attackType,
        adaptiveType,
        resource: String(item.resource || ''),
      };
    }

    const count = Object.keys(profiles).length;
    if (count > 0) {
      merakiCache = { expiresAt: Date.now() + MERAKI_TTL_MS, profiles };
      sourceStatusMap.meraki = {
        id: 'meraki',
        name: 'Meraki Analytics',
        state: 'live',
        lastUpdated: Date.now(),
        details: `${count} campeones en vivo`,
      };
      return profiles;
    }
  } catch (err) {
    sourceStatusMap.meraki = {
      id: 'meraki',
      name: 'Meraki Analytics',
      state: merakiCache ? 'cached' : 'fallback',
      lastUpdated: merakiCache ? sourceStatusMap.meraki.lastUpdated : Date.now(),
      details: err instanceof Error ? err.message : 'Usando matriz táctica local',
    };
  }

  return merakiCache?.profiles || {};
}

/**
 * Obtiene versiones, runas e ítems vivos desde Riot Data Dragon + CommunityDragon perks.json.
 */
export async function fetchLiveDataDragonRuneIds(
  patch?: string,
  forceRefresh = false
): Promise<LiveDataDragonSnapshot> {
  if (!forceRefresh && ddragonCache && ddragonCache.expiresAt > Date.now()) {
    return ddragonCache.snapshot;
  }

  let resolvedPatch = toDdragonVersion(patch || '16.24.1');
  try {
    const versions = await fetchAllowedPublicJson<string[]>(DDRAGON_VERSIONS_URL);
    if (Array.isArray(versions) && versions[0]) {
      resolvedPatch = versions[0];
    }
  } catch {
    // Mantener resolvedPatch fallback
  }

  const runeIdsSet = new Set<number>();
  const styleIdsSet = new Set<number>();
  let itemCount = 0;

  try {
    const runesUrl = `https://ddragon.leagueoflegends.com/cdn/${resolvedPatch}/data/es_MX/runesReforged.json`;
    const itemsUrl = `https://ddragon.leagueoflegends.com/cdn/${resolvedPatch}/data/es_MX/item.json`;
    const [runesJson, itemsJson] = await Promise.all([
      fetchAllowedPublicJson<any[]>(runesUrl),
      fetchAllowedPublicJson<any>(itemsUrl).catch(() => null),
    ]);

    if (Array.isArray(runesJson)) {
      for (const tree of runesJson) {
        if (typeof tree?.id === 'number') styleIdsSet.add(tree.id);
        for (const slot of tree?.slots || []) {
          for (const rune of slot?.runes || []) {
            if (typeof rune?.id === 'number') runeIdsSet.add(rune.id);
          }
        }
      }
    }

    if (itemsJson && itemsJson.data && typeof itemsJson.data === 'object') {
      itemCount = Object.keys(itemsJson.data).length;
    }

    sourceStatusMap.ddragon = {
      id: 'ddragon',
      name: 'Riot Data Dragon',
      state: 'live',
      lastUpdated: Date.now(),
      patch: resolvedPatch,
      details: `${runeIdsSet.size} runas · ${itemCount} ítems`,
    };
  } catch (err) {
    sourceStatusMap.ddragon = {
      id: 'ddragon',
      name: 'Riot Data Dragon',
      state: 'fallback',
      lastUpdated: Date.now(),
      patch: resolvedPatch,
      details: err instanceof Error ? err.message : 'Fallback local 16.24.1',
    };
  }

  const cdragonPerkIds: number[] = [];
  try {
    const perksJson = await fetchAllowedPublicJson<any[]>(CDRAGON_PERKS_URL);
    if (Array.isArray(perksJson)) {
      for (const p of perksJson) {
        if (typeof p?.id === 'number' && p.id > 0) {
          cdragonPerkIds.push(p.id);
          runeIdsSet.add(p.id);
        }
      }
      sourceStatusMap.cdragon = {
        id: 'cdragon',
        name: 'CommunityDragon',
        state: 'live',
        lastUpdated: Date.now(),
        details: `${cdragonPerkIds.length} perks es_mx`,
      };
    }
  } catch (err) {
    sourceStatusMap.cdragon = {
      id: 'cdragon',
      name: 'CommunityDragon',
      state: 'fallback',
      lastUpdated: Date.now(),
      details: err instanceof Error ? err.message : 'Sin conexión a CDragon',
    };
  }

  const snapshot: LiveDataDragonSnapshot = {
    patch: resolvedPatch,
    runeIds: Array.from(runeIdsSet),
    styleIds: Array.from(styleIdsSet),
    itemCount,
    cdragonPerkIds,
    fetchedAt: Date.now(),
  };

  ddragonCache = { expiresAt: Date.now() + DDRAGON_TTL_MS, snapshot };
  return snapshot;
}

export function getLiveMetaSourcesStatus(): LiveMetaSourcesStatus {
  const sources = {
    opgg: { ...sourceStatusMap.opgg },
    ddragon: { ...sourceStatusMap.ddragon },
    cdragon: { ...sourceStatusMap.cdragon },
    meraki: { ...sourceStatusMap.meraki },
  };
  const values = Object.values(sources);
  const liveCount = values.filter((s) => s.state === 'live' || s.state === 'cached').length;
  return {
    sources,
    liveCount,
    totalCount: values.length,
    summaryLabel: `${liveCount}/${values.length} fuentes en vivo`,
    updatedAt: Date.now(),
  };
}

// ==========================================
// Matriz Táctica Estática Rápida + Fusión Meraki
// ==========================================

interface StaticTacticalHint {
  damageType: ChampionDamageType;
  primaryClass: TacticalClassTag;
  tags: TacticalClassTag[];
  rangeType: 'MELEE' | 'RANGED';
  hasHardCc?: boolean;
  isFrontline?: boolean;
  isEngage?: boolean;
  isDiveOrAssassin?: boolean;
  isPoke?: boolean;
}

const STATIC_TACTICAL_PROFILES: Record<number, StaticTacticalHint> = {
  // Tanks & Heavy Frontline / Engage
  54: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Malphite
  516: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Ornn
  14: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Sion
  31: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Cho'Gath
  897: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'PEEL', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // K'Sante
  98: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'PEEL', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Shen
  113: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Sejuani
  154: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Zac
  32: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Amumu
  33: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Rammus
  78: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'PEEL', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Poppy
  57: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Maokai
  89: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Leona
  111: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Nautilus
  12: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'PEEL', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Alistar
  526: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Rell
  201: { damageType: 'TANK', primaryClass: 'TANK', tags: ['TANK', 'PEEL', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Braum
  412: { damageType: 'TANK', primaryClass: 'SUPPORT', tags: ['SUPPORT', 'PEEL', 'ENGAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isFrontline: true, isEngage: true }, // Thresh
  53: { damageType: 'TANK', primaryClass: 'SUPPORT', tags: ['SUPPORT', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Blitzcrank
  497: { damageType: 'TANK', primaryClass: 'SUPPORT', tags: ['SUPPORT', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isEngage: true }, // Rakan

  // Bruisers / Fighters / Divers (AD & AP)
  266: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Aatrox
  122: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Darius
  86: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER'], rangeType: 'MELEE', isFrontline: true }, // Garen
  24: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isDiveOrAssassin: true }, // Jax
  82: { damageType: 'AP', primaryClass: 'FIGHTER', tags: ['FIGHTER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Mordekaiser
  887: { damageType: 'AP', primaryClass: 'FIGHTER', tags: ['FIGHTER'], rangeType: 'MELEE', isFrontline: true }, // Gwen
  114: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER'], rangeType: 'MELEE' }, // Fiora
  164: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER', 'ENGAGE'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true, isEngage: true }, // Camille
  875: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Sett
  58: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true }, // Renekton
  92: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true }, // Riven
  39: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Irelia
  799: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', isDiveOrAssassin: true }, // Ambessa
  64: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Lee Sin
  59: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'ENGAGE', 'DIVER', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true, isDiveOrAssassin: true }, // Jarvan IV
  254: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'ENGAGE', 'DIVER', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true, isDiveOrAssassin: true }, // Vi
  62: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'ENGAGE', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true, isDiveOrAssassin: true }, // Wukong
  234: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Viego
  233: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Briar
  120: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'ENGAGE', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true, isDiveOrAssassin: true }, // Hecarim
  56: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER', 'ASSASSIN'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true, isEngage: true }, // Nocturne
  876: { damageType: 'AP', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'MAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true }, // Lillia

  // Assassins
  238: { damageType: 'AD', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', isDiveOrAssassin: true }, // Zed
  91: { damageType: 'AD', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', isDiveOrAssassin: true }, // Talon
  246: { damageType: 'AD', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Qiyana
  121: { damageType: 'AD', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', isDiveOrAssassin: true }, // Kha'Zix
  107: { damageType: 'AD', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', isDiveOrAssassin: true }, // Rengar
  55: { damageType: 'AP', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', isDiveOrAssassin: true }, // Katarina
  84: { damageType: 'AP', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', isDiveOrAssassin: true }, // Akali
  105: { damageType: 'AP', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Fizz
  7: { damageType: 'AP', primaryClass: 'ASSASSIN', tags: ['ASSASSIN', 'MAGE'], rangeType: 'RANGED', hasHardCc: true, isDiveOrAssassin: true }, // LeBlanc
  245: { damageType: 'AP', primaryClass: 'ASSASSIN', tags: ['ASSASSIN', 'FIGHTER'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Ekko
  28: { damageType: 'AP', primaryClass: 'ASSASSIN', tags: ['ASSASSIN'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Evelynn
  777: { damageType: 'AD', primaryClass: 'ASSASSIN', tags: ['ASSASSIN', 'FIGHTER', 'ENGAGE'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true, isEngage: true }, // Yone
  157: { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'ASSASSIN'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Yasuo
  555: { damageType: 'AD', primaryClass: 'ASSASSIN', tags: ['ASSASSIN', 'SUPPORT'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Pyke

  // Mages (Control, Anti-Dive, Poke, Battlemage)
  103: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE'], rangeType: 'RANGED', hasHardCc: true }, // Ahri
  61: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true }, // Orianna
  134: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true }, // Syndra
  112: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE'], rangeType: 'RANGED', hasHardCc: true }, // Viktor
  127: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'PEEL', 'ENGAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isEngage: true }, // Lissandra
  90: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'PEEL', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true }, // Malzahar
  711: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'PEEL', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true }, // Vex
  3: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'TANK', 'PEEL', 'ENGAGE', 'CC_HEAVY'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true, isEngage: true }, // Galio
  517: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isDiveOrAssassin: true }, // Sylas
  99: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isPoke: true }, // Lux
  101: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE'], rangeType: 'RANGED', hasHardCc: true, isPoke: true }, // Xerath
  115: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Ziggs
  910: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isPoke: true }, // Hwei
  161: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE'], rangeType: 'RANGED', hasHardCc: true, isPoke: true }, // Vel'Koz
  69: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE'], rangeType: 'RANGED', hasHardCc: true }, // Cassiopeia
  136: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE'], rangeType: 'RANGED', hasHardCc: true }, // Aurelion Sol
  34: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'PEEL', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true }, // Anivia
  4: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true }, // Twisted Fate
  1: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'ENGAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isEngage: true }, // Annie
  63: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE'], rangeType: 'RANGED', hasHardCc: true, isPoke: true }, // Brand
  143: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE', 'PEEL', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isPoke: true }, // Zyra
  893: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'ASSASSIN'], rangeType: 'RANGED', isDiveOrAssassin: true }, // Aurora
  800: { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Mel

  // Marksmen / ADCs
  51: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Caitlyn
  222: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED' }, // Jinx
  22: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'ENGAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isEngage: true, isPoke: true }, // Ashe
  81: { damageType: 'HYBRID', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Ezreal
  145: { damageType: 'HYBRID', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'ASSASSIN'], rangeType: 'RANGED', isDiveOrAssassin: true }, // Kai'Sa
  67: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED', hasHardCc: true }, // Vayne
  202: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'POKE'], rangeType: 'RANGED', hasHardCc: true, isPoke: true }, // Jhin
  498: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'PEEL'], rangeType: 'RANGED', hasHardCc: true }, // Xayah
  110: { damageType: 'HYBRID', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'POKE', 'ENGAGE'], rangeType: 'RANGED', hasHardCc: true, isPoke: true, isEngage: true }, // Varus
  21: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED' }, // Miss Fortune
  901: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Smolder
  29: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED' }, // Twitch
  236: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED' }, // Lucian
  360: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'DIVER'], rangeType: 'RANGED', isDiveOrAssassin: true }, // Samira
  96: { damageType: 'HYBRID', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Kog'Maw
  104: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'FIGHTER'], rangeType: 'RANGED' }, // Graves
  203: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED' }, // Kindred
  42: { damageType: 'HYBRID', primaryClass: 'MARKSMAN', tags: ['MARKSMAN', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Corki
  804: { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED' }, // Yunara

  // Enchanters
  117: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT', 'PEEL'], rangeType: 'RANGED', hasHardCc: true }, // Lulu
  267: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT', 'PEEL'], rangeType: 'RANGED', hasHardCc: true }, // Nami
  40: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT', 'PEEL'], rangeType: 'RANGED', hasHardCc: true }, // Janna
  16: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT', 'PEEL'], rangeType: 'RANGED' }, // Soraka
  902: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT', 'PEEL'], rangeType: 'RANGED' }, // Milio
  37: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT'], rangeType: 'RANGED', hasHardCc: true }, // Sona
  350: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT'], rangeType: 'RANGED' }, // Yuumi
  888: { damageType: 'AP', primaryClass: 'ENCHANTER', tags: ['ENCHANTER', 'SUPPORT', 'PEEL', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true }, // Renata Glasc
  432: { damageType: 'AP', primaryClass: 'SUPPORT', tags: ['SUPPORT', 'ENGAGE', 'CC_HEAVY'], rangeType: 'RANGED', hasHardCc: true, isEngage: true }, // Bard
  235: { damageType: 'AD', primaryClass: 'SUPPORT', tags: ['SUPPORT', 'MARKSMAN', 'POKE'], rangeType: 'RANGED', isPoke: true }, // Senna
};

function inferDefaultProfileByRole(championId: number, name: string): StaticTacticalHint {
  const role = getChampionArchetypeRole(championId);
  if (role === 'BOTTOM') {
    return { damageType: 'AD', primaryClass: 'MARKSMAN', tags: ['MARKSMAN'], rangeType: 'RANGED' };
  }
  if (role === 'MIDDLE') {
    return { damageType: 'AP', primaryClass: 'MAGE', tags: ['MAGE'], rangeType: 'RANGED', hasHardCc: true };
  }
  if (role === 'UTILITY') {
    return { damageType: 'AP', primaryClass: 'SUPPORT', tags: ['SUPPORT', 'PEEL'], rangeType: 'RANGED', hasHardCc: true };
  }
  if (role === 'JUNGLE') {
    return { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER', 'DIVER'], rangeType: 'MELEE', hasHardCc: true, isFrontline: true };
  }
  return { damageType: 'AD', primaryClass: 'FIGHTER', tags: ['FIGHTER'], rangeType: 'MELEE', isFrontline: true };
}

/**
 * Devuelve el perfil táctico del campeón fusionando Meraki Analytics en vivo (si está en caché)
 * con el fallback estático instantáneo por clase y rol.
 */
export function getChampionTacticalProfile(championId: number): ChampionTacticalProfile {
  const champName = getChampionById(championId)?.name || `Campeón ${championId}`;
  const base = STATIC_TACTICAL_PROFILES[championId] || inferDefaultProfileByRole(championId, champName);
  const meraki = merakiCache?.profiles?.[championId];

  if (!meraki) {
    return {
      championId,
      championName: champName,
      damageType: base.damageType,
      primaryClass: base.primaryClass,
      tags: [...base.tags],
      rangeType: base.rangeType,
      hasHardCc: Boolean(base.hasHardCc),
      isFrontline: Boolean(base.isFrontline),
      isEngage: Boolean(base.isEngage),
      isDiveOrAssassin: Boolean(base.isDiveOrAssassin),
      isPoke: Boolean(base.isPoke),
      source: 'static_fallback',
    };
  }

  const merakiRoles = new Set(meraki.roles);
  const tags = new Set<TacticalClassTag>(base.tags);
  if (merakiRoles.has('TANK') || merakiRoles.has('VANGUARD') || merakiRoles.has('WARDEN')) tags.add('TANK');
  if (merakiRoles.has('ASSASSIN')) tags.add('ASSASSIN');
  if (merakiRoles.has('MAGE') || merakiRoles.has('BURST') || merakiRoles.has('BATTLEMAGE')) tags.add('MAGE');
  if (merakiRoles.has('ARTILLERY')) tags.add('POKE');
  if (merakiRoles.has('MARKSMAN')) tags.add('MARKSMAN');
  if (merakiRoles.has('ENCHANTER')) tags.add('ENCHANTER');
  if (merakiRoles.has('FIGHTER') || merakiRoles.has('JUGGERNAUT') || merakiRoles.has('SKIRMISHER')) tags.add('FIGHTER');
  if (merakiRoles.has('DIVER')) tags.add('DIVER');

  const isTankClass = base.primaryClass === 'TANK' || (merakiRoles.has('TANK') && base.damageType === 'TANK');
  const damageType: ChampionDamageType = isTankClass
    ? 'TANK'
    : meraki.adaptiveType === 'MAGIC_DAMAGE'
    ? 'AP'
    : meraki.adaptiveType === 'MIXED_DAMAGE'
    ? 'HYBRID'
    : meraki.adaptiveType === 'PHYSICAL_DAMAGE'
    ? 'AD'
    : base.damageType;

  return {
    championId,
    championName: meraki.name || champName,
    damageType,
    primaryClass: base.primaryClass,
    tags: Array.from(tags),
    rangeType: meraki.attackType || base.rangeType,
    hasHardCc: Boolean(base.hasHardCc || tags.has('TANK') || tags.has('CC_HEAVY')),
    isFrontline: Boolean(base.isFrontline || tags.has('TANK') || (meraki.attackType === 'MELEE' && tags.has('FIGHTER'))),
    isEngage: Boolean(base.isEngage || merakiRoles.has('VANGUARD') || tags.has('ENGAGE')),
    isDiveOrAssassin: Boolean(base.isDiveOrAssassin || tags.has('ASSASSIN') || tags.has('DIVER')),
    isPoke: Boolean(base.isPoke || tags.has('POKE')),
    source: 'meraki_live',
  };
}
