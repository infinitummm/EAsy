/**
 * Motor Adaptativo de Counters de Equipo Completo (100% determinista y puro).
 * Evalúa:
 * 1. Perfil de Amenazas del Equipo Enemigo (AD/AP/Tanques/Dive/Poke/CC)
 * 2. Necesidades de Composición del Equipo Aliado (AP/AD/Frontline/Engage)
 * 3. Puntuación compuesta de candidatos en el rol:
 *    - 40% Counter Directo en Línea
 *    - 30% Cobertura contra Todo el Equipo Enemigo + Matriz Táctica de Clases
 *    - 15% Sinergia con Aliados (lol_get_champion_synergies) + Balance de Composición
 *    - 15% Fuerza en Meta en Vivo + Tendencia de Parche (trendDelta)
 */

import { getChampionById } from './champions';
import { getChampionArchetypeRole } from './roleDetection';
import {
  getChampionTacticalProfile,
  type ChampionTacticalProfile,
  type MerakiChampionProfile,
} from './realTimeMeta';
import type { MetaLaneChampion, OpGgCounterEntry, OpGgSynergyEntry, Role } from './types';

export interface RevealedChampionSlot {
  championId: number;
  championName?: string;
  role?: Role;
}

export interface EnemyTeamThreatProfile {
  adCount: number;
  apCount: number;
  tankCount: number;
  assassinDiveCount: number;
  pokeRangeCount: number;
  ccHeavyCount: number;
  summaryTags: string[];
}

export interface AllyTeamNeeds {
  needsAp: boolean;
  needsAd: boolean;
  needsFrontline: boolean;
  needsEngage: boolean;
  adCount: number;
  apCount: number;
  summaryTags: string[];
}

export interface CounteredEnemyMatch {
  enemyChampionId: number;
  enemyChampionName: string;
  enemyRole: Role;
  winRate: number; // 0..1
  play: number;
  source: 'opgg_live' | 'tactical_matrix';
}

export interface SynergyAllyMatch {
  allyChampionId: number;
  allyChampionName: string;
  allyRole: Role;
  winRate: number; // 0..1
  play: number;
}

export interface TeamCounterCandidate {
  championId: number;
  championName: string;
  role: Role;
  totalScore: number; // 0..100
  scoreBreakdown: {
    laneCounterScore: number;
    teamCoverageScore: number;
    synergyBalanceScore: number;
    metaScore: number;
  };
  counteredEnemies: CounteredEnemyMatch[];
  synergyAllies: SynergyAllyMatch[];
  compReasons: string[];
  metaWinRate: number;
  metaTier: number;
  metaPlay: number;
  trendDelta: number;
}

export interface TeamCounterInput {
  myRole: Role;
  revealedEnemies: RevealedChampionSlot[];
  revealedAllies?: RevealedChampionSlot[];
  bannedIds?: number[];
  pickedIds?: number[];
  pickableIds?: number[];
  metaChampionsForRole: MetaLaneChampion[];
  opggLiveCounters: Record<number, OpGgCounterEntry[]>;
  opggStrongCounters?: Record<number, OpGgCounterEntry[]>;
  allySynergies?: Record<number, OpGgSynergyEntry[]>;
  merakiProfiles?: Record<number, MerakiChampionProfile>;
  preferredChampionIds?: number[];
  limit?: number;
}

export interface TeamCounterResult {
  myRole: Role;
  directLaneEnemy: RevealedChampionSlot | null;
  enemyThreatProfile: EnemyTeamThreatProfile;
  allyNeeds: AllyTeamNeeds;
  candidates: TeamCounterCandidate[];
  liveCountersUsedCount: number;
  liveSynergiesUsedCount: number;
}

const ANTI_TANK_IDS = new Set([67, 887, 114, 69, 876, 63, 96, 161, 82, 122, 901, 110, 145, 200, 164, 48]);
const ANTI_DIVE_PEEL_IDS = new Set([127, 90, 711, 78, 117, 201, 412, 12, 3, 34, 40, 888, 154, 57, 498]);
const ARMOR_ANTI_AD_IDS = new Set([54, 33, 516, 14, 78, 89, 111, 412, 897, 201]);
const ANTI_AP_IDS = new Set([3, 38, 36, 57, 517, 82, 39, 164]);
const ANTI_CC_IDS = new Set([2, 25, 902, 86, 12, 516, 498, 15, 887, 36]);

function clamp(val: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, val));
}

