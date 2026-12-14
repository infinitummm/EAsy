import { describe, it, expect } from 'vitest';
import {
  buildHexBoardGrid,
  filterTftDecks,
  formatTftAugmentPickRate,
  formatTftPhaseLabel,
  formatTftQueueLabel,
  getTftTierTheme,
  getTraitStyleTheme,
  getUnitCostTheme,
  normalizeTftAugmentTier,
  shouldShowTftTab,
} from '../../src/shared/tftMeta';
import type { TftDeckUnit, TftMetaDeck } from '../../src/shared/types';

function makeUnit(partial: Partial<TftDeckUnit> & { key: string; name: string }): TftDeckUnit {
  return {
    cost: 4,
    starTier: 2,
    iconUrl: `https://ddragon.leagueoflegends.com/cdn/16.24.1/img/tft-champion/${partial.key}.png`,
    items: [],
    cellX: 1,
    cellY: 1,
    isCore: false,
    priority: null,
    ...partial,
  };
}

const SAMPLE_DECKS: TftMetaDeck[] = [
  {
    id: 'deck-a',
    name: 'Coloso Vayne',
    tier: 'S',
    opScore: 4.1,
    cost: 78,
    teamCode: 'CODE_VAYNE',
    playstyle: 'Reroll Nv.6',
    difficulty: 2,
    avgPlacement: 3.6,
    top4Rate: 68.5,
    winRate: 18.2,
    pickRate: 3.1,
    sampleSize: 42000,
    units: [
      makeUnit({ key: 'DA_Vayne19', name: 'Vayne', cost: 3, starTier: 3, cellX: 1, cellY: 1, isCore: true }),
      makeUnit({ key: 'DA_Shen19', name: 'Shen', cost: 2, cellX: 4, cellY: 4 }),
    ],
    traits: [
      { key: 'DA_Colossus19', name: 'Coloso', iconUrl: '', style: 3, numUnits: 4 },
    ],
  },
  {
    id: 'deck-op',
    name: 'Clásica Jhin',
    tier: 'OP',
    opScore: 5.01,
    cost: 102,
    teamCode: '0241544a40041140841943243a42a000TFTSet19',
    playstyle: 'Fast 8',
    difficulty: 2,
    avgPlacement: 2.7,
    top4Rate: 85.3,
    winRate: 29.0,
    pickRate: 2.8,
    sampleSize: 146569,
    units: [
      makeUnit({ key: 'DA_Jhin19', name: 'Jhin', cost: 4, cellX: 7, cellY: 1, isCore: true, priority: 1 }),
      makeUnit({ key: 'DA_Nasus19', name: 'Nasus', cost: 4, cellX: 4, cellY: 4 }),
    ],
    traits: [
      { key: 'DA_Virtuosos19', name: 'Virtuosos', iconUrl: '', style: 3, numUnits: 4 },
      { key: 'DA_Jazz19', name: 'Jazz', iconUrl: '', style: 3, numUnits: 3 },
      { key: 'DA_Mosher19', name: 'Mosher', iconUrl: '', style: 0, numUnits: 1 },
    ],
  },
];

