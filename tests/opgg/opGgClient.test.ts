import { describe, it, expect, vi, beforeEach } from 'vitest';
import { OpGgClient, formatChampionForOpGg } from '../../src/main/opgg/OpGgClient';
import type { IDatabaseService } from '../../src/shared/contracts';

describe('OpGgClient - Integración MCP oficial de OP.GG', () => {
  describe('formatChampionForOpGg', () => {
    it('formatea nombres estándar y complejos al formato UPPER_SNAKE_CASE requerido', () => {
      expect(formatChampionForOpGg('Smolder')).toBe('SMOLDER');
      expect(formatChampionForOpGg('Caitlyn')).toBe('CAITLYN');
      expect(formatChampionForOpGg("K'Sante")).toBe('KSANTE');
      expect(formatChampionForOpGg("Cho'Gath")).toBe('CHOGATH');
      expect(formatChampionForOpGg("Kai'Sa")).toBe('KAISA');
      expect(formatChampionForOpGg('Dr. Mundo')).toBe('DR_MUNDO');
      expect(formatChampionForOpGg('Lee Sin')).toBe('LEE_SIN');
      expect(formatChampionForOpGg('Wukong')).toBe('WUKONG');
      expect(formatChampionForOpGg('MonkeyKing')).toBe('WUKONG');
      expect(formatChampionForOpGg('Nunu & Willump')).toBe('NUNU_WILLUMP');
      expect(formatChampionForOpGg('Renata Glasc')).toBe('RENATA_GLASC');
    });
  });

  describe('construirClaveCache', () => {
    it('genera la clave acordada con elo y parche', () => {
      const client = new OpGgClient();
      const clave = client.construirClaveCache(901, 'BOTTOM', 51, 'emerald_plus', '26.20.1');
      expect(clave).toBe('opgg:901:adc:51:emerald_plus:26.20');
    });

    it('utiliza "none" si el rival es indefinido', () => {
      const client = new OpGgClient();
      const clave = client.construirClaveCache(901, 'BOTTOM', undefined, 'diamond_plus', '26.20');
      expect(clave).toBe('opgg:901:adc:none:diamond_plus:26.20');
    });
  });

  describe('getLaneMatchupGuide', () => {
    let mockDb: IDatabaseService;
    let mockFetch: ReturnType<typeof vi.fn>;

    const mockOpGgResponse = {
      lang: 'en_US',
      position: 'adc',
      my_champion: 'SMOLDER',
      opponent_champion: 'CAITLYN',
      data: {
        summary: {
          id: 901,
          average_stats: { play: 150000, win_rate: 0.49 },
          positions: [
            {
              name: 'BOTTOM',
              stats: { play: 120000, win_rate: 0.49 },
              counters: [{ champion_id: 30, champion_name: 'Karthus', play: 200, win: 90 }],
            },
          ],
        },
        runes: [
          {
            id: 8992,
            primary_page_id: 8200,
            primary_page_name: 'Sorcery',
            primary_rune_ids: [8992, 8275, 8234, 8236],
            secondary_page_id: 8300,
            secondary_page_name: 'Inspiration',
            secondary_rune_ids: [8304, 8316],
            stat_mod_ids: [5008, 5010, 5001],
            play: 4367,
            win: 2245,
            pick_rate: 0.4592,
          },
        ],
        core_items: [
          {
            ids: [3508, 3071, 3161],
            ids_names: ['Essence Reaver', 'Black Cleaver', 'Spear of Shojin'],
            play: 1511,
            win: 807,
            pick_rate: 0.2168,
          },
        ],
        starter_items: [
          {
            ids: [1055, 2003],
            ids_names: ["Doran's Blade", 'Health Potion'],
            play: 5548,
            win: 2847,
            pick_rate: 0.60,
          },
        ],
        boots: [
          {
            ids: [3008],
            ids_names: ['Gluttonous Greaves'],
            play: 3861,
            win: 2048,
            pick_rate: 0.44,
          },
        ],
        summoner_spells: [
          {
            ids: [4, 21],
            ids_names: ['Flash', 'Barrier'],
            play: 8261,
            win: 4196,
            pick_rate: 0.88,
          },
        ],
        skills: [{ order: ['Q', 'W', 'E', 'Q', 'Q', 'R'], play: 3000, win: 1500, pick_rate: 0.7 }],
        skill_masteries: [{ ids: ['Q', 'W', 'E'], play: 3000, win: 1500, pick_rate: 0.9 }],
        opponent_champion_tip: 'Mantener distancia al nivel 1-2 y no intercambiar en rango de Headshot.',
      },
    };

    beforeEach(() => {
      mockDb = {
        getMatchupCache: vi.fn().mockReturnValue(null),
        setMatchupCache: vi.fn(),
        recordApiCall: vi.fn(),
        getApiCallCount: vi.fn().mockReturnValue(0),
      } as unknown as IDatabaseService;

      mockFetch = vi.fn().mockResolvedValue({
        ok: true,
        status: 200,
        json: async () => ({
          jsonrpc: '2.0',
          id: 1,
          result: {
            content: [{ type: 'text', text: JSON.stringify(mockOpGgResponse) }],
          },
        }),
      });
    });

    it('devuelve datos en caché si existen sin llamar a la red', async () => {
      const cachedData = {
        myChampionId: 901,
        opponentChampionId: 51,
        position: 'BOTTOM' as const,
        patch: '26.20',
        elo: 'emerald_plus',
        runes: [],
        starterItems: [],
        boots: [],
        coreItems: [],
        summonerSpells: [],
        skillOrder: [],
        skillPriority: [],
        totalMatches: 4367,
      };

      (mockDb.getMatchupCache as any).mockReturnValue({
        opggData: cachedData,
      });

      const client = new OpGgClient({ dbService: mockDb, fetchImpl: mockFetch as any });
      const result = await client.getLaneMatchupGuide({
        championId: 901,
        opponentId: 51,
        role: 'BOTTOM',
      });

      expect(result).toEqual(cachedData);
      expect(mockFetch).not.toHaveBeenCalled();
    });

    it('realiza llamada a OP.GG MCP, procesa IDs y traduce nombres a español', async () => {
      const client = new OpGgClient({ dbService: mockDb, fetchImpl: mockFetch as any });
      const result = await client.getLaneMatchupGuide({
        championId: 901, // Smolder
        opponentId: 51, // Caitlyn
        role: 'BOTTOM',
      });

      expect(mockFetch).toHaveBeenCalledTimes(1);
      expect(mockDb.recordApiCall).toHaveBeenCalledWith('OPGG', '/mcp/lol_get_lane_matchup_guide', 200);

      // Verificar runas
      expect(result.runes.length).toBe(1);
      expect(result.runes[0].primaryPageId).toBe(8200); // Brujería
      expect(result.runes[0].primaryPageName).toBe('Brujería');
      expect(result.runes[0].primaryRuneIds).toEqual([8992, 8275, 8234, 8236]);
      expect(result.runes[0].secondaryPageId).toBe(8300); // Inspiración
      expect(result.runes[0].secondaryRuneIds).toEqual([8304, 8316]);

      // Verificar core items
      expect(result.coreItems[0].ids).toEqual([3508, 3071, 3161]);
      expect(result.coreItems[0].names).toEqual([
        'Segador de Esencia',
        'Cuchilla Negra',
        'Lanza de Shojin',
      ]);

      // Verificar spells
      expect(result.summonerSpells[0].ids).toEqual([4, 21]);
      expect(result.summonerSpells[0].names).toEqual(['Destello', 'Barrera']);

      // Verificar que se guardó en BD
      expect(mockDb.setMatchupCache).toHaveBeenCalled();
    });

    it('detecta muestra pequeña (< 50 partidas) y añade advertencia de fallback', async () => {
      const lowSampleResponse = JSON.parse(JSON.stringify(mockOpGgResponse));
      lowSampleResponse.data.runes[0].play = 12; // Menos de 50 partidas
      lowSampleResponse.data.core_items[0].play = 8;

      mockFetch.mockResolvedValue({
        ok: true,
        status: 200,
        json: async () => ({
          jsonrpc: '2.0',
          id: 1,
          result: {
            content: [{ type: 'text', text: JSON.stringify(lowSampleResponse) }],
          },
        }),
      });

      const client = new OpGgClient({ dbService: mockDb, fetchImpl: mockFetch as any });
      const result = await client.getLaneMatchupGuide({
        championId: 901,
        opponentId: 51,
        role: 'BOTTOM',
      });

      expect(result.isGeneralBuildFallback).toBe(true);
      expect(result.sampleSizeWarning).toContain('Muestra reducida');
    });

    it('reintenta ante error 429 con backoff', async () => {
      // 1ra llamada: 429, 2da llamada: 200
      mockFetch
        .mockResolvedValueOnce({
          ok: false,
          status: 429,
        })
        .mockResolvedValueOnce({
          ok: true,
          status: 200,
          json: async () => ({
            jsonrpc: '2.0',
            id: 1,
            result: {
              content: [{ type: 'text', text: JSON.stringify(mockOpGgResponse) }],
            },
          }),
        });

      const client = new OpGgClient({ dbService: mockDb, fetchImpl: mockFetch as any });
      const result = await client.getLaneMatchupGuide({
        championId: 901,
        opponentId: 51,
        role: 'BOTTOM',
      });

      expect(mockFetch).toHaveBeenCalledTimes(2);
      expect(result.coreItems[0].ids).toEqual([3508, 3071, 3161]);
    });

    it('genera variantes de build vinculadas con runas (buildVariants) y orden de 18 niveles', async () => {
      const client = new OpGgClient({ dbService: mockDb, fetchImpl: mockFetch as any });
      const result = await client.getLaneMatchupGuide({
        championId: 901,
        opponentId: 51,
        role: 'BOTTOM',
      });

      expect(result.buildVariants).toBeDefined();
      expect(result.buildVariants!.length).toBeGreaterThanOrEqual(3);
      expect(result.buildVariants![0].runePage.primaryRuneIds.length).toBe(4);
      expect(result.buildVariants![0].completedItems.length).toBeGreaterThanOrEqual(4);
      expect(result.buildVariants![0].skillOrder.length).toBe(18);
      // Verificar que diferentes variantes tienen distintas páginas de runas
      expect(result.buildVariants![1].runePage.primaryRuneIds[0]).not.toBe(
        result.buildVariants![0].runePage.primaryRuneIds[0]
      );
    });

    it('obtiene sugerencias meta de bloqueos y picks por línea (getLaneMetaChampions)', async () => {
      const client = new OpGgClient({ dbService: mockDb, fetchImpl: mockFetch as any });
      const meta = await client.getLaneMetaChampions(false);

      expect(meta.TOP.length).toBeGreaterThanOrEqual(6);
      expect(meta.JUNGLE.length).toBeGreaterThanOrEqual(6);
      expect(meta.MIDDLE.length).toBeGreaterThanOrEqual(6);
      expect(meta.BOTTOM.length).toBeGreaterThanOrEqual(6);
      expect(meta.UTILITY.length).toBeGreaterThanOrEqual(6);
      expect(meta.MIDDLE[0]).toHaveProperty('championId');
      expect(meta.MIDDLE[0]).toHaveProperty('winRate');
      expect(meta.MIDDLE[0]).toHaveProperty('banRate');
      expect(meta.MIDDLE[0]).toHaveProperty('tier');
    });

    it('usa parche 26.24 como fallback, traduce runa 8992 y usa caché en memoria sin dbService', async () => {
      const client = new OpGgClient({ fetchImpl: mockFetch as any });
      expect(client.resolverParche()).toBe('26.24');
      expect((client as any).traducirRuna(8992)).toBe('Toque de la Muerte Ígnea');

      await client.getLaneMatchupGuide({
        championId: 901,
        opponentId: 51,
        role: 'BOTTOM',
        patch: '26.24',
      });
      await client.getLaneMatchupGuide({
        championId: 901,
        opponentId: 51,
        role: 'BOTTOM',
        patch: '26.24',
      });

      expect(mockFetch).toHaveBeenCalledTimes(1);
    });

    it('redirige automáticamente a build general si llega un espejo (championId === opponentId) y deduplica 4°-6° ítem', async () => {
      const client = new OpGgClient({ fetchImpl: mockFetch as any });
      const res = await client.getLaneMatchupGuide({
        championId: 64, // Lee Sin
        opponentId: 64, // Espejo
        role: 'JUNGLE',
        patch: '26.24',
      });

      // Debe haber llamado a lol_get_champion_analysis en lugar de dejar el espejo vacío
      expect(mockFetch).toHaveBeenCalled();
      const firstBody = JSON.parse(String(mockFetch.mock.calls[0][1]?.body || '{}'));
      expect(firstBody?.params?.name).toBe('lol_get_champion_analysis');

      // Verificar deduplicación de situacionales/4°-6° objeto cuando el 4°, 5° y 6° coinciden en 3026
      const rec = client.construirRecomendacionDeterminista(
        {
          ...res,
          myChampionId: 64,
          opponentChampionId: 0,
          position: 'JUNGLE',
          coreItems: [{ ids: [6692, 3071, 6333], names: ['Eclipse', 'Black Cleaver', "Death's Dance"], play: 5000, win: 2750, pickRate: 0.3 }],
          boots: [{ ids: [3047], names: ['Plated Steelcaps'], play: 5000, win: 2700, pickRate: 0.5 }],
          starterItems: [{ ids: [1101, 2003], names: ['Scorchclaw Pup', 'Health Potion'], play: 5000, win: 2700, pickRate: 0.8 }],
          fourthItems: [
            { ids: [3026], names: ['Guardian Angel'], play: 2000, win: 1120, pickRate: 0.3 },
            { ids: [3156], names: ['Maw of Malmortius'], play: 1500, win: 830, pickRate: 0.2 },
          ],
          fifthItems: [
            { ids: [3026], names: ['Guardian Angel'], play: 1800, win: 1000, pickRate: 0.3 },
            { ids: [3053], names: ["Sterak's Gage"], play: 1200, win: 680, pickRate: 0.2 },
          ],
          sixthItems: [
            { ids: [3026], names: ['Guardian Angel'], play: 1400, win: 780, pickRate: 0.3 },
            { ids: [3142], names: ["Youmuu's Ghostblade"], play: 900, win: 520, pickRate: 0.15 },
          ],
        },
        'Lee Sin',
        'JUNGLE',
        '26.24',
        true
      );

      expect(rec.buildRecommendation.coreItems).toEqual([6692, 3071, 6333]);
      expect(rec.buildRecommendation.completedItems).toHaveLength(6);
      const sitIds = rec.buildRecommendation.situationalItems.map((s) => s.itemId);
      expect(new Set(sitIds).size).toBe(sitIds.length);
      expect(sitIds).toContain(3026);
      expect(sitIds).toContain(3156);
      expect(sitIds).toContain(3053);
    });

    it('invierte correctamente winrate de counters en summary.positions[].counters[] ((play - win) / play) y weak_counters', async () => {
      const client = new OpGgClient({ fetchImpl: mockFetch as any });
      // Caso 1: summary.positions[].counters[] (Karthus play=200, win=90 del target => counter WR = 110/200 = 0.55)
      const matchupRes = await client.getLaneMatchupGuide({
        championId: 901,
        opponentId: 51,
        role: 'BOTTOM',
        patch: '26.24',
      });
      expect(matchupRes.counters).toBeDefined();
      expect(matchupRes.counters![0].championId).toBe(30);
      expect(matchupRes.counters![0].winRate).toBeCloseTo(0.55, 4);

      // Caso 2: getChampionAnalysis con weak_counters y strong_counters
      const analysisPayload = {
        data: {
          runes: mockOpGgResponse.data.runes,
          core_items: mockOpGgResponse.data.core_items,
          boots: mockOpGgResponse.data.boots,
          starter_items: mockOpGgResponse.data.starter_items,
          summoner_spells: mockOpGgResponse.data.summoner_spells,
          weak_counters: [
            { champion_id: 238, champion_name: 'Zed', counter_win_rate: 0.562, my_win_rate: 0.438, play: 1000, win: 438 },
            { champion_id: 55, champion_name: 'Katarina', my_win_rate: 0.46, play: 800, win: 368 },
            { champion_id: 105, champion_name: 'Fizz', play: 500, win: 215 },
          ],
          strong_counters: [
            { champion_id: 99, champion_name: 'Lux', play: 600, win: 342, win_rate: 0.57 },
          ],
        },
      };
      mockFetch.mockResolvedValueOnce({
        ok: true,
        status: 200,
        json: async () => ({
          jsonrpc: '2.0',
          id: 2,
          result: { content: [{ type: 'text', text: JSON.stringify(analysisPayload) }] },
        }),
      });

      const analysisRes = await client.getChampionAnalysis({
        championId: 103,
        role: 'MIDDLE',
        patch: '26.24',
      });
      expect(analysisRes.counters![0].winRate).toBeCloseTo(0.562, 4);
      expect(analysisRes.counters![1].winRate).toBeCloseTo(0.54, 4);
      expect(analysisRes.counters![2].winRate).toBeCloseTo(0.57, 4);
      expect(analysisRes.strongCounters).toHaveLength(1);
      expect(analysisRes.strongCounters![0].championId).toBe(99);
      expect(analysisRes.strongCounters![0].winRate).toBeCloseTo(0.57, 4);
    });

    it('consulta sinergias de aliados con lol_get_champion_synergies y usa caché de 30 minutos', async () => {
      const synergyPayload = {
        data: {
          synergies: [
            {
              champion_id: 412,
              champion_name: 'Thresh',
              position: 'support',
              synergy_champion_id: 222,
              synergy_champion_name: 'Jinx',
              synergy_position: 'adc',
              play: 12000,
              win: 6420,
              win_rate: 0.535,
              score: 92.4,
              score_rank: 1,
            },
          ],
        },
      };

      mockFetch.mockResolvedValueOnce({
        ok: true,
        status: 200,
        json: async () => ({
          jsonrpc: '2.0',
          id: 3,
          result: { content: [{ type: 'text', text: JSON.stringify(synergyPayload) }] },
        }),
      });

      const client = new OpGgClient({ fetchImpl: mockFetch as any });
      const first = await client.getChampionSynergies({
        championId: 412,
        allyRole: 'UTILITY',
        myRole: 'BOTTOM',
      });
      const second = await client.getChampionSynergies({
        championId: 412,
        allyRole: 'UTILITY',
        myRole: 'BOTTOM',
      });

      expect(mockFetch).toHaveBeenCalledTimes(1);
      const sentBody = JSON.parse(String(mockFetch.mock.calls[0][1]?.body || '{}'));
      expect(sentBody.params.name).toBe('lol_get_champion_synergies');
      expect(sentBody.params.arguments).toEqual({
        champion: 'THRESH',
        my_position: 'support',
        synergy_position: 'adc',
        lang: 'en_US',
        desired_output_fields: [
          'data.synergies[].{champion_id,champion_name,play,position,score,score_rank,synergy_champion_id,synergy_champion_name,synergy_position,win,win_rate}',
        ],
      });

      expect(first).toHaveLength(1);
      expect(first[0].synergyChampionId).toBe(222);
      expect(first[0].winRate).toBeCloseTo(0.535, 4);
      expect(first[0].scoreRank).toBe(1);
      expect(second).toEqual(first);
    });

    it('calcula trendDelta (rankPrevPatch - rank) en getLaneMetaChampions', async () => {
      const metaPayload = {
        data: {
          positions: {
            mid: [
              {
                champion: 'Ahri',
                tier: 1,
                rank: 2,
                rank_prev: 3,
                rank_prev_patch: 7,
                win_rate: 0.525,
                pick_rate: 0.11,
                ban_rate: 0.05,
                play: 50000,
                win: 26250,
              },
            ],
            top: [],
            jungle: [],
            adc: [],
            support: [],
          },
        },
      };

      mockFetch.mockResolvedValueOnce({
        ok: true,
        status: 200,
        json: async () => ({
          jsonrpc: '2.0',
          id: 4,
          result: { content: [{ type: 'text', text: JSON.stringify(metaPayload) }] },
        }),
      });

      const client = new OpGgClient({ fetchImpl: mockFetch as any });
      const meta = await client.getLaneMetaChampions(true);
      expect(meta.MIDDLE[0].rank).toBe(2);
      expect(meta.MIDDLE[0].rankPrevPatch).toBe(7);
      expect(meta.MIDDLE[0].trendDelta).toBe(5);
    });
  });
});