function normalizeWinRate(raw: number | undefined, fallback = 0.5): number {
  if (typeof raw !== 'number' || Number.isNaN(raw)) return fallback;
  return raw > 1 ? raw / 100 : raw;
}

function resolveProfile(
  championId: number,
  merakiProfiles?: Record<number, MerakiChampionProfile>
): ChampionTacticalProfile {
  const base = getChampionTacticalProfile(championId);
  const meraki = merakiProfiles?.[championId];
  if (!meraki || base.source === 'meraki_live') {
    return base;
  }

  const merakiRoles = new Set((meraki.roles || []).map((r) => r.toUpperCase()));
  const damageType =
    base.primaryClass === 'TANK'
      ? 'TANK'
      : meraki.adaptiveType === 'MAGIC_DAMAGE'
      ? 'AP'
      : meraki.adaptiveType === 'MIXED_DAMAGE'
      ? 'HYBRID'
      : meraki.adaptiveType === 'PHYSICAL_DAMAGE'
      ? 'AD'
      : base.damageType;

  return {
    ...base,
    championName: meraki.name || base.championName,
    damageType,
    rangeType: meraki.attackType || base.rangeType,
    isFrontline: base.isFrontline || merakiRoles.has('TANK'),
    isEngage: base.isEngage || merakiRoles.has('VANGUARD'),
    isDiveOrAssassin: base.isDiveOrAssassin || merakiRoles.has('ASSASSIN') || merakiRoles.has('DIVER'),
    isPoke: base.isPoke || merakiRoles.has('ARTILLERY'),
    source: 'meraki_live',
  };
}

export function computeEnemyThreatProfile(
  revealedEnemies: RevealedChampionSlot[],
  merakiProfiles?: Record<number, MerakiChampionProfile>
): EnemyTeamThreatProfile {
  let adCount = 0;
  let apCount = 0;
  let tankCount = 0;
  let assassinDiveCount = 0;
  let pokeRangeCount = 0;
  let ccHeavyCount = 0;

  for (const enemy of revealedEnemies) {
    if (!enemy || enemy.championId <= 0) continue;
    const prof = resolveProfile(enemy.championId, merakiProfiles);
    if (prof.damageType === 'AD') adCount++;
    else if (prof.damageType === 'AP') apCount++;
    else if (prof.damageType === 'HYBRID') {
      adCount++;
      apCount++;
    }

    if (prof.primaryClass === 'TANK' || prof.tags.includes('TANK')) tankCount++;
    if (prof.isDiveOrAssassin) assassinDiveCount++;
    if (prof.isPoke) pokeRangeCount++;
    if (prof.hasHardCc || prof.tags.includes('CC_HEAVY')) ccHeavyCount++;
  }

  const summaryTags: string[] = [];
  if (adCount >= 3) summaryTags.push('Alto Daño AD');
  if (apCount >= 3) summaryTags.push('Alto Daño AP');
  if (tankCount >= 2) summaryTags.push('Doble Tanque / Frontline');
  else if (tankCount === 1) summaryTags.push('Con Frontline');
  if (assassinDiveCount >= 2) summaryTags.push('Dive / Asesinos');
  if (pokeRangeCount >= 2) summaryTags.push('Poke a Distancia');
  if (ccHeavyCount >= 2) summaryTags.push('CC Pesado');
  if (summaryTags.length === 0 && revealedEnemies.length > 0) {
    summaryTags.push('Composición Balanceada');
  }

  return {
    adCount,
    apCount,
    tankCount,
    assassinDiveCount,
    pokeRangeCount,
    ccHeavyCount,
    summaryTags,
  };
}

