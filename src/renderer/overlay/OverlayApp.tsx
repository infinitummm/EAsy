import React, { useState, useEffect, useMemo } from 'react';
import type {
  OverlayState,
  DatosModoCampeon,
  AugmentInfo,
  RarityAugment,
  TierBadge,
  TipoModo,
} from '@shared/types';
import { getChampionById } from '@shared/champions';
import { formatTftAugmentPickRate, normalizeTftAugmentTier } from '@shared/tftMeta';
import { TftOverlayPanel } from './TftOverlayPanel';

const getApi = () => (typeof window !== 'undefined' ? (window.api || window.electronAPI) : undefined);

/**
 * Escudo de Tier minimalista y limpio idéntico a la referencia (estilo Blitz).
 */
function TierShield({ tier }: { tier: TierBadge }) {
  const fill = useMemo(() => {
    switch (tier) {
      case 'S+':
      case 'S':
        return '#eab308'; // Dorado limpio
      case 'A':
        return '#38bdf8'; // Azul celeste limpio
      case 'B':
        return '#22c55e'; // Verde limpio
      case 'C':
        return '#f97316'; // Naranja limpio
      case 'D':
        return '#94a3b8'; // Gris pizarra
      case 'F':
        return '#ef4444'; // Rojo limpio
      default:
        return '#94a3b8';
    }
  }, [tier]);

  return (
    <div className="relative w-[26px] h-[30px] flex items-center justify-center shrink-0">
      <svg
        viewBox="0 0 28 32"
        className="w-full h-full drop-shadow-[0_1px_2px_rgba(0,0,0,0.85)]"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
      >
        {/* Escudo plano con punta inferior */}
        <path
          d="M3 2H25C26.1 2 27 2.9 27 4V20.5C27 21.3 26.5 22.1 25.8 22.4L14.8 29.6C14.3 29.9 13.7 29.9 13.2 29.6L2.2 22.4C1.5 22.1 1 21.3 1 20.5V4C1 2.9 1.9 2 3 2Z"
          fill={fill}
        />
        {/* Chevron inferior oscuro estilo insignia */}
        <path
          d="M6.5 20.5L14 25.2L21.5 20.5"
          stroke="#111827"
          strokeWidth="2.2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
      <span
        className="absolute text-[13px] font-extrabold text-gray-950 leading-none select-none"
        style={{
          top: '38%',
          left: '50%',
          transform: 'translate(-50%, -50%)',
          fontFamily: 'system-ui, -apple-system, Segoe UI, Roboto, Helvetica, Arial, sans-serif',
        }}
      >
        {tier}
      </span>
    </div>
  );
}

/**
 * Insignia de rareza del aumento.
 */
function RarityTag({ rarity }: { rarity: RarityAugment }) {
  const info = {
    silver: { label: 'PLATA', color: 'text-slate-300 border-slate-500/60 bg-slate-800/60' },
    gold: { label: 'ORO', color: 'text-amber-300 border-amber-500/60 bg-amber-950/60' },
    prismatic: { label: 'PRISMA', color: 'text-fuchsia-300 border-fuchsia-500/60 bg-fuchsia-950/60' },
  }[rarity] || { label: 'MEJORA', color: 'text-cyan-300 border-cyan-500/60 bg-cyan-950/60' };

  return (
    <span
      className={`text-[8px] uppercase px-1 py-0.2 rounded border tracking-wider font-mono font-bold ${info.color}`}
    >
      {info.label}
    </span>
  );
}

