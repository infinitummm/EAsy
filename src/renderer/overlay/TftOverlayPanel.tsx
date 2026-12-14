import React, { useState, useEffect, useMemo, useCallback } from 'react';
import {
  Search,
  Copy,
  Check,
  ChevronLeft,
  Minimize2,
  Maximize2,
  X,
  RefreshCw,
  Pin,
  Ghost,
  PanelLeft,
  PanelRight,
} from 'lucide-react';
import type { TftMetaDeck, TftMetaResponse } from '../../shared/types';
import {
  filterTftDecks,
  getTftTierTheme,
  getTraitStyleTheme,
  getUnitCostTheme,
} from '../../shared/tftMeta';
import { TftHexBoard } from '../components/TftHexBoard';

interface TftOverlayPanelProps {
  collapsed: boolean;
  clickThrough: boolean;
  dockSide: 'left' | 'right';
  pinnedDeckId: string | null;
}

const getApi = () =>
  typeof window !== 'undefined' ? window.api || window.electronAPI : undefined;

export const TftOverlayPanel: React.FC<TftOverlayPanelProps> = ({
  collapsed,
  clickThrough,
  dockSide,
  pinnedDeckId,
}) => {
  const [meta, setMeta] = useState<TftMetaResponse | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [tierFilter, setTierFilter] = useState<string>('ALL');
  const [query, setQuery] = useState<string>('');
  const [activeDeckId, setActiveDeckId] = useState<string | null>(pinnedDeckId);
  const [stage, setStage] = useState<'final' | 'middle' | 'early'>('final');
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const loadMeta = useCallback(async (force = false) => {
    setLoading(true);
    try {
      const api = getApi();
      const res = await api?.getTftMetaComps?.(force);
      if (res && Array.isArray(res.decks)) {
        setMeta(res);
      }
    } catch {
      // Silencioso en overlay
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadMeta(false);
  }, [loadMeta]);

  useEffect(() => {
    if (pinnedDeckId) {
      setActiveDeckId(pinnedDeckId);
      setStage('final');
    }
  }, [pinnedDeckId]);

  const filteredDecks = useMemo(
    () => filterTftDecks(meta?.decks || [], { tier: tierFilter, query }),
    [meta, tierFilter, query]
  );

  const activeDeck = useMemo(() => {
    if (!activeDeckId || !meta?.decks?.length) return null;
    return meta.decks.find((d) => d.id === activeDeckId) || null;
  }, [activeDeckId, meta]);

  const pinnedDeck = useMemo(() => {
    if (!pinnedDeckId || !meta?.decks?.length) return null;
    return meta.decks.find((d) => d.id === pinnedDeckId) || null;
  }, [pinnedDeckId, meta]);

  const handleCopy = async (deck: TftMetaDeck, e?: React.MouseEvent) => {
    e?.stopPropagation();
    if (!deck.teamCode) return;
    try {
      await navigator.clipboard.writeText(deck.teamCode);
      setCopiedId(deck.id);
      setTimeout(() => setCopiedId((prev) => (prev === deck.id ? null : prev)), 2000);
    } catch {
      // Ignorar error de portapapeles
    }
  };

  const handleSetCollapsed = (nextCollapsed: boolean) => {
    getApi()?.setTftOverlayLayout?.({ collapsed: nextCollapsed });
  };

  const handleToggleGhost = () => {
    getApi()?.setTftOverlayLayout?.({ clickThrough: !clickThrough });
  };

  const handleToggleDockSide = () => {
    getApi()?.setTftOverlayLayout?.({ dockSide: dockSide === 'left' ? 'right' : 'left' });
  };

  const handleClose = () => {
    getApi()?.setTftOverlayVisible?.(false);
  };

  const handleTogglePin = (deck: TftMetaDeck) => {
    const nextPin = pinnedDeckId === deck.id ? null : deck.id;
    getApi()?.setTftPinnedDeck?.(nextPin);
  };

  // 1. Píldora Compacta Colapsada (268 x 46 px, cero obstrucción del tablero)
  if (collapsed) {
    return (
      <div
        className={`w-screen h-screen bg-[#041028]/95 border-l-4 border-[#1CE8FF] border-t border-r border-b border-[#1C54C7] text-white flex items-center justify-between px-2.5 select-none overflow-hidden ${
          clickThrough ? 'pointer-events-none opacity-80' : 'pointer-events-auto'
        }`}
      >
        <button
          type="button"
          onClick={() => handleSetCollapsed(false)}
          className="flex items-center gap-2 min-w-0 flex-1 text-left cursor-pointer"
          title="Expandir composiciones TFT"
        >
          <span className="px-1.5 py-0.5 text-[9px] font-black bg-[#1CE8FF] text-[#031233] uppercase shrink-0">
            TFT {meta ? `S${meta.setNumber}` : 'LIVE'}
          </span>
          <span className="text-[11px] font-extrabold text-white truncate">
            {pinnedDeck ? pinnedDeck.name : 'Top Compos Meta'}
          </span>
        </button>

        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => handleSetCollapsed(false)}
            className="p-1 text-[#1CE8FF] hover:bg-[#0B2354] cursor-pointer"
            title="Expandir"
          >
            <Maximize2 className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={handleClose}
            className="p-1 text-slate-300 hover:text-[#FF1E56] cursor-pointer"
            title="Ocultar (Ctrl+Shift+T)"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    );
  }

  const stageUnits =
    activeDeck && stage === 'early' && activeDeck.early?.units?.length
      ? activeDeck.early.units
      : activeDeck && stage === 'middle' && activeDeck.middle?.units?.length
        ? activeDeck.middle.units
        : activeDeck?.units || [];

  // 2. Panel Acoplado Expandido (392 x ~600 px, ultraligero, cero blur)
  return (
    <div
      className={`w-screen h-screen flex flex-col bg-[#041028]/96 border-l-4 border-[#FF1E56] border-t border-r border-b border-[#1C54C7] text-white select-none overflow-hidden ${
        clickThrough ? 'pointer-events-none opacity-85' : 'pointer-events-auto'
      }`}
    >
      {/* Cabecera P3R */}
      <div className="px-3 py-2 bg-[#030C22] border-b border-[#1C54C7]/90 flex items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-2 min-w-0">
          <span className="w-2 h-2 bg-[#1CE8FF] transform rotate-45 shrink-0" />
          <div className="min-w-0">
            <div className="text-[10px] font-black tracking-widest uppercase text-[#1CE8FF] leading-none">
              EAsy TFT {meta ? `• SET ${meta.setNumber}` : ''}
            </div>
            <div className="text-[11px] font-mono text-[#92B8E6] leading-tight truncate">
              {meta ? `Parche ${meta.patch} • Meta OP.GG` : 'Cargando meta...'}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={handleToggleDockSide}
            className="p-1 bg-[#071940] hover:bg-[#0D2B6B] border border-[#1C54C7]/70 text-[#92B8E6] hover:text-white cursor-pointer"
            title={dockSide === 'left' ? 'Mover a la derecha' : 'Mover a la izquierda'}
          >
            {dockSide === 'left' ? (
              <PanelRight className="w-3.5 h-3.5" />
            ) : (
              <PanelLeft className="w-3.5 h-3.5" />
            )}
          </button>
          <button
            type="button"
            onClick={handleToggleGhost}
            className={`p-1 border cursor-pointer ${
              clickThrough
                ? 'bg-[#FF1E56] border-[#FF6B93] text-white'
                : 'bg-[#071940] hover:bg-[#0D2B6B] border-[#1C54C7]/70 text-[#92B8E6] hover:text-[#1CE8FF]'
            }`}
            title="Modo Fantasma (deja pasar clics al juego; usa Ctrl+Shift+T para alternar)"
          >
            <Ghost className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => handleSetCollapsed(true)}
            className="p-1 bg-[#071940] hover:bg-[#0D2B6B] border border-[#1C54C7]/70 text-[#92B8E6] hover:text-white cursor-pointer"
            title="Minimizar a barra compacta"
          >
            <Minimize2 className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={handleClose}
            className="p-1 bg-[#071940] hover:bg-[#3A0B1C] border border-[#1C54C7]/70 text-[#92B8E6] hover:text-[#FF4D79] cursor-pointer"
            title="Ocultar overlay (Ctrl+Shift+T)"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Cuerpo Principal */}
      {activeDeck ? (
        <div className="flex-1 overflow-y-auto p-2.5 space-y-2.5">
          {/* Barra Volver + Copiar Team Code */}
          <div className="flex items-center justify-between gap-1.5">
            <button
              type="button"
              onClick={() => setActiveDeckId(null)}
              className="inline-flex items-center gap-1 px-2 py-1 text-[10px] font-black uppercase bg-[#071940] hover:bg-[#0E2E70] border border-[#1C54C7] text-[#C6F8FF] cursor-pointer"
            >
              <ChevronLeft className="w-3.5 h-3.5" />
              <span>Compos</span>
            </button>

            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => handleTogglePin(activeDeck)}
                className={`p-1.5 border cursor-pointer ${
                  pinnedDeckId === activeDeck.id
                    ? 'bg-[#FF1E56] border-[#FF6B93] text-white'
                    : 'bg-[#071940] border-[#1C54C7] text-[#92B8E6] hover:text-white'
                }`}
                title={pinnedDeckId === activeDeck.id ? 'Desfijar compo' : 'Fijar esta compo'}
              >
                <Pin className="w-3.5 h-3.5" />
              </button>
              <button
                type="button"
                onClick={(e) => handleCopy(activeDeck, e)}
                disabled={!activeDeck.teamCode}
                className="inline-flex items-center gap-1 px-2.5 py-1 text-[10px] font-black uppercase bg-[#1CE8FF] hover:bg-white text-[#031233] cursor-pointer disabled:opacity-40"
              >
                {copiedId === activeDeck.id ? (
                  <>
                    <Check className="w-3.5 h-3.5" />
                    <span>¡Copiado!</span>
                  </>
                ) : (
                  <>
                    <Copy className="w-3.5 h-3.5" />
                    <span>Team Code</span>
                  </>
                )}
              </button>
            </div>
          </div>

          {/* Título + Stats */}
          <div className="bg-[#061638] border border-[#1C54C7] p-2">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 min-w-0">
                <span
                  className={`px-1.5 py-0.5 text-[10px] font-black uppercase border ${
                    getTftTierTheme(activeDeck.tier).bg
                  } ${getTftTierTheme(activeDeck.tier).text} ${
                    getTftTierTheme(activeDeck.tier).border
                  }`}
                >
                  {activeDeck.tier}
                </span>
                <span className="text-xs font-black uppercase text-white truncate">
                  {activeDeck.name}
                </span>
              </div>
              <span className="text-[10px] font-mono font-bold text-[#FFE277] shrink-0">
                {activeDeck.playstyle}
              </span>
            </div>

            <div className="grid grid-cols-3 gap-1.5 mt-2 text-center font-mono">
              <div className="bg-[#030C22] py-1 border border-[#13326E]">
                <div className="text-[8px] text-[#7DA8D6]">PROM</div>
                <div className="text-[11px] font-black text-[#FFE277]">
                  #{activeDeck.avgPlacement.toFixed(2)}
                </div>
              </div>
              <div className="bg-[#030C22] py-1 border border-[#13326E]">
                <div className="text-[8px] text-[#7DA8D6]">TOP 4</div>
                <div className="text-[11px] font-black text-[#00F0A8]">
                  {activeDeck.top4Rate.toFixed(1)}%
                </div>
              </div>
              <div className="bg-[#030C22] py-1 border border-[#13326E]">
                <div className="text-[8px] text-[#7DA8D6]">WIN</div>
                <div className="text-[11px] font-black text-[#1CE8FF]">
                  {activeDeck.winRate.toFixed(1)}%
                </div>
              </div>
            </div>
          </div>

          {/* Rasgos activos */}
          <div className="flex flex-wrap gap-1">
            {activeDeck.traits
              .filter((t) => t.style > 0)
              .slice(0, 6)
              .map((t) => {
                const st = getTraitStyleTheme(t.style);
                return (
                  <span
                    key={t.key}
                    className={`px-1.5 py-0.5 text-[9px] font-mono font-bold border ${st.bg} ${st.border} ${st.text}`}
                  >
                    {t.numUnits} {t.name}
                  </span>
                );
              })}
          </div>

          {/* Selector Final / Mid / Early + Tablero 7x4 */}
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setStage('final')}
              className={`flex-1 py-1 text-[10px] font-black uppercase border cursor-pointer ${
                stage === 'final'
                  ? 'bg-[#1CE8FF] text-[#031233] border-[#1CE8FF]'
                  : 'bg-[#030C22] text-[#92B8E6] border-[#1C54C7]'
              }`}
            >
              Final
            </button>
            {activeDeck.middle && (
              <button
                type="button"
                onClick={() => setStage('middle')}
                className={`flex-1 py-1 text-[10px] font-black uppercase border cursor-pointer ${
                  stage === 'middle'
                    ? 'bg-[#1CE8FF] text-[#031233] border-[#1CE8FF]'
                    : 'bg-[#030C22] text-[#92B8E6] border-[#1C54C7]'
                }`}
              >
                Mid Nv.{activeDeck.middle.level}
              </button>
            )}
            {activeDeck.early && (
              <button
                type="button"
                onClick={() => setStage('early')}
                className={`flex-1 py-1 text-[10px] font-black uppercase border cursor-pointer ${
                  stage === 'early'
                    ? 'bg-[#1CE8FF] text-[#031233] border-[#1CE8FF]'
                    : 'bg-[#030C22] text-[#92B8E6] border-[#1C54C7]'
                }`}
              >
                Early Nv.{activeDeck.early.level}
              </button>
            )}
          </div>

          <TftHexBoard units={stageUnits} compact />

          {/* Carries & Recetas BIS */}
          <div className="space-y-1.5">
            <div className="text-[9px] font-black uppercase tracking-widest text-[#1CE8FF]">
              OBJETOS CLAVE (BIS)
            </div>
            {activeDeck.units
              .filter((u) => u.items.length > 0)
              .slice(0, 3)
              .map((u) => {
                const costTheme = getUnitCostTheme(u.cost);
                return (
                  <div
                    key={u.key}
                    className="bg-[#030C22] border border-[#1C54C7]/70 p-2 space-y-1"
                  >
                    <div className="flex items-center gap-1.5">
                      <img
                        src={u.iconUrl}
                        alt={u.name}
                        className={`w-5 h-5 border ${costTheme.border}`}
                      />
                      <span className="text-[11px] font-black text-white">{u.name}</span>
                      <span className="text-[9px] font-mono text-[#7DA8D6]">({costTheme.label})</span>
                    </div>
                    <div className="space-y-0.5">
                      {u.items.map((it, idx) => (
                        <div
                          key={`${it.key}-${idx}`}
                          className="flex items-center justify-between gap-1.5 text-[10px] bg-[#061638] px-1.5 py-0.5"
                        >
                          <div className="flex items-center gap-1.5 min-w-0">
                            <img src={it.iconUrl} alt={it.name} className="w-4 h-4 shrink-0" />
                            <span className="font-bold text-white truncate">{it.name}</span>
                          </div>
                          {it.composition.length > 0 && (
                            <span className="text-[9px] font-mono text-[#92B8E6] truncate">
                              {it.composition.join(' + ')}
                            </span>
                          )}
                        </div>
                      ))}
                    </div>
                  </div>
                );
              })}
          </div>
        </div>
      ) : (
        <div className="flex-1 flex flex-col min-h-0">
          {/* Búsqueda y filtros compactos */}
          <div className="p-2 border-b border-[#1C54C7]/60 space-y-1.5 shrink-0">
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-[#7DA8D6] absolute left-2 top-2" />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Buscar campeón, compo o rasgo..."
                className="w-full bg-[#030C22] border border-[#1C54C7] focus:border-[#1CE8FF] pl-7 pr-2 py-1 text-[11px] text-white focus:outline-none font-mono"
              />
            </div>
            <div className="flex items-center gap-1">
              {['ALL', 'OP', 'S', 'A'].map((t) => (
                <button
                  key={t}
                  type="button"
                  onClick={() => setTierFilter(t)}
                  className={`flex-1 py-0.5 text-[10px] font-black uppercase border cursor-pointer ${
                    tierFilter === t
                      ? 'bg-white text-[#072B7A] border-white'
                      : 'bg-[#030C22] text-[#92B8E6] border-[#1C54C7]'
                  }`}
                >
                  {t === 'ALL' ? 'TODAS' : t}
                </button>
              ))}
            </div>
          </div>

          {/* Lista compacta de Top Compos */}
          <div className="flex-1 overflow-y-auto p-2 space-y-1.5">
            {loading && !meta ? (
              <div className="text-center py-8 text-[11px] font-mono text-[#1CE8FF]">
                Cargando compos meta...
              </div>
            ) : filteredDecks.length === 0 ? (
              <div className="text-center py-8 text-[11px] font-mono text-[#92B8E6]">
                Sin composiciones para este filtro.
              </div>
            ) : (
              filteredDecks.map((deck) => {
                const tierTheme = getTftTierTheme(deck.tier);
                return (
                  <div
                    key={deck.id}
                    onClick={() => {
                      setActiveDeckId(deck.id);
                      setStage('final');
                    }}
                    className="bg-[#061638] hover:bg-[#0A2254] border border-[#1C54C7]/80 hover:border-[#1CE8FF] p-2 cursor-pointer transition-colors"
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <div className="flex items-center gap-1.5 min-w-0">
                        <span
                          className={`px-1.5 py-0.5 text-[9px] font-black uppercase border shrink-0 ${tierTheme.bg} ${tierTheme.text} ${tierTheme.border}`}
                        >
                          {deck.tier}
                        </span>
                        <span className="text-[11px] font-black text-white uppercase truncate">
                          {deck.name}
                        </span>
                      </div>

                      <div className="flex items-center gap-1.5 shrink-0 font-mono text-[10px]">
                        <span className="text-[#FFE277] font-bold">
                          #{deck.avgPlacement.toFixed(1)}
                        </span>
                        <span className="text-[#00F0A8] font-bold">
                          {deck.top4Rate.toFixed(0)}%
                        </span>
                        {deck.teamCode && (
                          <button
                            type="button"
                            onClick={(e) => handleCopy(deck, e)}
                            className="p-1 bg-[#030C22] hover:bg-[#1CE8FF] text-[#1CE8FF] hover:text-[#031233] border border-[#1C54C7] cursor-pointer"
                            title="Copiar Team Code"
                          >
                            {copiedId === deck.id ? (
                              <Check className="w-3 h-3" />
                            ) : (
                              <Copy className="w-3 h-3" />
                            )}
                          </button>
                        )}
                      </div>
                    </div>

                    {/* Fila compacta de unidades */}
                    <div className="mt-1.5 flex items-center gap-1 overflow-hidden">
                      {deck.units.slice(0, 8).map((u) => {
                        const ct = getUnitCostTheme(u.cost);
                        return (
                          <div
                            key={u.key}
                            title={u.name}
                            className={`relative w-7 h-7 border ${ct.border} bg-[#030C22] shrink-0 overflow-hidden`}
                          >
                            <img
                              src={u.iconUrl}
                              alt={u.name}
                              loading="lazy"
                              className="w-full h-full object-cover"
                            />
                            {u.isCore && (
                              <span className="absolute bottom-0 right-0 w-1.5 h-1.5 bg-[#FF1E56]" />
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}

      {/* Pie compacto */}
      <div className="px-2.5 py-1 bg-[#030C22] border-t border-[#1C54C7]/70 flex items-center justify-between text-[9px] font-mono text-[#7DA8D6] shrink-0">
        <span>Ctrl+Shift+T ocultar/mostrar</span>
        <button
          type="button"
          onClick={() => loadMeta(true)}
          className="inline-flex items-center gap-1 text-[#1CE8FF] hover:text-white cursor-pointer"
        >
          <RefreshCw className={`w-2.5 h-2.5 ${loading ? 'animate-spin' : ''}`} />
          <span>Refrescar</span>
        </button>
      </div>
    </div>
  );
};
