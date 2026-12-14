/**
 * src/shared/tftMeta.ts
 * Utilidades puras y deterministas para filtrado de composiciones TFT,
 * tablero hexagonal 7x4 (frontline arriba, backline abajo), colores de rareza/costo
 * y visibilidad contextual de la pestaña TFT.
 */

import type {
  AppSettings,
  TftClientPhase,
  TftClientState,
  TftDeckUnit,
  TftMetaDeck,
} from './types';

export const DEFAULT_TFT_CLIENT_STATE: TftClientState = {
  detected: false,
  source: 'none',
  phase: 'Offline',
  queueId: null,
  autoAcceptEnabled: true,
  lastAction: 'Esperando cliente de TFT',
  lastActionTimestamp: null,
  overlayVisible: false,
  overlayCollapsed: false,
  overlayClickThrough: false,
  pinnedDeckId: null,
};

export const TFT_TIER_WEIGHT: Record<string, number> = {
  OP: 5,
  S: 4,
  A: 3,
  B: 2,
  C: 1,
};

function normalizeSearch(value: string): string {
  return value
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .trim();
}

/**
 * Determina si la pestaña contextual de TFT debe mostrarse en la barra lateral.
 * Se mantiene oculta mientras no se detecte el cliente TFT (salvo modo vista previa manual).
 */
export function shouldShowTftTab(
  tftState: Pick<TftClientState, 'detected'> | null | undefined,
  settings: Pick<AppSettings, 'tftPreviewMode'> | null | undefined
): boolean {
  return Boolean(tftState?.detected || settings?.tftPreviewMode);
}

/**
 * Filtra y ordena composiciones TFT por tier y texto (nombre de compo, campeón, rasgo o estilo).
 */
export function filterTftDecks(
  decks: TftMetaDeck[],
  options: { tier?: string; query?: string } = {}
): TftMetaDeck[] {
  const tierFilter = (options.tier || 'ALL').toUpperCase();
  const q = normalizeSearch(options.query || '');

  return [...decks]
    .filter((deck) => {
      if (tierFilter !== 'ALL' && deck.tier.toUpperCase() !== tierFilter) {
        return false;
      }
      if (!q) return true;

      if (normalizeSearch(deck.name).includes(q)) return true;
      if (normalizeSearch(deck.playstyle).includes(q)) return true;
      if (deck.units.some((u) => normalizeSearch(u.name).includes(q))) return true;
      if (deck.traits.some((t) => t.style > 0 && normalizeSearch(t.name).includes(q))) return true;
      return false;
    })
    .sort((a, b) => {
      const wa = TFT_TIER_WEIGHT[a.tier.toUpperCase()] ?? 0;
      const wb = TFT_TIER_WEIGHT[b.tier.toUpperCase()] ?? 0;
      if (wa !== wb) return wb - wa;
      if (b.opScore !== a.opScore) return b.opScore - a.opScore;
      return a.avgPlacement - b.avgPlacement;
    });
}

/**
 * Construye una matriz 4 filas x 7 columnas del tablero de TFT.
 * En OP.GG/Riot: cellX es 1..7 (izq->der), cellY=4 es primera línea (arriba), cellY=1 es retaguardia (abajo).
 */
export function buildHexBoardGrid(units: TftDeckUnit[]): Array<Array<TftDeckUnit | null>> {
  const grid: Array<Array<TftDeckUnit | null>> = Array.from({ length: 4 }, () =>
    Array.from({ length: 7 }, () => null)
  );

  for (const unit of units) {
    const col = Math.max(0, Math.min(6, Math.round((unit.cellX || 1) - 1)));
    const row = Math.max(0, Math.min(3, 4 - Math.round(unit.cellY || 1)));

    if (!grid[row][col]) {
      grid[row][col] = unit;
    } else {
      // Si hay colisión de celda, ubicar en el hueco más cercano de la misma fila o tablero
      let placed = false;
      for (let c = 0; c < 7; c++) {
        if (!grid[row][c]) {
          grid[row][c] = unit;
          placed = true;
          break;
        }
      }
      if (!placed) {
        for (let r = 0; r < 4 && !placed; r++) {
          for (let c = 0; c < 7; c++) {
            if (!grid[r][c]) {
              grid[r][c] = unit;
              placed = true;
              break;
            }
          }
        }
      }
    }
  }

  return grid;
}