export function computeAllyTeamNeeds(
  revealedAllies: RevealedChampionSlot[],
  myRole: Role,
  merakiProfiles?: Record<number, MerakiChampionProfile>
): AllyTeamNeeds {
  let adCount = 0;
  let apCount = 0;
  let hasFrontline = false;
  let hasEngage = false;

  for (const ally of revealedAllies) {
    if (!ally || ally.championId <= 0) continue;
    const prof = resolveProfile(ally.championId, merakiProfiles);
    if (prof.damageType === 'AD') adCount++;
    else if (prof.damageType === 'AP') apCount++;
    else if (prof.damageType === 'HYBRID') {
      adCount++;
      apCount++;
    }
    if (prof.isFrontline) hasFrontline = true;
    if (prof.isEngage) hasEngage = true;
  }

  const alliesCount = revealedAllies.filter((a) => a.championId > 0).length;
  const needsAp = alliesCount >= 1 && apCount === 0 && myRole !== 'BOTTOM';
  const needsAd = alliesCount >= 2 && adCount === 0;
  const needsFrontline = alliesCount >= 1 && !hasFrontline && (myRole === 'TOP' || myRole === 'JUNGLE' || myRole === 'UTILITY');
  const needsEngage = alliesCount >= 1 && !hasEngage && myRole !== 'BOTTOM';

  const summaryTags: string[] = [];
  if (needsAp) summaryTags.push('Falta Daño AP');
  if (needsAd) summaryTags.push('Falta Daño AD');
  if (needsFrontline) summaryTags.push('Falta Frontline');
  if (needsEngage) summaryTags.push('Falta Iniciación');
  if (summaryTags.length === 0 && alliesCount > 0) {
    summaryTags.push('Base Aliada Equilibrada');
  }

  return {
    needsAp,
    needsAd,
    needsFrontline,
    needsEngage,
    adCount,
    apCount,
    summaryTags,
  };
}

function evaluateTacticalPairScore(
  candidateProf: ChampionTacticalProfile,
  enemyProf: ChampionTacticalProfile
): { advantage: number; reason?: string } {
  let delta = 0;
  let reason: string | undefined;

  if (enemyProf.isDiveOrAssassin) {
    if (ANTI_DIVE_PEEL_IDS.has(candidateProf.championId) || candidateProf.tags.includes('PEEL') || candidateProf.primaryClass === 'TANK') {
      delta += 0.04;
      reason = `Frena el dive de ${enemyProf.championName}`;
    } else if (candidateProf.isPoke && candidateProf.rangeType === 'RANGED' && !candidateProf.hasHardCc) {
      delta -= 0.035;
    }
  }

  if (enemyProf.primaryClass === 'TANK' || enemyProf.tags.includes('TANK')) {
    if (ANTI_TANK_IDS.has(candidateProf.championId) || candidateProf.primaryClass === 'MARKSMAN') {
      delta += 0.04;
      reason = reason || `Derrite tanques como ${enemyProf.championName}`;
    } else if (candidateProf.primaryClass === 'ASSASSIN') {
      delta -= 0.035;
    }
  }

  if (enemyProf.isPoke) {
    if (candidateProf.isEngage || candidateProf.isDiveOrAssassin) {
      delta += 0.035;
      reason = reason || `Castiga el rango/poke de ${enemyProf.championName}`;
    }
  }

  if (enemyProf.damageType === 'AD' && ARMOR_ANTI_AD_IDS.has(candidateProf.championId)) {
    delta += 0.03;
  }
  if (enemyProf.damageType === 'AP' && ANTI_AP_IDS.has(candidateProf.championId)) {
    delta += 0.03;
  }

  return { advantage: 0.5 + delta, reason };
}

/**
 * Calcula y ordena los mejores picks adaptativos contra toda la composición enemiga.
 */