export function OverlayApp() {
  const [state, setState] = useState<OverlayState>({
    visible: true,
    isBorderless: true,
    gameMode: 'aram_mayhem',
    championId: 0,
    championName: '',
    data: null,
    activeAugments: [],
  });

  const [cards, setCards] = useState<[AugmentInfo | null, AugmentInfo | null, AugmentInfo | null]>([
    null,
    null,
    null,
  ]);
  const [cardSlots, setCardSlots] = useState<any[]>([null, null, null]);
  const [bestCardIndex, setBestCardIndex] = useState<1 | 2 | 3 | null>(null);
  const [isScanning, setIsScanning] = useState<boolean>(false);
  const [scanStatus, setScanStatus] = useState<string>('Esperando cartas de aumento...');
  const [collapsed, setCollapsed] = useState<boolean>(false);

  const aplicarEstadoOverlay = (incoming: OverlayState & { mode?: string }) => {
    const resolvedMode = (incoming.gameMode || incoming.mode || '') as TipoModo;
    setState((prev) => ({
      ...prev,
      ...incoming,
      gameMode: resolvedMode || prev.gameMode,
      data: incoming.data || prev.data,
      championId: incoming.championId && incoming.championId > 0 ? incoming.championId : prev.championId,
      championName: incoming.championName || prev.championName,
    }));

    if (incoming.visible) {
      setCollapsed(false);
      if (incoming.cards && Array.isArray(incoming.cards) && incoming.cards.length === 3) {
        setCardSlots(incoming.cards);
        const c1 = incoming.cards[0]?.augment || null;
        const c2 = incoming.cards[1]?.augment || null;
        const c3 = incoming.cards[2]?.augment || null;
        setCards([c1, c2, c3]);
        setBestCardIndex((incoming.bestCardIndex as 1 | 2 | 3 | null) || null);
      } else {
        setCards([null, null, null]);
        setCardSlots([null, null, null]);
        setBestCardIndex(null);
      }
    } else {
      setCollapsed(true);
      setCards([null, null, null]);
      setCardSlots([null, null, null]);
      setBestCardIndex(null);
    }
  };

  // Escuchar estado inicial y cambios desde Tauri/Electron
  useEffect(() => {
    const api = getApi();
    if (api?.overlayGetState) {
      api.overlayGetState().then((s: OverlayState) => {
        if (s) {
          aplicarEstadoOverlay(s as OverlayState & { mode?: string });
        }
      });
    }

    if (api?.onOverlayStateChanged) {
      const unsub = api.onOverlayStateChanged((newState: OverlayState) => {
        aplicarEstadoOverlay(newState as OverlayState & { mode?: string });
      });
      return () => {
        unsub?.();
      };
    }
  }, []);

  // Escuchar evento directo de descarte al seleccionar un aumento en LoL
  useEffect(() => {
    const api = getApi();
    if (api?.on) {
      const unsub = api.on('overlay:dismiss', () => {
        setCollapsed(true);
        setCards([null, null, null]);
        setCardSlots([null, null, null]);
      });
      return () => {
        unsub?.();
      };
    }
  }, []);

  // Escuchar estado de telemetría de escaneo en vivo
  useEffect(() => {
    const api = getApi();
    if (api?.on) {
      const unsub = api.on('overlay:scan-status', (payload: any) => {
        if (payload?.status) {
          setScanStatus(payload.status);
        }
      });
      return () => {
        unsub?.();
      };
    }
  }, []);

  // Escuchar evento automático de inicio de elección de aumentos
  useEffect(() => {
    const api = getApi();
    if (api?.on) {
      const unsub = api.on('overlay:auto-trigger', (data: any) => {
        setCollapsed(false);
        setIsScanning(true);
        setScanStatus('Detectando cartas de aumento...');
        if (data?.championId > 0) {
          setState((prev) => ({
            ...prev,
            championId: data.championId,
            championName: data.championName || prev.championName,
            gameMode: data.gameMode || prev.gameMode,
          }));
        }
      });
      return () => {
        unsub?.();
      };
    }
  }, []);

  // Escuchar resultado del escaneo OCR de las 3 cartas en pantalla
  useEffect(() => {
    const api = getApi();
    if (api?.on) {
      const unsub = api.on('overlay:screen-augments', (payload: any) => {
        setIsScanning(false);
        if (payload?.cards && Array.isArray(payload.cards)) {
          setCardSlots(payload.cards);
          const c1 = payload.cards[0]?.augment || null;
          const c2 = payload.cards[1]?.augment || null;
          const c3 = payload.cards[2]?.augment || null;
          setCards([c1, c2, c3]);
          setBestCardIndex(payload.bestCardIndex || null);
        }
      });
      return () => {
        unsub?.();
      };
    }
  }, []);

  const activeChampionId = state.championId && state.championId > 0 ? state.championId : 0;
  const champion = useMemo(() => {
    return activeChampionId > 0 ? getChampionById(activeChampionId) : null;
  }, [activeChampionId]);

  // Cargar datos de mejoras si no están cargados o cambió el modo
  useEffect(() => {
    if (activeChampionId > 0 && state.gameMode !== 'tft') {
      const api = getApi();
      const modoConsulta: TipoModo =
        state.gameMode === 'arena' || state.gameMode === 'aram_mayhem'
          ? state.gameMode
          : 'aram_mayhem';

      if (!state.data || state.data.championId !== activeChampionId || state.data.mode !== modoConsulta) {
        api?.getChampionAugments?.({
          championId: activeChampionId,
          mode: modoConsulta,
        })
          .then((data: DatosModoCampeon) => {
            if (data && data.augments) {
              setState((prev) => ({ ...prev, data }));
            }
          })
          .catch(() => {});
      }
    }
  }, [activeChampionId, state.gameMode, state.data]);

  const topChampionAugments = useMemo(() => {
    const augs = state.data?.augments || [];
    const tierOrder: Record<string, number> = { 'S+': 6, S: 5, A: 4, B: 3, C: 2, D: 1 };
    return [...augs]
      .sort((a, b) => {
        const aHasStats = typeof a.winRate === 'number' && a.winRate > 0 ? 1 : 0;
        const bHasStats = typeof b.winRate === 'number' && b.winRate > 0 ? 1 : 0;
        if (aHasStats !== bHasStats) return bHasStats - aHasStats;
        const ta = tierOrder[a.tier || 'C'] || 0;
        const tb = tierOrder[b.tier || 'C'] || 0;
        if (ta !== tb) return tb - ta;
        return (b.winRate || 0) - (a.winRate || 0);
      })
      .slice(0, 6);
  }, [state.data]);

  // Cartas reales leídas por OCR (NUNCA inventar 3 cartas si OCR no está en pantalla)
  const displayCards = cards;
  const cantidadCartasReconocidas = displayCards.filter((c) => c !== null).length;

  // Modo Teamfight Tactics:
  // 1) Cuando aparecen las 3 cartas de aumentos -> badges click-through S..B + Pickrate % encima de cada carta
  // 2) En el resto de la partida -> panel acoplado compacto de composiciones meta
  if (state.gameMode === 'tft' && state.visible) {
    if (state.tftAugmentActive && cantidadCartasReconocidas >= 2) {
      const tftCardPositions = [
        { left: '30.8%', top: '23.0%', index: 1 as const },
        { left: '50.0%', top: '23.0%', index: 2 as const },
        { left: '69.2%', top: '23.0%', index: 3 as const },
      ];

      return (
        <div
          className="w-screen h-screen relative pointer-events-none select-none overflow-hidden bg-transparent"
          style={{ background: 'transparent', backgroundColor: 'transparent' }}
        >
          {tftCardPositions.map((pos, i) => {
            const card = displayCards[i];
            if (!card) return null;

            const slotData = cardSlots[i];
            const leftPct = slotData?.posXPct ? `${slotData.posXPct}%` : pos.left;
            const topPct = slotData?.posYPct ? `${slotData.posYPct}%` : pos.top;
            const displayName = card.nameEsMx || card.nameEs || card.name;
            const tftTier = normalizeTftAugmentTier(card.tier);
            const pickRateText = formatTftAugmentPickRate(card.pickRate);
            const isBest = bestCardIndex === pos.index;

            return (
              <div
                key={pos.index}
                style={{
                  position: 'absolute',
                  left: leftPct,
                  top: topPct,
                  transform: 'translate(-50%, -50%)',
                }}
                className="pointer-events-none flex flex-col items-center gap-1 z-40 select-none"
              >
                {isBest && (
                  <div
                    className="px-2.5 py-0.5 bg-[#00E5FF] text-[#030814] text-[10px] font-black tracking-widest uppercase border border-white/90 shadow-[0_0_12px_rgba(0,229,255,0.85)]"
                    style={{ clipPath: 'polygon(6px 0, 100% 0, calc(100% - 6px) 100%, 0 100%)' }}
                  >
                    ★ MEJOR OPCIÓN TFT
                  </div>
                )}

                <div
                  className={`flex items-center gap-2.5 px-3 py-1.5 rounded border ${
                    isBest
                      ? 'bg-[#041028]/96 border-[#00E5FF] shadow-[0_0_16px_rgba(0,229,255,0.45)]'
                      : 'bg-[#041028]/94 border-[#1D4E9E]/90 shadow-[0_2px_10px_rgba(0,0,0,0.85)]'
                  }`}
                >
                  <TierShield tier={tftTier} />
                  <div className="flex flex-col">
                    <div className="flex items-center gap-2">
                      <span className="text-[15px] font-black text-white leading-none">
                        Tier {tftTier}
                      </span>
                      <span className="text-[11px] font-extrabold text-[#00E5FF] leading-none font-mono">
                        Pick {pickRateText}
                      </span>
                    </div>
                    <span
                      className="text-[11px] font-semibold text-slate-100 tracking-wide truncate max-w-[175px] mt-0.5"
                      title={displayName}
                    >
                      {displayName}
                    </span>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      );
    }

    return (
      <TftOverlayPanel
        collapsed={Boolean(state.tftCollapsed)}
        clickThrough={Boolean(state.tftClickThrough)}
        dockSide={state.tftDockSide || 'left'}
        pinnedDeckId={state.tftPinnedDeckId || null}
      />
    );
  }

  // Si está oculto o colapsado, no renderizar nada
  if (!state.visible || collapsed) {
    return null;
  }

  // Posiciones calibradas en el borde superior de cada carta (sobre el canvas puro del juego sin tapar texto ni reroll)
  const cardPositions = [
    { left: '30.8%', top: '23.0%', index: 1 as const },
    { left: '50.0%', top: '23.0%', index: 2 as const },
    { left: '69.2%', top: '23.0%', index: 3 as const },
  ];

  const champDisplayName = champion?.name || state.championName || 'Campeón';
  const modeBadgeLabel = state.gameMode === 'arena' ? 'ARENA 2v2' : 'ARAM CAOS';

  return (
    <div
      className="w-screen h-screen relative pointer-events-none select-none overflow-hidden bg-transparent"
      style={{ background: 'transparent', backgroundColor: 'transparent' }}
    >
      {/* MODO ESCANEO ACTIVO: 3 INSIGNIAS SOBRE LAS CARTAS EN JUEGO */}
      {cantidadCartasReconocidas >= 2 &&
        cardPositions.map((pos, i) => {
          const card = displayCards[i];
          if (!card) {
            return null;
          }
          const slotData = cardSlots[i];
          const leftPct = slotData?.posXPct ? `${slotData.posXPct}%` : pos.left;
          const topPct = slotData?.posYPct ? `${slotData.posYPct}%` : pos.top;
          const displayName = card.nameEsMx || card.nameEs || card.name;
          const isBest = bestCardIndex === pos.index;

          return (
            <div
              key={pos.index}
              style={{
                position: 'absolute',
                left: leftPct,
                top: topPct,
                transform: 'translate(-50%, -50%)',
              }}
              className="pointer-events-none flex flex-col items-center gap-1 z-40 select-none"
            >
              {isBest && (
                <div
                  className="px-2.5 py-0.5 bg-[#00E5FF] text-[#030814] text-[10px] font-black tracking-widest uppercase border border-white/90 shadow-[0_0_12px_rgba(0,229,255,0.85)]"
                  style={{ clipPath: 'polygon(6px 0, 100% 0, calc(100% - 6px) 100%, 0 100%)' }}
                >
                  ★ MEJOR OPCIÓN ({champDisplayName})
                </div>
              )}

              <div
                className={`flex items-center gap-2 px-3 py-1.5 rounded border ${
                  isBest
                    ? 'bg-[#041028]/95 border-[#00E5FF] shadow-[0_0_16px_rgba(0,229,255,0.45)]'
                    : 'bg-[#041028]/92 border-[#1D4E9E]/90 shadow-[0_2px_10px_rgba(0,0,0,0.85)]'
                }`}
              >
                <TierShield tier={(card.tier || 'B') as TierBadge} />
                <div className="flex flex-col">
                  <div className="flex items-center gap-1.5">
                    <span className="text-[15px] font-black text-white leading-none">
                      Tier {card.tier || 'B'}
                    </span>
                    {typeof card.winRate === 'number' && card.winRate > 0 && card.winRate <= 100 && (
                      <span className="text-[11px] font-extrabold text-[#00E5FF] leading-none">
                        Score {card.winRate.toFixed(1)}
                      </span>
                    )}
                  </div>
                  <span
                    className="text-[11px] font-semibold text-slate-100 tracking-wide truncate max-w-[165px]"
                    title={displayName}
                  >
                    {displayName}
                  </span>
                </div>
                {card.rarity && <RarityTag rarity={card.rarity} />}
              </div>
            </div>
          );
        })}

      {/* MINI-HUD COMPACTO P3R (visible con Ctrl+Shift+O cuando aún no aparecen las 3 cartas en pantalla) */}
      {cantidadCartasReconocidas < 2 && (
        <div
          className="pointer-events-none absolute top-4 right-4 w-[340px] bg-[#041028]/95 border-l-4 border-[#FF1E56] border-t border-r border-b border-[#194A94] shadow-[0_8px_28px_rgba(0,0,0,0.9)] text-white p-3 z-50"
        >
          <div className="flex items-center justify-between border-b border-[#184282]/80 pb-2 mb-2">
            <div>
              <div className="text-[9px] font-black tracking-[0.2em] text-[#00E5FF] uppercase">
                EAsy HUD • {modeBadgeLabel}
              </div>
              <div className="text-sm font-extrabold tracking-tight text-white">
                Top Aumentos — {champDisplayName}
              </div>
            </div>
            <span className="px-2 py-0.5 text-[10px] font-bold bg-[#0B1E42] border border-[#2459A8] text-[#00E5FF]">
              Ctrl+Shift+O
            </span>
          </div>

          {topChampionAugments.length > 0 ? (
            <div className="space-y-1.5 max-h-[260px] overflow-y-auto pr-0.5">
              {topChampionAugments.map((aug, idx) => (
                <div
                  key={aug.id || idx}
                  className="flex items-center justify-between px-2 py-1.5 bg-[#071633]/85 border border-[#143770]/70"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <TierShield tier={(aug.tier || 'B') as TierBadge} />
                    <div className="min-w-0">
                      <div className="text-xs font-bold text-white truncate">
                        {aug.nameEsMx || aug.nameEs || aug.name}
                      </div>
                      <div className="flex items-center gap-1.5 mt-0.5">
                        {aug.rarity && <RarityTag rarity={aug.rarity} />}
                        {typeof aug.winRate === 'number' && aug.winRate > 0 && aug.winRate <= 100 ? (
                          <span className="text-[10px] font-bold text-[#00E5FF]">
                            Score OP.GG: {aug.winRate.toFixed(1)}
                          </span>
                        ) : (
                          <span className="text-[10px] text-slate-400">Catálogo meta</span>
                        )}
                      </div>
                    </div>
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <div className="text-xs text-slate-300 py-2">
              {isScanning ? scanStatus : 'Esperando selección de aumentos en pantalla...'}
            </div>
          )}

          <div className="mt-2 pt-1.5 border-t border-[#184282]/60 flex items-center justify-between text-[10px] text-slate-400">
            <span>Ctrl+Shift+O para mostrar/ocultar</span>
            <span className="text-[#00E5FF] font-semibold">Auto-OCR activo</span>
          </div>
        </div>
      )}
    </div>
  );
}