export function getUnitCostTheme(cost: number): {
  border: string;
  badgeBg: string;
  text: string;
  label: string;
} {
  switch (cost) {
    case 5:
    case 6:
    case 7:
      return {
        border: 'border-[#F5B700]',
        badgeBg: 'bg-[#F5B700] text-[#030B1C]',
        text: 'text-[#FFE277]',
        label: `${cost}g`,
      };
    case 4:
      return {
        border: 'border-[#D946EF]',
        badgeBg: 'bg-[#D946EF] text-white',
        text: 'text-[#F0ABFC]',
        label: '4g',
      };
    case 3:
      return {
        border: 'border-[#1CE8FF]',
        badgeBg: 'bg-[#0284C7] text-white',
        text: 'text-[#7DD3FC]',
        label: '3g',
      };
    case 2:
      return {
        border: 'border-[#10B981]',
        badgeBg: 'bg-[#059669] text-white',
        text: 'text-[#6EE7B7]',
        label: '2g',
      };
    default:
      return {
        border: 'border-[#64748B]',
        badgeBg: 'bg-[#475569] text-white',
        text: 'text-[#CBD5E1]',
        label: '1g',
      };
  }
}

export function getTftTierTheme(tier: string): {
  bg: string;
  text: string;
  border: string;
} {
  switch (tier.toUpperCase()) {
    case 'OP':
      return {
        bg: 'bg-[#FF1E56]',
        text: 'text-white',
        border: 'border-[#FF6B93]',
      };
    case 'S':
      return {
        bg: 'bg-[#F5B700]',
        text: 'text-[#031233]',
        border: 'border-[#FFE277]',
      };
    case 'A':
      return {
        bg: 'bg-[#1CE8FF]',
        text: 'text-[#031233]',
        border: 'border-[#9CF4FF]',
      };
    case 'B':
      return {
        bg: 'bg-[#00F0A8]',
        text: 'text-[#031233]',
        border: 'border-[#7CFFD4]',
      };
    default:
      return {
        bg: 'bg-[#334155]',
        text: 'text-slate-100',
        border: 'border-slate-500',
      };
  }
}

export function getTraitStyleTheme(style: number): {
  bg: string;
  border: string;
  text: string;
} {
  if (style >= 4) {
    return {
      bg: 'bg-[#3B1259]',
      border: 'border-[#F0ABFC]',
      text: 'text-[#FDF4FF]',
    };
  }
  if (style === 3) {
    return {
      bg: 'bg-[#3A2904]',
      border: 'border-[#F5B700]',
      text: 'text-[#FFE277]',
    };
  }
  if (style === 2) {
    return {
      bg: 'bg-[#172947]',
      border: 'border-[#CBD5E1]',
      text: 'text-[#F1F5F9]',
    };
  }
  if (style === 1) {
    return {
      bg: 'bg-[#2C180A]',
      border: 'border-[#C2783B]',
      text: 'text-[#F6C296]',
    };
  }
  return {
    bg: 'bg-[#071633]',
    border: 'border-[#1C3D7A]',
    text: 'text-[#7DA8D6]',
  };
}

export function formatTftQueueLabel(queueId?: number | null): string {
  switch (queueId) {
    case 1090:
      return 'Normal TFT';
    case 1100:
      return 'Clasificatoria TFT';
    case 1130:
      return 'Hyper Roll';
    case 1160:
      return 'Double Up';
    case 1210:
    case 1220:
      return 'Evento TFT';
    case 6100:
      return 'TFT Modo Especial';
    default:
      return 'Teamfight Tactics';
  }
}

export function formatTftPhaseLabel(phase: TftClientPhase | string | undefined): string {
  switch (phase) {
    case 'Lobby':
      return 'En Sala';
    case 'ReadyCheck':
      return 'Partida Encontrada';
    case 'InGame':
      return 'En Partida';
    default:
      return 'Desconectado';
  }
}

/**
 * Normaliza estrictamente cualquier tier de aumento TFT al rango solicitado S..B.
 */
export function normalizeTftAugmentTier(tier?: string | null): 'S' | 'A' | 'B' {
  const norm = (tier || '').trim().toUpperCase();
  if (norm === 'OP' || norm === 'S+' || norm === 'S') return 'S';
  if (norm === 'A') return 'A';
  return 'B';
}

/**
 * Formatea el porcentaje de pickrate de un aumento TFT con 1 decimal limpio.
 */
export function formatTftAugmentPickRate(pickRate?: number | null): string {
  if (typeof pickRate !== 'number' || !Number.isFinite(pickRate) || pickRate <= 0) {
    return '—';
  }
  const normalized = pickRate <= 1 ? pickRate * 100 : pickRate;
  return `${normalized.toFixed(1)}%`;
}
