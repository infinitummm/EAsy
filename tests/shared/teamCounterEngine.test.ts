import { describe, it, expect } from 'vitest';
import {
  computeTeamCounterPicks,
  computeEnemyThreatProfile,
  computeAllyTeamNeeds,
} from '../../src/shared/teamCounterEngine';
import type { MetaLaneChampion, OpGgCounterEntry, OpGgSynergyEntry } from '../../src/shared/types';

function makeMeta(
  championId: number,
  championName: string,
  role: MetaLaneChampion['role'],
  opts: Partial<MetaLaneChampion> = {}
): MetaLaneChampion {
  return {
    championId,
    championName,
    role,
    tier: opts.tier ?? 2,
    rank: opts.rank ?? 5,
    rankPrevPatch: opts.rankPrevPatch,
    trendDelta: opts.trendDelta ?? 0,
    winRate: opts.winRate ?? 0.51,
    pickRate: opts.pickRate ?? 0.06,
    banRate: opts.banRate ?? 0.04,
    kda: 2.4,
    play: opts.play ?? 25000,
    win: Math.round((opts.play ?? 25000) * (opts.winRate ?? 0.51)),
    banScore: 60,
  };
}

describe('teamCounterEngine - Motor Adaptativo de Counter de Equipo', () => {
  it('calcula correctamente el perfil de amenazas enemigo (AD, Tanques, Dive, CC)', () => {
    const profile = computeEnemyThreatProfile([
      { championId: 54, championName: 'Malphite', role: 'TOP' }, // TANK, ENGAGE, CC
      { championId: 113, championName: 'Sejuani', role: 'JUNGLE' }, // TANK, ENGAGE, CC
      { championId: 238, championName: 'Zed', role: 'MIDDLE' }, // AD, ASSASSIN/DIVE
      { championId: 222, championName: 'Jinx', role: 'BOTTOM' }, // AD, MARKSMAN
      { championId: 555, championName: 'Pyke', role: 'UTILITY' }, // AD, ASSASSIN/DIVE, CC
    ]);

    expect(profile.adCount).toBe(3);
    expect(profile.tankCount).toBe(2);
    expect(profile.assassinDiveCount).toBe(2);
    expect(profile.ccHeavyCount).toBeGreaterThanOrEqual(2);
    expect(profile.summaryTags).toContain('Alto Daño AD');
    expect(profile.summaryTags).toContain('Doble Tanque / Frontline');
    expect(profile.summaryTags).toContain('Dive / Asesinos');
  });

  it('detecta necesidades de composición aliada (falta AP, frontline, engage)', () => {
    const needs = computeAllyTeamNeeds(
      [
        { championId: 114, championName: 'Fiora', role: 'TOP' }, // AD fighter, no frontline/engage
        { championId: 234, championName: 'Viego', role: 'JUNGLE' }, // AD dive
        { championId: 222, championName: 'Jinx', role: 'BOTTOM' }, // AD marksman
      ],
      'MIDDLE'
    );

    expect(needs.needsAp).toBe(true);
    expect(needs.needsAd).toBe(false);
    expect(needs.needsEngage).toBe(true);
    expect(needs.adCount).toBe(3);
    expect(needs.apCount).toBe(0);
    expect(needs.summaryTags).toContain('Falta Daño AP');
  });

  it('prioriza counters directos + cobertura multi-enemigo + sinergia de aliado sobre el meta plano', () => {
    const metaMid: MetaLaneChampion[] = [
      makeMeta(103, 'Ahri', 'MIDDLE', { tier: 1, winRate: 0.515, trendDelta: 1 }),
      makeMeta(127, 'Lissandra', 'MIDDLE', { tier: 2, winRate: 0.512, trendDelta: 4 }),
      makeMeta(99, 'Lux', 'MIDDLE', { tier: 1, winRate: 0.52, trendDelta: 0 }),
    ];

    // Enemigos: Zed (MID), Kha'Zix (JG), Samira (ADC) -> mucho dive/asesinos
    const enemies = [
      { championId: 238, championName: 'Zed', role: 'MIDDLE' as const },
      { championId: 121, championName: "Kha'Zix", role: 'JUNGLE' as const },
      { championId: 360, championName: 'Samira', role: 'BOTTOM' as const },
    ];

    const opggLiveCounters: Record<number, OpGgCounterEntry[]> = {
      238: [{ championId: 127, championName: 'Lissandra', winRate: 0.556, play: 4200 }],
      121: [{ championId: 127, championName: 'Lissandra', winRate: 0.542, play: 1800 }],
      360: [{ championId: 127, championName: 'Lissandra', winRate: 0.538, play: 1500 }],
    };

    const allySynergies: Record<number, OpGgSynergyEntry[]> = {
      59: [
        {
          championId: 59,
          championName: 'Jarvan IV',
          position: 'JUNGLE',
          synergyChampionId: 127,
          synergyChampionName: 'Lissandra',
          synergyPosition: 'MIDDLE',
          play: 3500,
          win: 1925,
          winRate: 0.55,
        },
      ],
    };

    const result = computeTeamCounterPicks({
      myRole: 'MIDDLE',
      revealedEnemies: enemies,
      revealedAllies: [
        { championId: 59, championName: 'Jarvan IV', role: 'JUNGLE' },
        { championId: 222, championName: 'Jinx', role: 'BOTTOM' },
      ],
      metaChampionsForRole: metaMid,
      opggLiveCounters,
      allySynergies,
    });

    expect(result.candidates.length).toBe(3);
    expect(result.candidates[0].championId).toBe(127); // Lissandra debe ser #1
    expect(result.candidates[0].totalScore).toBeGreaterThan(result.candidates[1].totalScore);
    expect(result.candidates[0].counteredEnemies.length).toBe(3);
    expect(result.candidates[0].synergyAllies).toHaveLength(1);
    expect(result.candidates[0].synergyAllies[0].allyChampionId).toBe(59);
    expect(result.liveCountersUsedCount).toBe(3);
    expect(result.liveSynergiesUsedCount).toBe(1);
  });

  it('respeta bannedIds, pickedIds y pickableIds, y es completamente determinista', () => {
    const metaTop: MetaLaneChampion[] = [
      makeMeta(54, 'Malphite', 'TOP', { tier: 1, winRate: 0.525 }),
      makeMeta(122, 'Darius', 'TOP', { tier: 1, winRate: 0.515 }),
      makeMeta(516, 'Ornn', 'TOP', { tier: 2, winRate: 0.518 }),
      makeMeta(164, 'Camille', 'TOP', { tier: 2, winRate: 0.512 }),
    ];

    const input = {
      myRole: 'TOP' as const,
      revealedEnemies: [
        { championId: 24, championName: 'Jax', role: 'TOP' as const },
        { championId: 222, championName: 'Jinx', role: 'BOTTOM' as const },
      ],
      bannedIds: [54], // Malphite baneado
      pickedIds: [122], // Darius ya tomado
      pickableIds: [54, 516], // Solo Malphite (baneado) y Ornn elegibles
      metaChampionsForRole: metaTop,
      opggLiveCounters: {
        24: [{ championId: 516, championName: 'Ornn', winRate: 0.534, play: 2200 }],
      },
    };

    const run1 = computeTeamCounterPicks(input);
    const run2 = computeTeamCounterPicks(input);

    expect(run1).toEqual(run2);
    expect(run1.candidates.map((c) => c.championId)).toEqual([516]);
  });
});