describe('TFT Meta Helpers y Visibilidad Contextual', () => {
  describe('shouldShowTftTab', () => {
    it('oculta la pestaña TFT por defecto cuando no está detectado ni en modo vista previa', () => {
      expect(shouldShowTftTab({ detected: false }, { tftPreviewMode: false })).toBe(false);
      expect(shouldShowTftTab(null, null)).toBe(false);
    });

    it('muestra la pestaña TFT automáticamente cuando se detecta el cliente TFT', () => {
      expect(shouldShowTftTab({ detected: true }, { tftPreviewMode: false })).toBe(true);
    });

    it('muestra la pestaña TFT si el usuario habilita Vista Previa manual en Ajustes', () => {
      expect(shouldShowTftTab({ detected: false }, { tftPreviewMode: true })).toBe(true);
    });
  });

  describe('filterTftDecks', () => {
    it('ordena composiciones priorizando OP sobre S', () => {
      const res = filterTftDecks(SAMPLE_DECKS);
      expect(res.map((d) => d.id)).toEqual(['deck-op', 'deck-a']);
    });

    it('filtra por tier exacto', () => {
      expect(filterTftDecks(SAMPLE_DECKS, { tier: 'OP' }).map((d) => d.id)).toEqual(['deck-op']);
      expect(filterTftDecks(SAMPLE_DECKS, { tier: 'S' }).map((d) => d.id)).toEqual(['deck-a']);
    });

    it('busca sin tildes por nombre de compo, campeón, rasgo activo y estilo', () => {
      expect(filterTftDecks(SAMPLE_DECKS, { query: 'clasica' }).map((d) => d.id)).toEqual(['deck-op']);
      expect(filterTftDecks(SAMPLE_DECKS, { query: 'vayne' }).map((d) => d.id)).toEqual(['deck-a']);
      expect(filterTftDecks(SAMPLE_DECKS, { query: 'virtuosos' }).map((d) => d.id)).toEqual(['deck-op']);
      expect(filterTftDecks(SAMPLE_DECKS, { query: 'fast 8' }).map((d) => d.id)).toEqual(['deck-op']);
      // Rasgos inactivos (style === 0) no deben contaminar la búsqueda
      expect(filterTftDecks(SAMPLE_DECKS, { query: 'mosher' })).toHaveLength(0);
    });
  });

  describe('buildHexBoardGrid', () => {
    it('ubica cellY=4 en frontline (fila 0) y cellY=1 en backline (fila 3)', () => {
      const grid = buildHexBoardGrid(SAMPLE_DECKS[1].units);
      expect(grid).toHaveLength(4);
      expect(grid[0]).toHaveLength(7);
      // Nasus en (x=4, y=4) -> row 0, col 3
      expect(grid[0][3]?.name).toBe('Nasus');
      // Jhin en (x=7, y=1) -> row 3, col 6
      expect(grid[3][6]?.name).toBe('Jhin');
    });

    it('resuelve colisiones de celda sin perder ninguna unidad', () => {
      const units = [
        makeUnit({ key: 'A', name: 'Unidad A', cellX: 4, cellY: 4 }),
        makeUnit({ key: 'B', name: 'Unidad B', cellX: 4, cellY: 4 }),
      ];
      const grid = buildHexBoardGrid(units);
      const placed = grid.flat().filter(Boolean);
      expect(placed).toHaveLength(2);
    });
  });

  describe('etiquetas y temas visuales TFT', () => {
    it('formatea colas y fases en español legible', () => {
      expect(formatTftQueueLabel(1090)).toBe('Normal TFT');
      expect(formatTftQueueLabel(1100)).toBe('Clasificatoria TFT');
      expect(formatTftQueueLabel(1130)).toBe('Hyper Roll');
      expect(formatTftQueueLabel(1160)).toBe('Double Up');
      expect(formatTftPhaseLabel('ReadyCheck')).toBe('Partida Encontrada');
      expect(formatTftPhaseLabel('InGame')).toBe('En Partida');
    });

    it('devuelve colores distintos por costo, tier y estilo de rasgo', () => {
      expect(getUnitCostTheme(5).label).toBe('5g');
      expect(getUnitCostTheme(4).label).toBe('4g');
      expect(getTftTierTheme('OP').bg).toContain('FF1E56');
      expect(getTraitStyleTheme(3).border).toContain('F5B700');
    });

    it('normaliza estrictamente los aumentos de TFT al rango S..B y formatea pickrate %', () => {
      expect(normalizeTftAugmentTier('OP')).toBe('S');
      expect(normalizeTftAugmentTier('S+')).toBe('S');
      expect(normalizeTftAugmentTier('S')).toBe('S');
      expect(normalizeTftAugmentTier('A')).toBe('A');
      expect(normalizeTftAugmentTier('B')).toBe('B');
      expect(normalizeTftAugmentTier('C')).toBe('B');
      expect(normalizeTftAugmentTier('D')).toBe('B');
      expect(normalizeTftAugmentTier(null)).toBe('B');

      expect(formatTftAugmentPickRate(14.24)).toBe('14.2%');
      expect(formatTftAugmentPickRate(0.118)).toBe('11.8%');
      expect(formatTftAugmentPickRate(0)).toBe('—');
    });
  });
});