export function computeTeamCounterPicks(input: TeamCounterInput): TeamCounterResult {
  const {
    myRole,
    revealedEnemies,
    revealedAllies = [],
    bannedIds = [],
    pickedIds = [],
    pickableIds,
    metaChampionsForRole,
    opggLiveCounters,
    opggStrongCounters = {},
    allySynergies = {},
    merakiProfiles,
    preferredChampionIds = [],
    limit = 6,
  } = input;

  const validEnemies = revealedEnemies.filter((e) => e && e.championId > 0);
  const validAllies = revealedAllies.filter((a) => a && a.championId > 0);

  const enemyThreatProfile = computeEnemyThreatProfile(validEnemies, merakiProfiles);
  const allyNeeds = computeAllyTeamNeeds(validAllies, myRole, merakiProfiles);

  const excludedIds = new Set<number>([
    ...bannedIds,
    ...pickedIds,
    ...validEnemies.map((e) => e.championId),
    ...validAllies.map((a) => a.championId),
  ]);

  const pickableSet =
    Array.isArray(pickableIds) && pickableIds.length > 0 ? new Set(pickableIds) : null;

  // Identificar rival directo en el mismo rol
  const directLaneEnemy =
    validEnemies.find((e) => e.role && e.role === myRole) ||
    validEnemies.find((e) => {
      if (e.role && e.role !== 'FILL') return false;
      return getChampionArchetypeRole(e.championId) === myRole;
    }) ||
    null;

  // Construir pool de candidatos válidos para myRole
  const metaMap = new Map<number, MetaLaneChampion>();
  for (const m of metaChampionsForRole) {
    if (!m || m.championId <= 0) continue;
    metaMap.set(m.championId, m);
  }

  const candidateIds = new Set<number>();
  for (const m of metaChampionsForRole) {
    if (m.championId > 0) candidateIds.add(m.championId);
  }
  for (const prefId of preferredChampionIds) {
    if (prefId > 0) {
      const arch = getChampionArchetypeRole(prefId);
      if (!arch || arch === myRole || myRole === 'FILL') {
        candidateIds.add(prefId);
      }
    }
  }
  if (directLaneEnemy && Array.isArray(opggLiveCounters[directLaneEnemy.championId])) {
    for (const cnt of opggLiveCounters[directLaneEnemy.championId]) {
      if (cnt.championId > 0) {
        candidateIds.add(cnt.championId);
      }
    }
  }

  // Contar cuántas fuentes vivas de OP.GG se usaron realmente
  let liveCountersUsedCount = 0;
  for (const enemy of validEnemies) {
    if (Array.isArray(opggLiveCounters[enemy.championId]) && opggLiveCounters[enemy.championId].length > 0) {
      liveCountersUsedCount++;
    }
  }
  let liveSynergiesUsedCount = 0;
  for (const ally of validAllies) {
    if (Array.isArray(allySynergies[ally.championId]) && allySynergies[ally.championId].length > 0) {
      liveSynergiesUsedCount++;
    }
  }

  const preferredSet = new Set(preferredChampionIds);
  const candidates: TeamCounterCandidate[] = [];

  for (const candId of candidateIds) {
    if (excludedIds.has(candId)) continue;
    if (pickableSet && !pickableSet.has(candId)) continue;

    const meta = metaMap.get(candId);
    const candProf = resolveProfile(candId, merakiProfiles);
    const candName = meta?.championName || candProf.championName || getChampionById(candId)?.name || `Campeón ${candId}`;

    const compReasons: string[] = [];
    const counteredEnemies: CounteredEnemyMatch[] = [];
    const synergyAllies: SynergyAllyMatch[] = [];

    // 1. Direct Lane Counter (40%)
    let laneCounterScore = 50;
    if (directLaneEnemy) {
      const directList = opggLiveCounters[directLaneEnemy.championId] || [];
      const directMatch = directList.find((c) => c.championId === candId);
      const directEnemyName = directLaneEnemy.championName || getChampionById(directLaneEnemy.championId)?.name || `Rival ${directLaneEnemy.championId}`;

      if (directMatch) {
        const wr = normalizeWinRate(directMatch.winRate, 0.52);
        laneCounterScore = clamp(50 + (wr - 0.5) * 650, 10, 100);
      } else {
        // Verificar si el rival directo counterea fuertemente a este candidato
        const enemyStrong = (opggStrongCounters[directLaneEnemy.championId] || []).find(
          (c) => c.championId === candId
        );
        if (enemyStrong) {
          const enemyWr = normalizeWinRate(enemyStrong.winRate, 0.54);
          laneCounterScore = clamp(50 - (enemyWr - 0.5) * 550, 8, 48);
        } else {
          const enemyProf = resolveProfile(directLaneEnemy.championId, merakiProfiles);
          const tactical = evaluateTacticalPairScore(candProf, enemyProf);
          laneCounterScore = clamp(50 + (tactical.advantage - 0.5) * 400, 25, 75);
          if (tactical.reason && tactical.advantage >= 0.53) {
            compReasons.push(tactical.reason);
          }
        }
      }

      if (directMatch && normalizeWinRate(directMatch.winRate, 0.5) >= 0.505) {
        compReasons.push(
          `Counter directo en línea vs ${directEnemyName} (${(normalizeWinRate(directMatch.winRate) * 100).toFixed(1)}% WR)`
        );
      }
    } else if (validEnemies.length > 0) {
      // Sin rival directo asignado al rol: evaluar promedio base neutro
      let sum = 0;
      let hits = 0;
      for (const e of validEnemies) {
        const match = (opggLiveCounters[e.championId] || []).find((c) => c.championId === candId);
        if (match) {
          sum += clamp(50 + (normalizeWinRate(match.winRate) - 0.5) * 520, 20, 90);
          hits++;
        }
      }
      laneCounterScore = hits > 0 ? sum / hits : 50;
    }

    // 2. Whole-Team Counter Coverage + Matriz Táctica de Clases (30%)
    let teamCoverageScore = 50;
    if (validEnemies.length > 0) {
      let opggHitsScore = 0;
      let tacticalScoreSum = 0;

      for (const enemy of validEnemies) {
        const eRole = enemy.role || getChampionArchetypeRole(enemy.championId) || 'FILL';
        const eName = enemy.championName || getChampionById(enemy.championId)?.name || `Enemigo ${enemy.championId}`;
        const eProf = resolveProfile(enemy.championId, merakiProfiles);

        const liveHit = (opggLiveCounters[enemy.championId] || []).find((c) => c.championId === candId);
        if (liveHit) {
          const wr = normalizeWinRate(liveHit.winRate, 0.52);
          counteredEnemies.push({
            enemyChampionId: enemy.championId,
            enemyChampionName: eName,
            enemyRole: eRole,
            winRate: wr,
            play: liveHit.play || 0,
            source: 'opgg_live',
          });
          opggHitsScore += (wr - 0.48) * 320;
        } else {
          const enemyBeatsMe = (opggStrongCounters[enemy.championId] || []).find((c) => c.championId === candId);
          if (enemyBeatsMe) {
            opggHitsScore -= (normalizeWinRate(enemyBeatsMe.winRate, 0.53) - 0.49) * 200;
          }
        }

        const tactical = evaluateTacticalPairScore(candProf, eProf);
        tacticalScoreSum += (tactical.advantage - 0.5) * 260;

        if (!liveHit && tactical.advantage >= 0.535) {
          counteredEnemies.push({
            enemyChampionId: enemy.championId,
            enemyChampionName: eName,
            enemyRole: eRole,
            winRate: Number(tactical.advantage.toFixed(3)),
            play: 0,
            source: 'tactical_matrix',
          });
        }
      }

      // Bonificaciones macro contra el perfil completo enemigo
      let macroBonus = 0;
      if (enemyThreatProfile.tankCount >= 2) {
        if (ANTI_TANK_IDS.has(candId) || candProf.primaryClass === 'MARKSMAN') {
          macroBonus += 16;
          compReasons.push('Alto daño sostenido contra doble tanque enemigo');
        } else if (candProf.primaryClass === 'ASSASSIN') {
          macroBonus -= 14;
        }
      }

      if (enemyThreatProfile.assassinDiveCount >= 2) {
        if (ANTI_DIVE_PEEL_IDS.has(candId) || candProf.tags.includes('PEEL') || candProf.primaryClass === 'TANK') {
          macroBonus += 16;
          compReasons.push('Fuerte anti-dive / peel contra asesinos rivales');
        } else if (candProf.isPoke && !candProf.hasHardCc) {
          macroBonus -= 12;
        }
      }

      if (enemyThreatProfile.pokeRangeCount >= 2 && (candProf.isEngage || candProf.isDiveOrAssassin)) {
        macroBonus += 12;
        compReasons.push('Iniciación eficaz contra composición de poke');
      }

      if (enemyThreatProfile.adCount >= 3 && ARMOR_ANTI_AD_IDS.has(candId)) {
        macroBonus += 16;
        compReasons.push('Excelente escalado de armadura vs equipo Full AD');
      }

      if (enemyThreatProfile.apCount >= 3 && ANTI_AP_IDS.has(candId)) {
        macroBonus += 14;
        compReasons.push('Sólida respuesta anti-magia vs composición AP');
      }

      if (enemyThreatProfile.ccHeavyCount >= 2 && ANTI_CC_IDS.has(candId)) {
        macroBonus += 10;
        compReasons.push('Resistencia / limpieza ante control pesado enemigo');
      }

      const avgTactical = tacticalScoreSum / validEnemies.length;
      teamCoverageScore = clamp(46 + opggHitsScore + avgTactical + macroBonus, 5, 100);
    }

    // Ordenar counteredEnemies priorizando OP.GG en vivo y mayor WR
    counteredEnemies.sort((a, b) => {
      if (a.source !== b.source) return a.source === 'opgg_live' ? -1 : 1;
      return b.winRate - a.winRate;
    });

    // 3. Ally Synergy + Comp Balance (15%)
    let synergyBalanceScore = 50;
    if (validAllies.length > 0) {
      let synDelta = 0;
      for (const ally of validAllies) {
        const allyRole = ally.role || getChampionArchetypeRole(ally.championId) || 'FILL';
        const allyName = ally.championName || getChampionById(ally.championId)?.name || `Aliado ${ally.championId}`;
        const list = allySynergies[ally.championId] || [];
        const match = list.find(
          (s) => s.synergyChampionId === candId || s.championId === candId
        );
        if (match) {
          const wr = normalizeWinRate(match.winRate, 0.51);
          synergyAllies.push({
            allyChampionId: ally.championId,
            allyChampionName: allyName,
            allyRole,
            winRate: wr,
            play: match.play || 0,
          });
          synDelta += (wr - 0.495) * 420;
          if (wr >= 0.515) {
            compReasons.push(`Gran sinergia con ${allyName} (${(wr * 100).toFixed(1)}% WR dúo)`);
          }
        }
      }

      let balanceDelta = 0;
      if (allyNeeds.needsAp && (candProf.damageType === 'AP' || candProf.damageType === 'HYBRID')) {
        balanceDelta += 18;
        compReasons.push('Aporta daño mágico (AP) que falta en tu equipo');
      }
      if (allyNeeds.needsAd && (candProf.damageType === 'AD' || candProf.damageType === 'HYBRID')) {
        balanceDelta += 18;
        compReasons.push('Aporta daño físico (AD) necesario');
      }
      if (allyNeeds.needsFrontline && candProf.isFrontline) {
        balanceDelta += 15;
        compReasons.push('Provee frontline resistente para el equipo');
      }
      if (allyNeeds.needsEngage && candProf.isEngage) {
        balanceDelta += 13;
        compReasons.push('Aporta iniciación clave en peleas de equipo');
      }

      // Penalizar exceso mono-daño en aliados
      if (allyNeeds.adCount >= 3 && candProf.damageType === 'AD') {
        balanceDelta -= 16;
      }
      if (allyNeeds.apCount >= 3 && candProf.damageType === 'AP') {
        balanceDelta -= 16;
      }

      synergyBalanceScore = clamp(48 + synDelta + balanceDelta, 5, 100);
    }

    // 4. Live Meta Strength + trendDelta (15%)
    const metaWr = normalizeWinRate(meta?.winRate, 0.5);
    const metaTier = meta?.tier ?? 3;
    const metaPlay = meta?.play ?? 5000;
    const trendDelta = meta?.trendDelta ?? 0;

    const tierBase = metaTier === 1 ? 78 : metaTier === 2 ? 66 : metaTier === 3 ? 52 : metaTier === 4 ? 38 : 24;
    const wrBonus = (metaWr - 0.5) * 450;
    const trendBonus = clamp(trendDelta * 2.2, -12, 12);
    const prefBonus = preferredSet.has(candId) ? 4 : 0;
    const metaScore = clamp(tierBase + wrBonus + trendBonus + prefBonus, 5, 100);

    if (trendDelta >= 3) {
      compReasons.push(`En alza en el meta (↑${trendDelta} puestos vs parche anterior)`);
    }

    const weightedTotal =
      laneCounterScore * 0.4 +
      teamCoverageScore * 0.3 +
      synergyBalanceScore * 0.15 +
      metaScore * 0.15;

    const totalScore = Math.round(clamp(weightedTotal, 0, 100));

    // Deduplicar razones manteniendo orden
    const uniqueReasons = Array.from(new Set(compReasons)).slice(0, 4);

    candidates.push({
      championId: candId,
      championName: candName,
      role: myRole,
      totalScore,
      scoreBreakdown: {
        laneCounterScore: Math.round(laneCounterScore),
        teamCoverageScore: Math.round(teamCoverageScore),
        synergyBalanceScore: Math.round(synergyBalanceScore),
        metaScore: Math.round(metaScore),
      },
      counteredEnemies,
      synergyAllies,
      compReasons: uniqueReasons,
      metaWinRate: metaWr,
      metaTier,
      metaPlay,
      trendDelta,
    });
  }

  candidates.sort((a, b) => {
    if (b.totalScore !== a.totalScore) return b.totalScore - a.totalScore;
    if (Math.abs(b.metaWinRate - a.metaWinRate) > 0.001) return b.metaWinRate - a.metaWinRate;
    return a.championId - b.championId;
  });

  return {
    myRole,
    directLaneEnemy,
    enemyThreatProfile,
    allyNeeds,
    candidates: candidates.slice(0, limit),
    liveCountersUsedCount,
    liveSynergiesUsedCount,
  };
}
