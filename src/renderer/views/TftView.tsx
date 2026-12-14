import React, { useState, useEffect, useMemo, useCallback } from 'react';
import {
  RefreshCw,
  Copy,
  Check,
  Search,
  Layers,
  Pin,
  Eye,
  EyeOff,
  Zap,
  Shield,
  Sparkles,
  ChevronRight,
} from 'lucide-react';
import type { TftClientState, TftMetaDeck, TftMetaResponse } from '../../shared/types';
import {
  filterTftDecks,
  formatTftPhaseLabel,
  formatTftQueueLabel,
  getTftTierTheme,
  getTraitStyleTheme,
  getUnitCostTheme,
} from '../../shared/tftMeta';
import { P3rViewHeader } from '../components/p3r/P3rViewHeader';
import { P3rButton } from '../components/p3r/P3rButton';
import { P3rBadge } from '../components/p3r/P3rBadge';
import { TftHexBoard } from '../components/TftHexBoard';

interface TftViewProps {
  tftState: TftClientState;
  autoAcceptEnabled: boolean;
  autoAcceptDelay: number;
  onToggleAutoAccept: () => void;
  onChangeDelay: (seconds: number) => void;
}

type StageKey = 'final' | 'middle' | 'early';

export const TftView: React.FC<TftViewProps> = ({
  tftState,
  autoAcceptEnabled,
  autoAcceptDelay,
  onToggleAutoAccept,
  onChangeDelay,
}) => {
  const [meta, setMeta] = useState<TftMetaResponse | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [tierFilter, setTierFilter] = useState<string>('ALL');
  const [query, setQuery] = useState<string>('');
  const [selectedDeckId, setSelectedDeckId] = useState<string | null>(null);
  const [boardStage, setBoardStage] = useState<StageKey>('final');
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const loadMeta = useCallback(async (forceRefresh = false) => {
    setLoading(true);
    setError(null);
    try {
      const res = await window.api?.getTftMetaComps?.(forceRefresh);
      if (res && Array.isArray(res.decks)) {
        setMeta(res);
        setSelectedDeckId((prev) => {
          if (prev && res.decks.some((d: TftMetaDeck) => d.id === prev)) return prev;
          return res.decks[0]?.id ?? null;
        });
      } else {
        setError('No se pudieron cargar las composiciones de TFT.');
      }
    } catch (err: any) {
      setError(err?.message || 'Error consultando el meta de TFT en OP.GG.');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadMeta(false);
  }, [loadMeta]);

  const filteredDecks = useMemo(() => {
    return filterTftDecks(meta?.decks || [], { tier: tierFilter, query });
  }, [meta, tierFilter, query]);

  const selectedDeck = useMemo(() => {
    if (!filteredDecks.length) return null;
    return filteredDecks.find((d) => d.id === selectedDeckId) || filteredDecks[0];
  }, [filteredDecks, selectedDeckId]);

  useEffect(() => {
    setBoardStage('final');
  }, [selectedDeck?.id]);

  const handleCopyTeamCode = async (deck: TftMetaDeck) => {
    if (!deck.teamCode) return;
    try {
      await navigator.clipboard.writeText(deck.teamCode);
      setCopiedId(deck.id);
      setTimeout(() => setCopiedId((curr) => (curr === deck.id ? null : curr)), 2200);
    } catch {
      // Fallback silencioso
    }
  };

  const handleToggleOverlay = async () => {
    await window.api?.setTftOverlayVisible?.(!tftState.overlayVisible);
  };

  const handlePinInOverlay = async (deck: TftMetaDeck) => {
    const nextPin = tftState.pinnedDeckId === deck.id ? null : deck.id;
    await window.api?.setTftPinnedDeck?.(nextPin);
    if (nextPin && !tftState.overlayVisible) {
      await window.api?.setTftOverlayVisible?.(true);
    }
  };

  const sourceLabel =
    tftState.source === 'standalone'
      ? 'CLIENTE TFT INDEPENDIENTE'
      : tftState.source === 'lcu'
        ? 'TFT EN CLIENTE LOL'
        : 'VISTA PREVIA TFT';

  const activeStageUnits = useMemo(() => {
    if (!selectedDeck) return [];
    if (boardStage === 'early' && selectedDeck.early?.units?.length) {
      return selectedDeck.early.units;
    }
    if (boardStage === 'middle' && selectedDeck.middle?.units?.length) {
      return selectedDeck.middle.units;
    }
    return selectedDeck.units;
  }, [selectedDeck, boardStage]);

  const activeStageTraits = useMemo(() => {
    if (!selectedDeck) return [];
    const list =
      boardStage === 'early' && selectedDeck.early?.traits?.length
        ? selectedDeck.early.traits
        : boardStage === 'middle' && selectedDeck.middle?.traits?.length
          ? selectedDeck.middle.traits
          : selectedDeck.traits;
    return list.filter((t) => t.style > 0 || t.numUnits >= 2).slice(0, 8);
  }, [selectedDeck, boardStage]);

  const coreCarryUnits = useMemo(() => {
    if (!selectedDeck) return [];
    return selectedDeck.units.filter((u) => u.items.length > 0).slice(0, 4);
  }, [selectedDeck]);

  return (
    <div className="space-y-5 select-none pb-8 animate-p3r-wipe">
      <P3rViewHeader
        kicker="MÓDULO TÁCTICO CONTEXTUAL"
        title="TEAMFIGHT TACTICS"
        subtitle={
          meta
            ? `Meta en tiempo real • Set ${meta.setNumber} • Parche ${meta.patch} (OP.GG + Riot Data Dragon)`
            : 'Sincronizando Set y Parche vigente de TFT en vivo...'
        }
        ghostWord="TACTICS"
        badgeLabel={meta ? `SET ${meta.setNumber} • ${meta.patch}` : 'CARGANDO'}
        badgeVariant={tftState.detected ? 'green' : 'cyan'}
        actions={
          <div className="flex items-center gap-2">
            <P3rButton
              variant="secondary"
              size="md"
              onClick={() => loadMeta(true)}
              disabled={loading}
              icon={<RefreshCw className={`w-4 h-4 text-[#1CE8FF] ${loading ? 'animate-spin' : ''}`} />}
            >
              Actualizar Meta
            </P3rButton>
            <P3rButton
              variant={tftState.overlayVisible ? 'crimson' : 'cyan'}
              size="md"
              onClick={handleToggleOverlay}
              icon={
                tftState.overlayVisible ? (
                  <EyeOff className="w-4 h-4" />
                ) : (
                  <Eye className="w-4 h-4 text-[#072B7A]" />
                )
              }
            >
              {tftState.overlayVisible ? 'Ocultar Overlay' : 'Overlay TFT (Ctrl+Shift+T)'}
            </P3rButton>
          </div>
        }
      />

      {/* Panel de Estado del Cliente TFT + Auto-Accept */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        {/* Estado Cliente TFT */}
        <div className="p3r-card p-4 p3r-bevel p3r-shadow-hard flex flex-col justify-between">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <span
                className={`w-2.5 h-2.5 transform rotate-45 ${
                  tftState.detected ? 'bg-[#00F0A8]' : 'bg-[#1CE8FF]'
                }`}
              />
              <span className="font-p3r font-black text-xs uppercase tracking-wider text-white">
                {sourceLabel}
              </span>
            </div>
            <P3rBadge
              label={formatTftPhaseLabel(tftState.phase)}
              variant={
                tftState.phase === 'InGame'
                  ? 'green'
                  : tftState.phase === 'ReadyCheck'
                    ? 'crimson'
                    : 'black'
              }
            />
          </div>
          <div className="mt-3 text-xs font-mono text-[#C6F8FF] truncate">
            {formatTftQueueLabel(tftState.queueId)}
          </div>
          <div className="mt-1 text-[11px] font-mono text-[#92B8E6] truncate">
            {tftState.lastAction}
          </div>
        </div>

        {/* Auto-Accept TFT */}
        <div className="p3r-card p-4 p3r-bevel p3r-shadow-hard flex flex-col justify-between">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Zap className="w-4 h-4 text-[#FFE277]" />
              <span className="font-p3r font-black text-xs uppercase tracking-wider text-white">
                AUTO-ACCEPT TFT
              </span>
            </div>
            <button
              type="button"
              onClick={onToggleAutoAccept}
              className={`px-3 py-1 text-[10px] font-p3r font-black uppercase tracking-wider border cursor-pointer transition-colors ${
                autoAcceptEnabled
                  ? 'bg-[#031F18] text-[#00F0A8] border-[#00F0A8]'
                  : 'bg-[#260612] text-[#FF4D79] border-[#FF1E56]'
              }`}
            >
              {autoAcceptEnabled ? 'ACTIVO' : 'APAGADO'}
            </button>
          </div>
          <div className="mt-3 flex items-center justify-between gap-3">
            <span className="text-[11px] font-mono text-[#92B8E6]">
              Espera segura ({autoAcceptDelay.toFixed(1)}s)
            </span>
            <input
              type="range"
              min={1}
              max={5}
              step={0.5}
              value={Math.min(5, Math.max(1, autoAcceptDelay))}
              onChange={(e) => onChangeDelay(Number(e.target.value))}
              className="w-28 accent-[#1CE8FF] cursor-pointer"
            />
          </div>
          <div className="mt-1 text-[10px] text-[#7DA8D6]">
            Detecta el AFK Check en cliente independiente TFT y en LCU sin inyección.
          </div>
        </div>

        {/* Overlay En Juego */}
        <div className="p3r-card p-4 p3r-bevel p3r-shadow-hard flex flex-col justify-between">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Layers className="w-4 h-4 text-[#1CE8FF]" />
              <span className="font-p3r font-black text-xs uppercase tracking-wider text-white">
                OVERLAY DE COMPOS
              </span>
            </div>
            <P3rBadge
              label={tftState.overlayVisible ? 'VISIBLE' : 'OCULTO'}
              variant={tftState.overlayVisible ? 'cyan' : 'black'}
            />
          </div>
          <div className="mt-2.5 flex items-center gap-2">
            <button
              type="button"
              onClick={() => window.api?.setTftOverlayLayout?.({ dockSide: 'left' })}
              className="flex-1 py-1 text-[10px] font-p3r font-black uppercase bg-[#031233] hover:bg-[#072B7A] border border-[#1C54C7] text-[#C6F8FF] cursor-pointer"
            >
              Acoplar Izq
            </button>
            <button
              type="button"
              onClick={() => window.api?.setTftOverlayLayout?.({ dockSide: 'right' })}
              className="flex-1 py-1 text-[10px] font-p3r font-black uppercase bg-[#031233] hover:bg-[#072B7A] border border-[#1C54C7] text-[#C6F8FF] cursor-pointer"
            >
              Acoplar Der
            </button>
          </div>
          <div className="mt-1 text-[10px] font-mono text-[#7DA8D6]">
            Atajo: <span className="text-[#1CE8FF] font-bold">Ctrl+Shift+T</span> • Aumentos TFT auto (S–B + Pick%)
          </div>
        </div>
      </div>

      {/* Barra de Filtros y Búsqueda */}
      <div className="p3r-card p-3.5 p3r-bevel flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-1.5">
          {['ALL', 'OP', 'S', 'A'].map((t) => {
            const active = tierFilter === t;
            return (
              <button
                key={t}
                type="button"
                onClick={() => setTierFilter(t)}
                className={`px-3 py-1.5 text-xs font-p3r font-black uppercase tracking-wider border cursor-pointer transition-colors ${
                  active
                    ? 'bg-white text-[#072B7A] border-white'
                    : 'bg-[#031233] text-[#C6F8FF] border-[#1C54C7] hover:border-[#1CE8FF]'
                }`}
              >
                {t === 'ALL' ? 'TODAS' : `TIER ${t}`}
              </button>
            );
          })}
        </div>

        <div className="relative flex-1 min-w-[220px] max-w-sm">
          <Search className="w-4 h-4 text-[#7DA8D6] absolute left-3 top-2.5" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar compo, campeón o rasgo..."
            className="w-full bg-[#031233] border border-[#1C54C7] focus:border-[#1CE8FF] pl-9 pr-3 py-2 text-xs text-white focus:outline-none font-mono"
          />
        </div>
      </div>

      {/* Contenido Principal: Lista Meta + Inspector Táctico */}
      {error && (
        <div className="bg-[#260612] border-2 border-[#FF1E56] p-4 text-xs text-[#FFB3C6] font-mono">
          {error}
        </div>
      )}

      {loading && !meta ? (
        <div className="p3r-card p-10 text-center font-p3r font-black text-xs uppercase tracking-widest text-[#1CE8FF]">
          SINCRONIZANDO COMPOSICIONES META EN TIEMPO REAL...
        </div>
      ) : (
        <div className="grid grid-cols-1 xl:grid-cols-12 gap-5 items-start">
          {/* Columna Izquierda: Top Composiciones */}
          <div className="xl:col-span-7 space-y-2.5">
            {filteredDecks.length === 0 ? (
              <div className="p3r-card p-8 text-center text-xs text-[#92B8E6] font-mono">
                No hay composiciones que coincidan con tu filtro.
              </div>
            ) : (
              filteredDecks.map((deck) => {
                const isSelected = selectedDeck?.id === deck.id;
                const isPinned = tftState.pinnedDeckId === deck.id;
                const tierTheme = getTftTierTheme(deck.tier);

                return (
                  <div
                    key={deck.id}
                    onClick={() => setSelectedDeckId(deck.id)}
                    className={`p-3.5 border-2 cursor-pointer transition-colors relative ${
                      isSelected
                        ? 'bg-[#072159] border-[#1CE8FF] shadow-[4px_4px_0px_#020818]'
                        : 'bg-[#04153B] border-[#1C54C7]/80 hover:border-[#1CE8FF]/80'
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="flex items-center gap-2.5 min-w-0">
                        <span
                          className={`px-2 py-0.5 text-xs font-p3r font-black uppercase border ${tierTheme.bg} ${tierTheme.text} ${tierTheme.border} shrink-0`}
                        >
                          {deck.tier}
                        </span>
                        <div className="min-w-0">
                          <div className="font-p3r font-black text-sm text-white uppercase tracking-wide truncate flex items-center gap-1.5">
                            <span>{deck.name}</span>
                            {isPinned && (
                              <span className="text-[9px] px-1.5 py-0.5 bg-[#1CE8FF] text-[#031233] font-black">
                                FIJADA
                              </span>
                            )}
                          </div>
                          <div className="flex items-center gap-2 text-[10px] font-mono text-[#92B8E6] mt-0.5">
                            <span className="text-[#FFE277] font-bold">{deck.playstyle}</span>
                            <span>•</span>
                            <span>Costo {deck.cost}g</span>
                            {deck.sampleSize > 0 && (
                              <>
                                <span>•</span>
                                <span>{deck.sampleSize.toLocaleString('es-MX')} partidas</span>
                              </>
                            )}
                          </div>
                        </div>
                      </div>

                      {/* Estadísticas clave */}
                      <div className="flex items-center gap-3 shrink-0 text-right font-mono">
                        <div>
                          <div className="text-[9px] text-[#7DA8D6] uppercase">PROM</div>
                          <div className="text-xs font-black text-[#FFE277]">
                            #{deck.avgPlacement.toFixed(2)}
                          </div>
                        </div>
                        <div>
                          <div className="text-[9px] text-[#7DA8D6] uppercase">TOP 4</div>
                          <div className="text-xs font-black text-[#00F0A8]">
                            {deck.top4Rate.toFixed(1)}%
                          </div>
                        </div>
                        <div>
                          <div className="text-[9px] text-[#7DA8D6] uppercase">WIN</div>
                          <div className="text-xs font-black text-[#1CE8FF]">
                            {deck.winRate.toFixed(1)}%
                          </div>
                        </div>
                        <ChevronRight
                          className={`w-4 h-4 ${isSelected ? 'text-[#1CE8FF]' : 'text-[#1C54C7]'}`}
                        />
                      </div>
                    </div>

                    {/* Fila de Campeones */}
                    <div className="mt-3 flex flex-wrap items-center gap-1.5">
                      {deck.units.map((u) => {
                        const costTheme = getUnitCostTheme(u.cost);
                        return (
                          <div
                            key={u.key}
                            title={`${u.name} (${costTheme.label})`}
                            className="flex flex-col items-center w-[42px]"
                          >
                            <div
                              className={`relative w-10 h-10 border-2 ${costTheme.border} bg-[#030C22] overflow-hidden`}
                            >
                              <img
                                src={u.iconUrl}
                                alt={u.name}
                                loading="lazy"
                                className="w-full h-full object-cover"
                              />
                              {u.starTier >= 3 && (
                                <span className="absolute top-0 inset-x-0 text-[7px] text-center font-black bg-[#030A1C]/80 text-[#FFE277]">
                                  ★★★
                                </span>
                              )}
                              {u.isCore && (
                                <span className="absolute bottom-0 right-0 w-2 h-2 bg-[#FF1E56]" />
                              )}
                            </div>
                            {/* Mini BIS items bajo el campeón */}
                            <div className="flex items-center justify-center gap-[2px] mt-0.5 h-3.5">
                              {u.items.slice(0, 3).map((it, idx) => (
                                <img
                                  key={`${it.key}-${idx}`}
                                  src={it.iconUrl}
                                  alt={it.name}
                                  title={
                                    it.composition.length > 0
                                      ? `${it.name} = ${it.composition.join(' + ')}`
                                      : it.name
                                  }
                                  className="w-3.5 h-3.5 border border-[#1C54C7] bg-[#030C22]"
                                />
                              ))}
                            </div>
                          </div>
                        );
                      })}
                    </div>

                    {/* Rasgos activos */}
                    <div className="mt-2 flex flex-wrap gap-1">
                      {deck.traits
                        .filter((t) => t.style > 0)
                        .slice(0, 6)
                        .map((t) => {
                          const st = getTraitStyleTheme(t.style);
                          return (
                            <span
                              key={t.key}
                              className={`inline-flex items-center gap-1 px-1.5 py-0.5 text-[10px] font-mono font-bold border ${st.bg} ${st.border} ${st.text}`}
                            >
                              <img
                                src={t.iconUrl}
                                alt={t.name}
                                className="w-3 h-3 opacity-90"
                                onError={(e) => {
                                  (e.currentTarget as HTMLImageElement).style.display = 'none';
                                }}
                              />
                              <span>
                                {t.numUnits} {t.name}
                              </span>
                            </span>
                          );
                        })}
                    </div>
                  </div>
                );
              })
            )}
          </div>

          {/* Columna Derecha: Detalle Táctico, Tablero 7x4, Items BIS y Team Code */}
          <div className="xl:col-span-5">
            {selectedDeck ? (
              <div className="p3r-card p-4 p3r-bevel p3r-shadow-hard space-y-4 sticky top-4">
                <div className="flex items-start justify-between gap-2 border-b border-[#1C54C7]/70 pb-3">
                  <div>
                    <div className="flex items-center gap-2">
                      <span
                        className={`px-2 py-0.5 text-xs font-p3r font-black uppercase border ${
                          getTftTierTheme(selectedDeck.tier).bg
                        } ${getTftTierTheme(selectedDeck.tier).text} ${
                          getTftTierTheme(selectedDeck.tier).border
                        }`}
                      >
                        {selectedDeck.tier}
                      </span>
                      <h3 className="font-p3r font-black text-base text-white uppercase tracking-wide">
                        {selectedDeck.name}
                      </h3>
                    </div>
                    <p className="text-[11px] font-mono text-[#92B8E6] mt-1">
                      {selectedDeck.playstyle} • Promedio #{selectedDeck.avgPlacement.toFixed(2)} • Top 4{' '}
                      {selectedDeck.top4Rate.toFixed(1)}%
                    </p>
                  </div>
                </div>

                {/* Acciones rápidas: Copiar Team Code + Fijar en Overlay */}
                <div className="flex items-center gap-2">
                  <P3rButton
                    variant="cyan"
                    size="sm"
                    onClick={() => handleCopyTeamCode(selectedDeck)}
                    disabled={!selectedDeck.teamCode}
                    icon={
                      copiedId === selectedDeck.id ? (
                        <Check className="w-3.5 h-3.5 text-[#072B7A]" />
                      ) : (
                        <Copy className="w-3.5 h-3.5 text-[#072B7A]" />
                      )
                    }
                  >
                    {copiedId === selectedDeck.id ? '¡Código Copiado!' : 'Copiar Team Code'}
                  </P3rButton>
                  <P3rButton
                    variant={tftState.pinnedDeckId === selectedDeck.id ? 'crimson' : 'secondary'}
                    size="sm"
                    onClick={() => handlePinInOverlay(selectedDeck)}
                    icon={<Pin className="w-3.5 h-3.5" />}
                  >
                    {tftState.pinnedDeckId === selectedDeck.id ? 'Desfijar Overlay' : 'Fijar en Overlay'}
                  </P3rButton>
                </div>

                {/* Selector de etapa: Final / Mid / Early */}
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setBoardStage('final')}
                    className={`flex-1 py-1.5 text-[11px] font-p3r font-black uppercase border cursor-pointer ${
                      boardStage === 'final'
                        ? 'bg-[#1CE8FF] text-[#031233] border-[#1CE8FF]'
                        : 'bg-[#031233] text-[#C6F8FF] border-[#1C54C7]'
                    }`}
                  >
                    Final ({selectedDeck.units.length})
                  </button>
                  {selectedDeck.middle && (
                    <button
                      type="button"
                      onClick={() => setBoardStage('middle')}
                      className={`flex-1 py-1.5 text-[11px] font-p3r font-black uppercase border cursor-pointer ${
                        boardStage === 'middle'
                          ? 'bg-[#1CE8FF] text-[#031233] border-[#1CE8FF]'
                          : 'bg-[#031233] text-[#C6F8FF] border-[#1C54C7]'
                      }`}
                    >
                      Mid (Nv.{selectedDeck.middle.level})
                    </button>
                  )}
                  {selectedDeck.early && (
                    <button
                      type="button"
                      onClick={() => setBoardStage('early')}
                      className={`flex-1 py-1.5 text-[11px] font-p3r font-black uppercase border cursor-pointer ${
                        boardStage === 'early'
                          ? 'bg-[#1CE8FF] text-[#031233] border-[#1CE8FF]'
                          : 'bg-[#031233] text-[#C6F8FF] border-[#1C54C7]'
                      }`}
                    >
                      Early (Nv.{selectedDeck.early.level})
                    </button>
                  )}
                </div>

                {/* Tablero 7x4 */}
                <TftHexBoard units={activeStageUnits} />

                {/* Rasgos de la etapa */}
                {activeStageTraits.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {activeStageTraits.map((t) => {
                      const st = getTraitStyleTheme(t.style);
                      return (
                        <span
                          key={t.key}
                          className={`inline-flex items-center gap-1 px-2 py-0.5 text-[10px] font-mono font-bold border ${st.bg} ${st.border} ${st.text}`}
                        >
                          {t.numUnits} {t.name}
                        </span>
                      );
                    })}
                  </div>
                )}

                {/* Carries & Recetas de Objetos BIS */}
                {coreCarryUnits.length > 0 && (
                  <div className="space-y-2 pt-2 border-t border-[#1C54C7]/60">
                    <div className="text-[10px] font-p3r font-black uppercase tracking-widest text-[#1CE8FF] flex items-center gap-1.5">
                      <Sparkles className="w-3.5 h-3.5" />
                      <span>OBJETOS BIS Y RECETAS</span>
                    </div>
                    {coreCarryUnits.map((unit) => {
                      const costTheme = getUnitCostTheme(unit.cost);
                      return (
                        <div
                          key={unit.key}
                          className="bg-[#030C22] border border-[#1C54C7]/70 p-2.5 space-y-2"
                        >
                          <div className="flex items-center justify-between">
                            <div className="flex items-center gap-2">
                              <img
                                src={unit.iconUrl}
                                alt={unit.name}
                                className={`w-7 h-7 border-2 ${costTheme.border}`}
                              />
                              <div>
                                <div className="text-xs font-black text-white">{unit.name}</div>
                                <div className="text-[10px] font-mono text-[#7DA8D6]">
                                  {unit.isCore ? 'Carry Principal' : 'Soporte / Tanque'} • {costTheme.label}
                                </div>
                              </div>
                            </div>
                            {unit.priority && (
                              <span className="px-1.5 py-0.5 text-[9px] font-mono font-black bg-[#FF1E56] text-white">
                                PRIO #{unit.priority}
                              </span>
                            )}
                          </div>

                          <div className="space-y-1">
                            {unit.items.map((it, idx) => (
                              <div
                                key={`${it.key}-${idx}`}
                                className="flex items-center justify-between gap-2 text-[11px] bg-[#04153B] px-2 py-1 border border-[#13326E]"
                              >
                                <div className="flex items-center gap-2 min-w-0">
                                  <img
                                    src={it.iconUrl}
                                    alt={it.name}
                                    className="w-5 h-5 border border-[#1C54C7] shrink-0"
                                  />
                                  <span className="font-bold text-white truncate">{it.name}</span>
                                </div>
                                {it.composition.length > 0 && (
                                  <span className="text-[10px] font-mono text-[#92B8E6] truncate">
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
                )}

                <div className="text-[10px] font-mono text-[#7DA8D6] flex items-center gap-1.5 pt-1">
                  <Shield className="w-3.5 h-3.5 text-[#00F0A8]" />
                  <span>Pega el Team Code directo en el Planificador de Equipos de TFT.</span>
                </div>
              </div>
            ) : (
              <div className="p3r-card p-8 text-center text-xs text-[#92B8E6] font-mono">
                Selecciona una composición para ver su tablero 7×4 y objetos BIS.
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
};
