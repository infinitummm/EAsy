import React, { useState, useEffect, useMemo, useRef } from 'react';
import {
  MetaLaneChampion,
  Role,
  AppSettings,
  OpGgCounterEntry,
  OpGgSynergyEntry,
} from '../../shared/types';
import { ALL_CHAMPIONS, getChampionName, getChampionIconUrl } from '../../shared/champions';
import { getChampionArchetypeRole } from '../../shared/roleDetection';
import { computeTeamCounterPicks, type TeamCounterCandidate } from '../../shared/teamCounterEngine';
import {
  fetchMerakiChampionProfiles,
  getLiveMetaSourcesStatus,
  type LiveMetaSourcesStatus,
  type MerakiChampionProfile,
} from '../../shared/realTimeMeta';
import { OpGgClient } from '../../main/opgg/OpGgClient';
import { Ban, Sparkles, RefreshCw, Check, Plus, Flame, Swords, Search, X, ShieldAlert } from 'lucide-react';

interface MetaSuggestionsPanelProps {
  initialRole?: Role;
  settings: AppSettings;
  onSaveSettings: (partial: Partial<AppSettings>) => void;
  isLiveChampSelect?: boolean;
  isMyBanTurn?: boolean;
  isMyPickTurn?: boolean;
  revealedEnemies?: Array<{ championId: number; championName?: string; role: Role }>;
  revealedAllies?: Array<{ championId: number; championName?: string; role: Role }>;
  bannedIds?: number[];
  pickableIds?: number[];
  opggLiveCounters?: Record<number, OpGgCounterEntry[]>;
  opggStrongCounters?: Record<number, OpGgCounterEntry[]>;
  allySynergies?: Record<number, OpGgSynergyEntry[]>;
  onHoverChampion?: (championId: number) => void;
  onBanChampion?: (championId: number, lock?: boolean) => void;
  onInspectChampionBuild?: (championId: number, role: Role) => void;
  patchVersion?: string;
  displayPatch?: string;
}

const QUICK_SIM_ENEMY_IDS = [122, 238, 54, 103, 222, 64, 412, 89];

const ROLE_LABELS: Record<Role, string> = {
  TOP: 'TOP (Superior)',
  JUNGLE: 'JUNGLE (Jungla)',
  MIDDLE: 'MID (Central)',
  BOTTOM: 'ADC (Tirador)',
  UTILITY: 'SUPP (Soporte)',
  FILL: 'FILL (Polivalente)',
};

const SELECTABLE_ROLES: Role[] = ['TOP', 'JUNGLE', 'MIDDLE', 'BOTTOM', 'UTILITY'];

const fallbackOpggClient = new OpGgClient();

export const MetaSuggestionsPanel: React.FC<MetaSuggestionsPanelProps> = ({
  initialRole = 'MIDDLE',
  settings,
  onSaveSettings,
  isLiveChampSelect = false,
  isMyBanTurn = false,
  isMyPickTurn = false,
  revealedEnemies = [],
  revealedAllies = [],
  bannedIds = [],
  pickableIds = [],
  opggLiveCounters = {},
  opggStrongCounters = {},
  allySynergies = {},
  onHoverChampion,
  onBanChampion,
  onInspectChampionBuild,
  patchVersion = '16.24.1',
  displayPatch = '26.24',
}) => {
  const [selectedRole, setSelectedRole] = useState<Role>(
    initialRole && initialRole !== 'FILL' ? initialRole : 'MIDDLE'
  );
  const [suggestionMode, setSuggestionMode] = useState<'ban' | 'pick'>(
    revealedEnemies.length > 0 ? 'pick' : 'ban'
  );
  const [metaByRole, setMetaByRole] = useState<Record<Role, MetaLaneChampion[]> | null>(null);
  const [loading, setLoading] = useState<boolean>(false);
  const [actionFeedback, setActionFeedback] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState<string>('');

  // Simulador interactivo de equipo enemigo (hasta 5 rivales)
  const [simulatedEnemies, setSimulatedEnemies] = useState<
    Array<{ championId: number; championName: string; role: Role }>
  >([]);
  const [simSearch, setSimSearch] = useState<string>('');
  const [simEnemyRole, setSimEnemyRole] = useState<Role>('TOP');
  const [localOpggCounters, setLocalOpggCounters] = useState<Record<number, OpGgCounterEntry[]>>({});
  const [localOpggStrongCounters, setLocalOpggStrongCounters] = useState<Record<number, OpGgCounterEntry[]>>({});
  const [loadingSimCounterId, setLoadingSimCounterId] = useState<number | null>(null);
  const [merakiProfiles, setMerakiProfiles] = useState<Record<number, MerakiChampionProfile>>({});
  const [liveSourcesStatus, setLiveSourcesStatus] = useState<LiveMetaSourcesStatus>(() =>
    getLiveMetaSourcesStatus()
  );
  const fetchedSimKeysRef = useRef<Set<string>>(new Set());

  useEffect(() => {
    if (initialRole && initialRole !== 'FILL' && initialRole !== selectedRole) {
      setSelectedRole(initialRole);
    }
  }, [initialRole]);

  const loadMetaChampions = async (forceRefresh = false) => {
    setLoading(true);
    try {
      let data: Record<Role, MetaLaneChampion[]>;
      const apiAny = window.api as any;
      if (apiAny && typeof apiAny.getLaneMetaChampions === 'function') {
        data = await apiAny.getLaneMetaChampions(forceRefresh);
      } else {
        data = await fallbackOpggClient.getLaneMetaChampions(forceRefresh);
      }
      setMetaByRole(data);
      setLiveSourcesStatus(getLiveMetaSourcesStatus());
    } catch {
      const fallback = await fallbackOpggClient.getLaneMetaChampions(false);
      setMetaByRole(fallback);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadMetaChampions(false);
    const apiAny = window.api as any;
    const loadMeraki = async () => {
      try {
        const profs =
          apiAny && typeof apiAny.getMerakiProfiles === 'function'
            ? await apiAny.getMerakiProfiles(false)
            : await fetchMerakiChampionProfiles(false);
        if (profs) setMerakiProfiles(profs);
      } catch {
        // fallback estático
      } finally {
        setLiveSourcesStatus(getLiveMetaSourcesStatus());
      }
    };
    loadMeraki();
  }, []);

  const fetchCountersForEnemy = async (championId: number, enemyRole: Role) => {
    const elo = settings?.opggTier || 'emerald_plus';
    const key = `${championId}:${enemyRole}:${elo}`;
    if (fetchedSimKeysRef.current.has(key) || opggLiveCounters[championId]?.length) {
      return;
    }
    fetchedSimKeysRef.current.add(key);
    setLoadingSimCounterId(championId);
    try {
      const apiAny = window.api as any;
      const data =
        apiAny && typeof apiAny.getOpGgMatchup === 'function'
          ? await apiAny.getOpGgMatchup({
              championId,
              role: enemyRole,
              patch: displayPatch,
              elo,
              viewMode: 'general',
            })
          : await fallbackOpggClient.getChampionAnalysis({
              championId,
              role: enemyRole,
              elo,
              patch: displayPatch,
            });
      if (data?.counters?.length) {
        setLocalOpggCounters((prev) => ({ ...prev, [championId]: data.counters! }));
      }
      if (data?.strongCounters?.length) {
        setLocalOpggStrongCounters((prev) => ({ ...prev, [championId]: data.strongCounters! }));
      }
      setLiveSourcesStatus(getLiveMetaSourcesStatus());
    } catch {
      // El motor de counter sigue funcionando con matriz táctica de clases
    } finally {
      setLoadingSimCounterId((prev) => (prev === championId ? null : prev));
    }
  };

  const handleAddSimulatedEnemy = (championId: number, explicitRole?: Role) => {
    if (simulatedEnemies.length >= 5) {
      showToast('El simulador admite máximo 5 campeones enemigos.');
      return;
    }
    if (simulatedEnemies.some((e) => e.championId === championId)) {
      return;
    }
    const inferredRole = explicitRole || getChampionArchetypeRole(championId) || simEnemyRole;
    const champName = getChampionName(championId);
    setSimulatedEnemies((prev) => [...prev, { championId, championName: champName, role: inferredRole }]);
    setSimSearch('');
    if (suggestionMode !== 'pick') {
      setSuggestionMode('pick');
    }
    fetchCountersForEnemy(championId, inferredRole);
  };

  const handleRemoveSimulatedEnemy = (championId: number) => {
    setSimulatedEnemies((prev) => prev.filter((e) => e.championId !== championId));
  };

  const effectiveEnemies = useMemo(() => {
    return revealedEnemies.length > 0 ? revealedEnemies : simulatedEnemies;
  }, [revealedEnemies, simulatedEnemies]);

  const mergedOpggCounters = useMemo(() => {
    return { ...localOpggCounters, ...opggLiveCounters };
  }, [localOpggCounters, opggLiveCounters]);

  const mergedOpggStrongCounters = useMemo(() => {
    return { ...localOpggStrongCounters, ...opggStrongCounters };
  }, [localOpggStrongCounters, opggStrongCounters]);

  const simCandidatePool = useMemo(() => {
    const addedSet = new Set(simulatedEnemies.map((e) => e.championId));
    const q = simSearch.trim().toLowerCase();
    if (!q) {
      return QUICK_SIM_ENEMY_IDS.filter((id) => !addedSet.has(id)).map((id) => ({
        id,
        name: getChampionName(id),
      }));
    }
    return ALL_CHAMPIONS.filter(
      (c) => !addedSet.has(c.id) && (c.name.toLowerCase().includes(q) || c.key.toLowerCase().includes(q))
    ).slice(0, 8);
  }, [simSearch, simulatedEnemies]);

  const roleChampions = useMemo(() => {
    if (!metaByRole) return [];
    return metaByRole[selectedRole] || metaByRole.MIDDLE || [];
  }, [metaByRole, selectedRole]);

  // Lista ordenada según modo (Ban prioriza banScore/banRate + winRate; Pick prioriza tier + winRate + playCount)
  const sortedTierList = useMemo(() => {
    const copy = [...roleChampions];
    if (suggestionMode === 'ban') {
      return copy.sort((a, b) => b.banScore - a.banScore);
    }
    return copy.sort((a, b) => {
      if (a.tier !== b.tier) return a.tier - b.tier;
      return b.winRate - a.winRate;
    });
  }, [roleChampions, suggestionMode]);

  // Motor adaptativo cuando hay enemigos revelados o simulados en modo Pick
  const teamCounterResult = useMemo(() => {
    if (suggestionMode !== 'pick' || effectiveEnemies.length === 0 || roleChampions.length === 0) {
      return null;
    }
    const rolePrefsObj = (settings?.autoChampSelect?.rolePreferences?.[selectedRole] as any) || {};
    const prefIds: number[] = rolePrefsObj.preferredChampions || rolePrefsObj.picks || [];
    return computeTeamCounterPicks({
      myRole: selectedRole,
      revealedEnemies: effectiveEnemies,
      revealedAllies,
      bannedIds,
      pickableIds,
      metaChampionsForRole: roleChampions,
      opggLiveCounters: mergedOpggCounters,
      opggStrongCounters: mergedOpggStrongCounters,
      allySynergies,
      merakiProfiles,
      preferredChampionIds: prefIds,
      limit: 6,
    });
  }, [
    suggestionMode,
    effectiveEnemies,
    roleChampions,
    selectedRole,
    revealedAllies,
    bannedIds,
    pickableIds,
    mergedOpggCounters,
    mergedOpggStrongCounters,
    allySynergies,
    merakiProfiles,
    settings?.autoChampSelect?.rolePreferences,
  ]);

  const counterCandidateMap = useMemo(() => {
    const map = new Map<number, TeamCounterCandidate>();
    if (teamCounterResult) {
      for (const c of teamCounterResult.candidates) {
        map.set(c.championId, c);
      }
    }
    return map;
  }, [teamCounterResult]);

  // Top 6 sugerencias principales para las tarjetas derechas (#1 Suggestion .. #6 Suggestion)
  const topSixSuggestions = useMemo(() => {
    if (suggestionMode === 'pick' && teamCounterResult && teamCounterResult.candidates.length > 0) {
      return teamCounterResult.candidates.map((cand) => {
        const meta = roleChampions.find((r) => r.championId === cand.championId);
        return (
          meta || {
            championId: cand.championId,
            championName: cand.championName,
            role: selectedRole,
            tier: cand.metaTier,
            rank: 1,
            trendDelta: cand.trendDelta,
            winRate: cand.metaWinRate,
            pickRate: 0.05,
            banRate: 0.02,
            kda: 2.3,
            play: cand.metaPlay,
            win: Math.round(cand.metaPlay * cand.metaWinRate),
            banScore: 50,
          }
        );
      });
    }
    return sortedTierList.slice(0, 6);
  }, [suggestionMode, teamCounterResult, roleChampions, selectedRole, sortedTierList]);

  const filteredTierList = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return sortedTierList;
    return sortedTierList.filter((c) => c.championName.toLowerCase().includes(q));
  }, [sortedTierList, searchQuery]);

  const toPct = (val: number) => (val <= 1 ? val * 100 : val);

  // Favoritos del usuario en este rol (desde settings.autoChampSelect.rolePreferences)
  const rolePrefs = (settings?.autoChampSelect?.rolePreferences?.[selectedRole] as any) || {
    preferredChampions: [],
    fallbackChampions: [],
    banChampions: [],
  };

  const favoriteIds: number[] =
    suggestionMode === 'ban'
      ? rolePrefs.banChampions || rolePrefs.bans || []
      : rolePrefs.preferredChampions || rolePrefs.picks || [];

  const showToast = (msg: string) => {
    setActionFeedback(msg);
    setTimeout(() => {
      setActionFeedback((prev) => (prev === msg ? null : prev));
    }, 3500);
  };

  const handleToggleFavorite = (championId: number) => {
    const currentAuto = settings.autoChampSelect;
    const roleKey = (selectedRole === 'FILL' ? 'MIDDLE' : selectedRole) as Role;
    const currentRolePref: any = currentAuto.rolePreferences[roleKey] || {
      preferredChampions: [],
      fallbackChampions: [],
      banChampions: [],
      summonerSpells: [4, 14] as [number, number],
    };

    const listKey = suggestionMode === 'ban' ? 'banChampions' : 'preferredChampions';
    const currentList: number[] = currentRolePref[listKey] || [];
    const exists = currentList.includes(championId);

    const updatedList = exists
      ? currentList.filter((id) => id !== championId)
      : [championId, ...currentList].slice(0, 5);

    onSaveSettings({
      autoChampSelect: {
        ...currentAuto,
        rolePreferences: {
          ...currentAuto.rolePreferences,
          [roleKey]: {
            ...currentRolePref,
            [listKey]: updatedList,
          },
        },
      },
    });

    const champName = getChampionName(championId);
    if (exists) {
      showToast(`${champName} eliminado de tus ${suggestionMode === 'ban' ? 'bloqueos' : 'picks'} favoritos en ${roleKey}.`);
    } else {
      showToast(`✓ ${champName} fijado como #1 en tus ${suggestionMode === 'ban' ? 'Auto-Bans' : 'Auto-Picks'} de ${roleKey}.`);
    }
  };

  const handlePrimaryCardAction = (champ: MetaLaneChampion) => {
    if (isLiveChampSelect) {
      if (suggestionMode === 'ban' && onBanChampion) {
        onBanChampion(champ.championId, false);
        showToast(`Enviando bloqueo de ${champ.championName} al cliente de LoL...`);
        return;
      }
      if (onHoverChampion) {
        onHoverChampion(champ.championId);
        showToast(
          `Enviando ${champ.championName} al cliente de League of Legends (${suggestionMode === 'ban' ? 'Bloqueo' : 'Pick'})...`
        );
        return;
      }
    }
    handleToggleFavorite(champ.championId);
  };

  const getTierBadgeStyle = (tier: number) => {
    if (tier === 1) {
      return {
        bg: 'bg-[#FF3D57]',
        border: 'border-[#FF8A9B]',
        text: 'text-white',
        label: '1',
      };
    }
    if (tier === 2) {
      return {
        bg: 'bg-[#F5A623]',
        border: 'border-[#FFE277]',
        text: 'text-[#030814]',
        label: '2',
      };
    }
    return {
      bg: 'bg-[#0066FF]',
      border: 'border-[#00E5FF]',
      text: 'text-white',
      label: String(tier),
    };
  };

  return (
    <div className="space-y-5 select-none">
      {/* Barra Superior de Filtros: Rol y Modo (Bans vs Picks) */}
      <div className="bg-[#050E20] border-2 border-[#16335F] p-4 p3r-bevel p3r-shadow-hard flex flex-wrap items-center justify-between gap-4">
        <div className="flex flex-wrap items-center gap-2">
          {/* Selector de Modo: Bloqueos vs Picks */}
          <div className="flex items-center bg-[#030814] p-1 border border-[#16335F]">
            <button
              type="button"
              onClick={() => setSuggestionMode('ban')}
              className={`px-3.5 py-1.5 text-xs font-black uppercase tracking-wider flex items-center space-x-1.5 transform -skew-x-8 transition-all cursor-pointer font-p3r-head ${
                suggestionMode === 'ban'
                  ? 'bg-[#FF1744] text-white border-l-2 border-white shadow-md'
                  : 'text-[#7E9BB8] hover:text-white'
              }`}
            >
              <Ban className="w-3.5 h-3.5 transform skew-x-8" />
              <span className="transform skew-x-8 inline-block">Sugerencias de Bloqueo (Bans)</span>
            </button>
            <button
              type="button"
              onClick={() => setSuggestionMode('pick')}
              className={`px-3.5 py-1.5 text-xs font-black uppercase tracking-wider flex items-center space-x-1.5 transform -skew-x-8 transition-all cursor-pointer font-p3r-head ${
                suggestionMode === 'pick'
                  ? 'bg-[#00E5FF] text-[#030814] border-l-2 border-white shadow-md'
                  : 'text-[#7E9BB8] hover:text-white'
              }`}
            >
              <Swords className="w-3.5 h-3.5 transform skew-x-8" />
              <span className="transform skew-x-8 inline-block">Sugerencias de Pick (Meta)</span>
            </button>
          </div>

          {/* Selector de Línea / Rol */}
          <div className="flex items-center bg-[#030814] p-1 border border-[#16335F] space-x-1">
            {SELECTABLE_ROLES.map((r) => (
              <button
                key={r}
                type="button"
                onClick={() => setSelectedRole(r)}
                className={`px-2.5 py-1 text-[11px] font-black uppercase tracking-wider transition-all cursor-pointer font-mono ${
                  selectedRole === r
                    ? 'bg-[#0066FF] text-white border-b-2 border-[#00E5FF]'
                    : 'text-[#7E9BB8] hover:text-white hover:bg-[#0A1936]'
                }`}
              >
                {ROLE_LABELS[r].split(' ')[0]}
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-3">
          <div
            className="px-2.5 py-1 bg-[#030814] border border-[#184282] text-[10px] font-mono flex items-center space-x-2"
            title="Fuentes de datos en tiempo real activas"
          >
            <span className="w-2 h-2 bg-[#00E676] transform rotate-45 inline-block" />
            <span className="text-[#C6F8FF] font-bold">
              {liveSourcesStatus.summaryLabel}
            </span>
            <span className="text-[#7E9BB8] hidden sm:inline">
              (OP.GG · Meraki · DDragon)
            </span>
          </div>
          <button
            type="button"
            onClick={() => loadMetaChampions(true)}
            disabled={loading}
            className="px-3 py-1.5 bg-[#030814] hover:bg-[#0C1B38] border border-[#16335F] hover:border-[#00E5FF] text-xs font-bold text-[#00E5FF] flex items-center space-x-1.5 cursor-pointer transition"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
            <span>Actualizar Meta</span>
          </button>
        </div>
      </div>

      {/* Simulador Interactivo de Equipo Enemigo (Counter de Team) fuera de Champ Select */}
      {revealedEnemies.length === 0 && (
        <div className="bg-[#050E20] border-2 border-[#184282] p-4 p3r-bevel p3r-shadow-hard space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center space-x-2">
              <ShieldAlert className="w-4 h-4 text-[#FF2352]" />
              <h3 className="text-xs font-black uppercase tracking-wider text-white font-p3r-head">
                Simulador de Equipo Enemigo (Counter de Team)
              </h3>
              <span className="text-[10px] font-mono text-[#1CE8FF] bg-[#030814] border border-[#184282] px-2 py-0.5">
                {simulatedEnemies.length}/5 rivales
              </span>
            </div>
            {simulatedEnemies.length > 0 && (
              <button
                type="button"
                onClick={() => setSimulatedEnemies([])}
                className="text-[11px] font-mono text-[#FF8A9B] hover:text-white cursor-pointer"
              >
                Limpiar equipo
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="flex items-center bg-[#030814] border border-[#184282] px-2.5 py-1.5 space-x-2 min-w-[220px] flex-1 max-w-sm">
              <Search className="w-3.5 h-3.5 text-[#7DA8D6]" />
              <input
                type="text"
                value={simSearch}
                onChange={(e) => setSimSearch(e.target.value)}
                placeholder="Añadir enemigo (ej. Darius, Zed, Jinx)..."
                className="w-full bg-transparent text-xs text-white placeholder-[#5B7FA8] focus:outline-none font-mono"
              />
            </div>

            <select
              value={simEnemyRole}
              onChange={(e) => setSimEnemyRole(e.target.value as Role)}
              aria-label="Rol del enemigo simulado"
              className="bg-[#030814] border border-[#184282] text-xs font-mono text-[#C6F8FF] px-2.5 py-1.5 focus:outline-none"
            >
              {SELECTABLE_ROLES.map((r) => (
                <option key={r} value={r}>
                  Rol: {ROLE_LABELS[r].split(' ')[0]}
                </option>
              ))}
            </select>

            <div className="flex flex-wrap items-center gap-1.5">
              {simCandidatePool.map((c) => (
                <button
                  key={c.id}
                  type="button"
                  disabled={simulatedEnemies.length >= 5}
                  onClick={() => handleAddSimulatedEnemy(c.id)}
                  className="inline-flex items-center space-x-1.5 px-2 py-1 bg-[#081736] hover:bg-[#0B5CFF] border border-[#184282] hover:border-white text-[11px] font-bold text-white transition cursor-pointer disabled:opacity-40"
                >
                  <img
                    src={getChampionIconUrl(c.id, patchVersion)}
                    alt={c.name}
                    className="w-4 h-4 object-cover"
                  />
                  <span>{c.name}</span>
                  <Plus className="w-3 h-3 text-[#1CE8FF]" />
                </button>
              ))}
            </div>
          </div>

          {simulatedEnemies.length > 0 && (
            <div className="flex flex-wrap items-center gap-2 pt-1 border-t border-[#184282]/60">
              <span className="text-[10px] font-mono uppercase text-[#7E9BB8]">Equipo rival simulado:</span>
              {simulatedEnemies.map((enemy) => (
                <span
                  key={enemy.championId}
                  className="inline-flex items-center space-x-1.5 bg-[#210914] border border-[#FF2352] px-2.5 py-1 text-xs text-white font-bold"
                >
                  <img
                    src={getChampionIconUrl(enemy.championId, patchVersion)}
                    alt={enemy.championName}
                    className="w-4 h-4 object-cover"
                  />
                  <span>{enemy.championName}</span>
                  <span className="text-[10px] font-mono text-[#FFE277]">({enemy.role})</span>
                  {loadingSimCounterId === enemy.championId && (
                    <RefreshCw className="w-3 h-3 animate-spin text-[#1CE8FF]" />
                  )}
                  <button
                    type="button"
                    onClick={() => handleRemoveSimulatedEnemy(enemy.championId)}
                    className="text-[#FF8A9B] hover:text-white ml-1 cursor-pointer"
                    aria-label={`Quitar ${enemy.championName}`}
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Notificación de acción */}
      {actionFeedback && (
        <div className="bg-[#031A12] border-2 border-[#00E676] text-[#00E676] px-4 py-2.5 text-xs font-bold flex items-center justify-between p3r-cut-tr">
          <div className="flex items-center space-x-2">
            <Check className="w-4 h-4 shrink-0" />
            <span>{actionFeedback}</span>
          </div>
        </div>
      )}

      {/* Layout Principal de 2 Columnas (Idéntico a Imagen de Referencia 2) */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
        {/* COLUMNA IZQUIERDA (4 cols): Bans Tier List / Meta Tier List */}
        <div className="lg:col-span-4 bg-[#061430] border-2 border-[#184282] p3r-bevel p3r-shadow-hard overflow-hidden">
          <div className="p-4 border-b-2 border-[#184282] flex items-center justify-between bg-[#020A1B]">
            <div className="flex items-center space-x-2">
              <span
                className={`px-2.5 py-1 text-xs font-black uppercase tracking-wider p3r-bevel-sm ${
                  suggestionMode === 'ban'
                    ? 'bg-[#FF2352]/20 text-[#FF5C7C] border border-[#FF2352]/50'
                    : 'bg-[#1CE8FF]/20 text-[#1CE8FF] border border-[#1CE8FF]/50'
                }`}
              >
                {suggestionMode === 'ban' ? 'Bans Tier List' : 'Meta Picks Tier List'}
              </span>
              <span className="text-xs font-mono text-[#7DA8D6] font-bold">
                • {ROLE_LABELS[selectedRole].split(' ')[0]}
              </span>
            </div>
            <span className="text-[10px] font-mono text-[#7DA8D6] uppercase">Win Rate</span>
          </div>

          {/* Buscador rápido en Tier List */}
          <div className="px-3 py-2 bg-[#040E24] border-b border-[#184282]/70 flex items-center space-x-2">
            <Search className="w-3.5 h-3.5 text-[#7DA8D6] shrink-0" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Filtrar campeón en la Tier List..."
              className="w-full bg-transparent text-xs text-white placeholder-[#5B7FA8] focus:outline-none font-mono"
            />
          </div>

          <div className="divide-y divide-[#184282]/50 max-h-[560px] overflow-y-auto custom-scrollbar">
            {filteredTierList.map((champ) => {
              const badge = getTierBadgeStyle(champ.tier);
              const isFav = favoriteIds.includes(champ.championId);
              return (
                <div
                  key={champ.championId}
                  onClick={() =>
                    onInspectChampionBuild
                      ? onInspectChampionBuild(champ.championId, selectedRole)
                      : handlePrimaryCardAction(champ)
                  }
                  className="p-3 hover:bg-[#0A1936] transition flex items-center justify-between cursor-pointer group"
                >
                  <div className="flex items-center space-x-3 min-w-0">
                    <div className="relative shrink-0">
                      <img
                        src={getChampionIconUrl(champ.championId, patchVersion)}
                        alt={champ.championName}
                        className="w-11 h-11 rounded object-cover border border-[#1E355B] group-hover:border-[#00E5FF]"
                      />
                      {isFav && (
                        <span
                          className="absolute -top-1 -right-1 w-4 h-4 rounded-full bg-[#00E676] text-[#030814] flex items-center justify-center text-[9px] font-black"
                          title="En tus favoritos"
                        >
                          ★
                        </span>
                      )}
                    </div>

                    <div className="min-w-0">
                      <div className="flex items-center space-x-1.5">
                        <span className="text-sm font-black text-white group-hover:text-[#00E5FF] transition truncate">
                          {champ.championName}
                        </span>
                        {typeof champ.trendDelta === 'number' && champ.trendDelta !== 0 && (
                          <span
                            className={`text-[10px] font-mono font-black px-1 border ${
                              champ.trendDelta > 0
                                ? 'text-[#00E676] border-[#00E676]/40 bg-[#031A12]'
                                : 'text-[#FF5C7C] border-[#FF2352]/40 bg-[#210914]'
                            }`}
                          >
                            {champ.trendDelta > 0 ? `↑${champ.trendDelta}` : `↓${Math.abs(champ.trendDelta)}`}
                          </span>
                        )}
                      </div>
                      <div className="flex items-center space-x-2 mt-0.5">
                        {/* Insignia de Tier 1 / 2 / 3 */}
                        <span
                          className={`inline-flex items-center justify-center w-4 h-4 rounded text-[10px] font-black border ${badge.bg} ${badge.border} ${badge.text}`}
                          title={`Tier ${champ.tier}`}
                        >
                          {badge.label}
                        </span>
                        <span className="text-[11px] font-mono text-[#7E9BB8]">
                          {(champ.play || 0).toLocaleString()} GAMES
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* Estadísticas a la derecha */}
                  <div className="text-right shrink-0 ml-2">
                    <div className="text-xs font-mono">
                      <span className="text-[#7E9BB8] mr-1">Game</span>
                      <span
                        className={`font-black ${
                          toPct(champ.winRate) >= 52
                            ? 'text-[#00E5FF]'
                            : toPct(champ.winRate) >= 50.5
                            ? 'text-[#00E676]'
                            : 'text-white'
                        }`}
                      >
                        {toPct(champ.winRate).toFixed(1)}%
                      </span>
                    </div>
                    {champ.banRate > 0 && (
                      <div className="text-[10px] font-mono text-[#FF8A9B]">
                        Ban {toPct(champ.banRate).toFixed(1)}%
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* COLUMNA DERECHA (8 cols): Tus Favoritos + 6 Tarjetas de Sugerencias Meta */}
        <div className="lg:col-span-8 space-y-6">
          {/* Bloque Superior: Your Favorite Bans / Picks */}
          <div className="bg-[#050E20] border-2 border-[#16335F] p-5 p3r-bevel p3r-shadow-hard flex flex-col sm:flex-row sm:items-center justify-between gap-4">
            <div>
              <h3 className="text-base font-black text-white tracking-wide font-p3r uppercase">
                {suggestionMode === 'ban' ? 'Tus Bloqueos Favoritos (Your Favorite Bans)' : 'Tus Picks Favoritos (Your Favorite Picks)'}
              </h3>
              <p className="text-xs text-[#7E9BB8] mt-0.5">
                {suggestionMode === 'ban'
                  ? `Acceso rápido a los campeones que bloqueas automáticamente en ${ROLE_LABELS[selectedRole]}.`
                  : `Acceso rápido a tu pool de campeones configurados en ${ROLE_LABELS[selectedRole]}.`}
              </p>
            </div>

            <div className="flex items-center space-x-2.5 flex-wrap">
              {favoriteIds.length > 0 ? (
                favoriteIds.map((favId, idx) => (
                  <div
                    key={favId}
                    onClick={() => {
                      if (isLiveChampSelect && onHoverChampion) {
                        onHoverChampion(favId);
                        showToast(`Enviando ${getChampionName(favId)} al cliente de LoL...`);
                      } else if (onInspectChampionBuild) {
                        onInspectChampionBuild(favId, selectedRole);
                      }
                    }}
                    className="relative group cursor-pointer"
                    title={`${getChampionName(favId)} (#${idx + 1}) - Clic para usar`}
                  >
                    <img
                      src={getChampionIconUrl(favId, patchVersion)}
                      alt={getChampionName(favId)}
                      className={`w-12 h-12 rounded-lg object-cover border-2 transition transform group-hover:scale-105 ${
                        suggestionMode === 'ban'
                          ? 'border-[#FF1744] group-hover:border-white'
                          : 'border-[#00E5FF] group-hover:border-white'
                      }`}
                    />
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleToggleFavorite(favId);
                      }}
                      className="absolute -top-1.5 -right-1.5 w-4 h-4 rounded-full bg-[#030814] border border-[#FF1744] text-[#FF1744] hover:bg-[#FF1744] hover:text-white text-[9px] font-black flex items-center justify-center opacity-0 group-hover:opacity-100 transition cursor-pointer"
                      title="Quitar de favoritos"
                    >
                      ✕
                    </button>
                  </div>
                ))
              ) : (
                <span className="text-xs text-[#7E9BB8] italic bg-[#030814] px-3 py-2 border border-[#16335F]">
                  Aún no tienes favoritos en {selectedRole}. Haz clic en &ldquo;{suggestionMode === 'ban' ? 'Ban' : 'Pick'}&rdquo; abajo para añadir.
                </span>
              )}
            </div>
          </div>

          {/* Bloque Principal: Meta Ban Suggestions / Meta Pick Suggestions (Grid 3x2) */}
          <div className="bg-[#050E20] border-2 border-[#16335F] p-6 p3r-bevel p3r-shadow-hard">
            <div className="mb-5">
              <h3 className="text-lg font-black text-white tracking-wide flex items-center space-x-2">
                <Flame className={`w-5 h-5 ${suggestionMode === 'ban' ? 'text-[#FF3D57]' : 'text-[#00E5FF]'}`} />
                <span>
                  {suggestionMode === 'ban'
                    ? 'Meta ban suggestions (Sugerencias de bloqueo del meta)'
                    : 'Meta pick suggestions (Sugerencias de selección del meta)'}
                </span>
              </h3>
              <p className="text-xs text-[#7E9BB8] mt-0.5">
                {suggestionMode === 'ban'
                  ? 'Los campeones más fuertes, dominantes y populares en tu rol actual.'
                  : 'Los campeones de Tier 1 con mayor porcentaje de victoria en tu posición.'}
              </p>
            </div>

            {effectiveEnemies.length > 0 && suggestionMode === 'pick' && (
              <div className="mb-4 bg-[#030814] border border-[#00E5FF] p-3 p3r-cut-tr space-y-2 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center space-x-2">
                    <Swords className="w-4 h-4 text-[#00E5FF]" />
                    <span className="text-white font-bold font-p3r-head uppercase">
                      {revealedEnemies.length > 0 ? 'Rivales detectados en partida:' : 'Análisis de composición rival:'}
                    </span>
                    <div className="flex flex-wrap items-center gap-1.5 ml-1">
                      {effectiveEnemies.map((e) => (
                        <span key={e.championId} className="inline-flex items-center space-x-1 bg-[#050E20] border border-[#16335F] px-2 py-0.5 text-[11px] text-[#00E5FF]">
                          <img src={getChampionIconUrl(e.championId, patchVersion)} alt={e.championName || ''} className="w-3.5 h-3.5 rounded-full" />
                          <span>{e.championName || getChampionName(e.championId)} ({e.role})</span>
                        </span>
                      ))}
                    </div>
                  </div>
                  {teamCounterResult && (
                    <span className="text-[10px] text-[#00E676] font-mono font-bold">
                      Motor Adaptativo ({teamCounterResult.liveCountersUsedCount} counters OP.GG)
                    </span>
                  )}
                </div>

                {teamCounterResult && (
                  <div className="flex flex-wrap items-center gap-1.5 pt-1 border-t border-[#184282]/50 text-[10px] font-mono">
                    <span className="px-1.5 py-0.5 bg-[#081736] border border-[#184282] text-[#FFE277]">
                      AD:{teamCounterResult.enemyThreatProfile.adCount}
                    </span>
                    <span className="px-1.5 py-0.5 bg-[#081736] border border-[#184282] text-[#1CE8FF]">
                      AP:{teamCounterResult.enemyThreatProfile.apCount}
                    </span>
                    <span className="px-1.5 py-0.5 bg-[#081736] border border-[#184282] text-[#00E676]">
                      Tanques:{teamCounterResult.enemyThreatProfile.tankCount}
                    </span>
                    <span className="px-1.5 py-0.5 bg-[#081736] border border-[#184282] text-[#FF8A9B]">
                      Dive:{teamCounterResult.enemyThreatProfile.assassinDiveCount}
                    </span>
                    {teamCounterResult.enemyThreatProfile.summaryTags.map((tag) => (
                      <span key={tag} className="px-2 py-0.5 bg-[#FF2352]/15 border border-[#FF2352]/40 text-[#FF8A9B] font-bold">
                        {tag}
                      </span>
                    ))}
                  </div>
                )}
              </div>
            )}

            <div className="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 gap-4">
              {topSixSuggestions.map((champ, idx) => {
                const badge = getTierBadgeStyle(champ.tier);
                const isFav = favoriteIds.includes(champ.championId);
                const isFirst = idx === 0;
                const counterData = suggestionMode === 'pick' ? counterCandidateMap.get(champ.championId) : undefined;

                return (
                  <div
                    key={champ.championId}
                    className={`bg-[#040E24] border-2 p3r-bevel-sm p-5 flex flex-col items-center text-center transition-all relative group p3r-shadow-hard ${
                      suggestionMode === 'ban'
                        ? isFirst
                          ? 'border-[#FF2352]'
                          : 'border-[#184282] hover:border-[#FF2352]'
                        : isFirst
                          ? 'border-[#1CE8FF]'
                          : 'border-[#184282] hover:border-[#1CE8FF]'
                    }`}
                  >
                    {/* Badge superior de Team Score en modo counter adaptativo */}
                    {counterData && (
                      <div className="w-full flex items-center justify-between mb-2">
                        <span className="text-[10px] font-mono font-black px-2 py-0.5 bg-[#1CE8FF] text-[#020A1B] border border-white">
                          TEAM SCORE {counterData.totalScore}
                        </span>
                        {counterData.trendDelta !== 0 && (
                          <span
                            className={`text-[10px] font-mono font-black px-1.5 py-0.5 border ${
                              counterData.trendDelta > 0
                                ? 'text-[#00E676] border-[#00E676]/40 bg-[#031A12]'
                                : 'text-[#FF5C7C] border-[#FF2352]/40 bg-[#210914]'
                            }`}
                          >
                            {counterData.trendDelta > 0 ? `↑${counterData.trendDelta}` : `↓${Math.abs(counterData.trendDelta)}`}
                          </span>
                        )}
                      </div>
                    )}

                    {/* Retrato del Campeón con Borde y Badge de Tier P3R */}
                    <div className="relative mb-3">
                      <div
                        className={`w-20 h-20 p3r-bevel-sm overflow-hidden border-2 p-0.5 ${
                          suggestionMode === 'ban'
                            ? 'border-[#FF2352] bg-[#210914]'
                            : 'border-[#1CE8FF] bg-[#061430]'
                        }`}
                      >
                        <img
                          src={getChampionIconUrl(champ.championId, patchVersion)}
                          alt={champ.championName}
                          className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-200"
                        />
                      </div>

                      {/* Insignia de Tier en la base del retrato */}
                      <div
                        className={`absolute -bottom-2 left-1/2 -translate-x-1/2 px-2.5 py-0.5 text-[11px] font-black border transform -skew-x-10 ${badge.bg} ${badge.border} ${badge.text}`}
                      >
                        <span className="transform skew-x-10 inline-block">{badge.label}</span>
                      </div>
                    </div>

                    {/* Nombre del Campeón */}
                    <h4 className="text-base font-black text-white mt-1">
                      {champ.championName}
                    </h4>

                    {/* Etiqueta #1 Suggestion .. #6 Suggestion */}
                    <span
                      className={`text-xs font-bold mt-0.5 ${
                        isFirst ? 'text-[#F5A623]' : 'text-[#7E9BB8]'
                      }`}
                    >
                      #{idx + 1} {counterData ? 'Counter Adaptativo' : 'Suggestion'}
                    </span>

                    {/* Estadísticas Resumidas */}
                    <div className="flex items-center justify-center space-x-2 mt-2 mb-3 text-[11px] font-mono">
                      <span className="text-[#00E676] font-bold">{toPct(champ.winRate).toFixed(1)}% WR</span>
                      <span className="text-[#4A627E]">•</span>
                      <span className="text-[#94A3B8]">{(champ.play || 0).toLocaleString()} part.</span>
                    </div>

                    {/* Chips de counters por enemigo y razones tácticas */}
                    {counterData && (
                      <div className="w-full space-y-2 mb-3 text-left">
                        {counterData.counteredEnemies.length > 0 && (
                          <div className="flex flex-wrap justify-center gap-1">
                            {counterData.counteredEnemies.slice(0, 3).map((ce) => (
                              <span
                                key={`${ce.enemyChampionId}-${ce.source}`}
                                className={`px-1.5 py-0.5 text-[10px] font-mono font-bold border ${
                                  ce.source === 'opgg_live'
                                    ? 'bg-[#031A12] border-[#00E676]/50 text-[#00E676]'
                                    : 'bg-[#081736] border-[#1CE8FF]/40 text-[#C6F8FF]'
                                }`}
                              >
                                vs {ce.enemyChampionName} {(ce.winRate * 100).toFixed(1)}%
                              </span>
                            ))}
                          </div>
                        )}
                        {counterData.compReasons.length > 0 && (
                          <div className="bg-[#030814] border border-[#184282] p-2 text-[10px] text-[#CBD5E1] space-y-0.5">
                            {counterData.compReasons.slice(0, 2).map((r, rIdx) => (
                              <p key={rIdx} className="leading-snug">• {r}</p>
                            ))}
                          </div>
                        )}
                      </div>
                    )}

                    {/* Botón Principal: Ban / Pick */}
                    <div className="w-full space-y-2 mt-auto">
                      <button
                        type="button"
                        onClick={() => handlePrimaryCardAction(champ)}
                        className={`w-full py-2 px-4 text-xs font-p3r-head font-black uppercase tracking-wider transition-all cursor-pointer flex items-center justify-center space-x-1.5 transform -skew-x-8 border-l-2 ${
                          suggestionMode === 'ban'
                            ? isFav
                              ? 'bg-[#FF2352] text-white border-white'
                              : 'bg-[#081D45] hover:bg-[#FF2352] text-white border-[#184282] hover:border-white'
                            : isFav
                            ? 'bg-[#1CE8FF] text-[#020A1B] border-white'
                            : 'bg-[#081D45] hover:bg-[#1CE8FF] text-white hover:text-[#020A1B] border-[#184282] hover:border-white'
                        }`}
                      >
                        {suggestionMode === 'ban' ? (
                          <>
                            <Ban className="w-3.5 h-3.5" />
                            <span>
                              {isLiveChampSelect
                                ? isMyBanTurn
                                  ? 'Bloquear en LoL'
                                  : 'Pre-Bloquear'
                                : isFav
                                ? 'En Auto-Ban (Quitar)'
                                : 'Ban (Fijar Auto-Ban)'}
                            </span>
                          </>
                        ) : (
                          <>
                            <Sparkles className="w-3.5 h-3.5" />
                            <span>
                              {isLiveChampSelect
                                ? isMyPickTurn
                                  ? 'Seleccionar en LoL'
                                  : 'Preparar Pick'
                                : isFav
                                ? 'En Auto-Pick (Quitar)'
                                : 'Pick (Fijar Favorito)'}
                            </span>
                          </>
                        )}
                      </button>

                      {onInspectChampionBuild && (
                        <button
                          type="button"
                          onClick={() => onInspectChampionBuild(champ.championId, selectedRole)}
                          className="w-full py-1.5 px-3 rounded text-[11px] font-bold text-[#7E9BB8] hover:text-[#00E5FF] hover:bg-[#030814] transition cursor-pointer"
                        >
                          Ver Runas &amp; Build →
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
