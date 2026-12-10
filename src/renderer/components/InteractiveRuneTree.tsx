import React, { useMemo, useState } from 'react';
import {
  RUNE_TREES,
  STAT_SHARDS_ROWS,
  getRuneTreeById,
  getRuneIconUrl,
  getRuneName,
  findRuneById,
  findShardById,
  sanitizeRunePagePerks,
  DDRAGON_IMG_BASE,
} from '../../shared/runesData';
import type { OpGgRunePage, RunePage } from '../../shared/types';

export interface RuneImportFeedback {
  status: 'idle' | 'importing' | 'success' | 'error';
  message?: string;
}

interface InteractiveRuneTreeProps {
  /** Lista de páginas de runas recomendadas para elegir en las tarjetas superiores */
  runeOptions: OpGgRunePage[];
  /** Índice de la página de runas seleccionada actualmente */
  selectedOptionIndex: number;
  /** Callback al seleccionar una de las tarjetas de páginas de runas (cambia también la build) */
  onSelectRuneOption: (index: number) => void;
  /** Estilo primario actual */
  primaryStyleId: number;
  /** Estilo secundario actual */
  subStyleId: number;
  /** Los 9 IDs de perks activos: [keystone, slot1, slot2, slot3, sec1, sec2, shard1, shard2, shard3] */
  selectedPerkIds: number[];
  /** Callback cuando el usuario personaliza manualmente una runa o fragmento individual */
  onCustomPerksChange?: (newPrimaryStyle: number, newSubStyle: number, newPerkIds: number[]) => void;
  /** Callback para importar únicamente la página de runas seleccionada/editada al cliente LoL */
  onImportSelectedRunes?: (sanitizedPage: RunePage) => void | Promise<void>;
  /** Estado de importación controlado externamente */
  isImportingRunes?: boolean;
  /** Retroalimentación de importación controlada externamente */
  importFeedback?: RuneImportFeedback | null;
  /** Indica si el usuario personalizó manualmente las runas respecto a la variante activa */
  isCustomized?: boolean;
  /** Callback para restablecer la personalización manual a la variante estándar */
  onResetCustom?: () => void;
}

const PRIMARY_ROW_LABELS = ['CLAVE', 'FILA 1', 'FILA 2', 'FILA 3'] as const;
const SECONDARY_ROW_LABELS = ['FILA 1', 'FILA 2', 'FILA 3'] as const;
const SHARD_ROW_LABELS = ['OFENSIVO', 'FLEX', 'DEFENSIVO'] as const;

export const InteractiveRuneTree: React.FC<InteractiveRuneTreeProps> = ({
  runeOptions,
  selectedOptionIndex,
  onSelectRuneOption,
  primaryStyleId,
  subStyleId,
  selectedPerkIds,
  onCustomPerksChange,
  onImportSelectedRunes,
  isImportingRunes = false,
  importFeedback = null,
  isCustomized = false,
  onResetCustom,
}) => {
  const [hoveredRuneId, setHoveredRuneId] = useState<number | null>(null);
  const [localImporting, setLocalImporting] = useState(false);
  const [localFeedback, setLocalFeedback] = useState<RuneImportFeedback | null>(null);

  const sanitizedState = useMemo(
    () => sanitizeRunePagePerks(primaryStyleId, subStyleId, selectedPerkIds),
    [primaryStyleId, subStyleId, selectedPerkIds]
  );

  const primaryTree = getRuneTreeById(sanitizedState.primaryStyleId);
  const secondaryTree = getRuneTreeById(sanitizedState.subStyleId);

  const primaryPerks = sanitizedState.selectedPerkIds.slice(0, 4);
  const secondaryPerks = sanitizedState.selectedPerkIds.slice(4, 6);
  const statShards = sanitizedState.selectedPerkIds.slice(6, 9);

  const emitCustomPerks = (nextPrimary: number, nextSub: number, nextPerks: number[]) => {
    if (!onCustomPerksChange) return;
    const clean = sanitizeRunePagePerks(nextPrimary, nextSub, nextPerks);
    onCustomPerksChange(clean.primaryStyleId, clean.subStyleId, clean.selectedPerkIds);
  };

  // Cambiar rama primaria manualmente
  const handleSelectPrimaryTree = (newStyleId: number) => {
    if (!onCustomPerksChange || newStyleId === primaryTree.id) return;
    const newTree = getRuneTreeById(newStyleId);
    const defaultPrimary = newTree.slots.map((slot) => slot[0]?.id || 0);
    let nextSubId = secondaryTree.id;
    let nextSecPerks = [...secondaryPerks];
    if (nextSubId === newStyleId) {
      const fallbackSec = RUNE_TREES.find((t) => t.id !== newStyleId) || RUNE_TREES[1];
      nextSubId = fallbackSec.id;
      nextSecPerks = [fallbackSec.slots[1]?.[0]?.id || 0, fallbackSec.slots[2]?.[0]?.id || 0];
    }
    emitCustomPerks(newStyleId, nextSubId, [...defaultPrimary, ...nextSecPerks, ...statShards]);
  };

  // Cambiar rama secundaria manualmente
  const handleSelectSecondaryTree = (newSubId: number) => {
    if (!onCustomPerksChange || newSubId === primaryTree.id || newSubId === secondaryTree.id) return;
    const newSecTree = getRuneTreeById(newSubId);
    const nextSecPerks = [newSecTree.slots[1]?.[0]?.id || 0, newSecTree.slots[2]?.[0]?.id || 0];
    emitCustomPerks(primaryTree.id, newSubId, [...primaryPerks, ...nextSecPerks, ...statShards]);
  };

  // Cambiar una runa dentro de una fila primaria (0 = Keystone, 1..3 = filas menores)
  const handleSelectPrimaryRune = (slotIdx: number, runeId: number) => {
    if (!onCustomPerksChange) return;
    const nextPrimary = [...primaryPerks];
    nextPrimary[slotIdx] = runeId;
    emitCustomPerks(primaryTree.id, secondaryTree.id, [...nextPrimary, ...secondaryPerks, ...statShards]);
  };

  // Cambiar una runa dentro de las 3 filas secundarias (siempre ocupando 2 filas distintas)
  const handleSelectSecondaryRune = (slotIdx: number, runeId: number) => {
    if (!onCustomPerksChange) return;
    if (secondaryPerks.includes(runeId)) return;

    const findSlotOfRune = (rId: number) => {
      for (let s = 1; s <= 3; s++) {
        if (secondaryTree.slots[s]?.some((r) => r.id === rId)) return s;
      }
      return -1;
    };

    const nextSec = [...secondaryPerks];
    const existingInSameSlotIdx = nextSec.findIndex((id) => findSlotOfRune(id) === slotIdx);

    if (existingInSameSlotIdx !== -1) {
      nextSec[existingInSameSlotIdx] = runeId;
    } else {
      const keptOther =
        findSlotOfRune(nextSec[1]) >= 1 && findSlotOfRune(nextSec[1]) !== slotIdx
          ? nextSec[1]
          : nextSec.find((id) => {
              const s = findSlotOfRune(id);
              return s >= 1 && s !== slotIdx;
            });
      const fallbackOtherSlot = [1, 2, 3].find((s) => s !== slotIdx) || 1;
      nextSec[0] = keptOther ?? secondaryTree.slots[fallbackOtherSlot]?.[0]?.id ?? 0;
      nextSec[1] = runeId;
    }

    emitCustomPerks(primaryTree.id, secondaryTree.id, [...primaryPerks, ...nextSec, ...statShards]);
  };

  // Cambiar un fragmento de estadística (fila 0, 1 o 2)
  const handleSelectShard = (rowIdx: number, shardId: number) => {
    if (!onCustomPerksChange) return;
    const nextShards = [
      statShards[0] || 5008,
      statShards[1] || 5008,
      statShards[2] || 5011,
    ];
    nextShards[rowIdx] = shardId;
    emitCustomPerks(primaryTree.id, secondaryTree.id, [...primaryPerks, ...secondaryPerks, ...nextShards]);
  };

  const handleImportClick = async () => {
    if (isImportingRunes || localImporting) return;

    const clean = sanitizeRunePagePerks(
      sanitizedState.primaryStyleId,
      sanitizedState.subStyleId,
      sanitizedState.selectedPerkIds
    );
    const pageToApply: RunePage = {
      name: 'EAsy',
      primaryStyleId: clean.primaryStyleId,
      subStyleId: clean.subStyleId,
      selectedPerkIds: clean.selectedPerkIds,
      current: true,
    };

    if (onImportSelectedRunes) {
      await onImportSelectedRunes(pageToApply);
      return;
    }

    setLocalImporting(true);
    setLocalFeedback({ status: 'importing', message: 'Importando página de runas seleccionada a LoL...' });

    try {
      if (!window.api || !window.api.applyRunes) {
        throw new Error('API LCU no conectada o entorno no soportado.');
      }
      const res = await window.api.applyRunes(pageToApply);
      if (res.success) {
        setLocalFeedback({ status: 'success', message: '¡Página de runas activada en el cliente de LoL!' });
        setTimeout(() => setLocalFeedback(null), 5000);
      } else {
        setLocalFeedback({
          status: 'error',
          message: res.error || 'No se pudo importar la página de runas al cliente.',
        });
      }
    } catch (err: unknown) {
      setLocalFeedback({
        status: 'error',
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setLocalImporting(false);
    }
  };

  const activeImporting = isImportingRunes || localImporting;
  const effectiveFeedback = importFeedback && importFeedback.status !== 'idle' ? importFeedback : localFeedback;

  // Runa inspeccionada en la barra inferior (hovered o keystone activa)
  const inspectedId = hoveredRuneId ?? primaryPerks[0];
  const inspectedRune = findRuneById(inspectedId);
  const inspectedShard = !inspectedRune ? findShardById(inspectedId) : undefined;
  const inspectedTitle = inspectedRune?.name || inspectedShard?.name || getRuneName(inspectedId);
  const inspectedDesc =
    inspectedRune?.shortDesc ||
    (inspectedShard
      ? `Fragmento de estadística activo: ${inspectedShard.name}.`
      : 'Pasa el cursor sobre cualquier runa o fragmento para inspeccionar su efecto.');

  const visibleRuneOptions = runeOptions.slice(0, 4);

  return (
    <div className="space-y-5 select-none">
      {/* Tarjetas Superiores de Elección de Runas (Todas las opciones hasta 4 con contraste P3R) */}
      {visibleRuneOptions.length > 0 && (
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
          {visibleRuneOptions.map((opt, idx) => {
            const isSelected = idx === selectedOptionIndex;
            const keystoneId = opt.primaryRuneIds?.[0] || opt.id || 8005;
            const wr = opt.play > 0 ? ((opt.win / opt.play) * 100).toFixed(1) : '51.5';
            const treeDef = getRuneTreeById(opt.primaryPageId);

            return (
              <button
                key={`${opt.primaryPageId}-${keystoneId}-${idx}`}
                type="button"
                onClick={() => onSelectRuneOption(idx)}
                className={`group relative flex items-center justify-between gap-2.5 p-3.5 border-2 transition-all cursor-pointer text-left p3r-cut-tr overflow-hidden ${
                  isSelected
                    ? 'bg-white text-[#020A1B] border-[#1CE8FF] p3r-shadow-blue'
                    : 'bg-[#030A1C] text-white border-[#184282] hover:border-[#1CE8FF] hover:bg-[#071633]'
                }`}
              >
                {/* Franja diagonal carmesí P3R en la tarjeta activa */}
                {isSelected && (
                  <span
                    aria-hidden="true"
                    className="absolute left-0 top-0 bottom-0 w-1.5 bg-[#FF1E56]"
                  />
                )}

                <div className="flex items-center gap-3 min-w-0 flex-1 pl-1">
                  <div className="relative flex items-center shrink-0">
                    <div
                      className={`w-10 h-10 rounded-full flex items-center justify-center border-2 overflow-hidden shrink-0 ${
                        isSelected ? 'bg-[#031233]' : 'bg-[#050E20]'
                      }`}
                      style={{ borderColor: isSelected ? '#0B4CD6' : treeDef.color }}
                    >
                      <img
                        src={getRuneIconUrl(keystoneId)}
                        alt={getRuneName(keystoneId)}
                        className="w-8 h-8 object-contain shrink-0"
                      />
                    </div>
                    <div
                      className={`w-5 h-5 rounded-full border flex items-center justify-center -ml-2.5 mt-4 shadow-md shrink-0 ${
                        isSelected
                          ? 'bg-[#072B7A] border-white'
                          : 'bg-[#030814] border-[#184282]'
                      }`}
                    >
                      <img
                        src={getRuneIconUrl(opt.secondaryPageId)}
                        alt={opt.secondaryPageName}
                        className="w-3.5 h-3.5 object-contain shrink-0"
                      />
                    </div>
                  </div>

                  <div className="min-w-0 flex-1">
                    <div
                      className={`text-xs font-black transition font-p3r-head truncate ${
                        isSelected ? 'text-[#072B7A]' : 'text-white group-hover:text-[#1CE8FF]'
                      }`}
                      title={getRuneName(keystoneId)}
                    >
                      {getRuneName(keystoneId)}
                    </div>
                    <div
                      className={`text-[10px] font-mono font-semibold truncate ${
                        isSelected ? 'text-[#1E3A8A]' : 'text-[#7E9BB8]'
                      }`}
                    >
                      {(opt.play || 1000).toLocaleString()} PARTIDAS
                    </div>
                  </div>
                </div>

                <div className="text-right shrink-0 whitespace-nowrap">
                  <span
                    className={`text-sm font-black font-mono block ${
                      isSelected
                        ? Number(wr) >= 52
                          ? 'text-[#047857]'
                          : 'text-[#0B4CD6]'
                        : Number(wr) >= 52
                        ? 'text-[#00E676]'
                        : 'text-[#1CE8FF]'
                    }`}
                  >
                    {wr}%
                  </span>
                  <span
                    className={`text-[9px] uppercase font-black tracking-wider px-1.5 py-0.5 inline-block ${
                      isSelected
                        ? 'bg-[#FF1E56] text-white'
                        : 'text-[#7E9BB8]'
                    }`}
                  >
                    {isSelected ? 'ACTIVA' : 'ELEGIR'}
                  </span>
                </div>
              </button>
            );
          })}
        </div>
      )}

      {/* Árbol Completo de Runas: Primaria y Secundaria + Fragmentos */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 bg-[#030A1C] border-2 border-[#184282] p-5 p3r-cut-tr p3r-shadow-hard">
        {/* COLUMNA IZQUIERDA: RAMA PRIMARIA */}
        <div className="bg-[#051028] border border-[#184282] p-5 flex flex-col justify-between space-y-5">
          {/* Selector de las 5 Ramas Primarias */}
          <div>
            <div className="flex items-center justify-between mb-3 pb-2 border-b border-[#184282]">
              <span
                className="text-xs font-black uppercase tracking-wider font-p3r-head truncate"
                style={{ color: primaryTree.color }}
              >
                {primaryTree.name}
              </span>
              <span className="text-[10px] text-[#7E9BB8] font-mono uppercase shrink-0">
                Rama Primaria
              </span>
            </div>

            <div className="flex items-center justify-around bg-[#030814] py-2.5 px-2 border border-[#184282]">
              {RUNE_TREES.map((tree) => {
                const active = tree.id === primaryTree.id;
                return (
                  <button
                    key={tree.id}
                    type="button"
                    onClick={() => handleSelectPrimaryTree(tree.id)}
                    title={`Rama ${tree.name}`}
                    className={`w-10 h-10 rounded-full flex items-center justify-center transition-all cursor-pointer shrink-0 ${
                      active
                        ? 'scale-110 border-2 bg-[#081936] shadow-[0_0_12px_rgba(28,232,255,0.35)]'
                        : 'opacity-40 grayscale hover:opacity-85 hover:grayscale-0'
                    }`}
                    style={active ? { borderColor: tree.color } : undefined}
                  >
                    <img
                      src={`${DDRAGON_IMG_BASE}${tree.icon}`}
                      alt={tree.name}
                      className="w-5 h-5 object-contain"
                    />
                  </button>
                );
              })}
            </div>
          </div>

          {/* Fila 0: Runas Clave (Keystones) */}
          <div className="py-3 px-3 bg-[#030814] border border-[#184282] flex items-center gap-3">
            <span className="w-12 shrink-0 text-[10px] font-black uppercase tracking-widest text-[#1CE8FF] font-p3r-head">
              {PRIMARY_ROW_LABELS[0]}
            </span>
            <div className="flex-1 flex items-center justify-around gap-2">
              {(primaryTree.slots[0] || []).map((keystone) => {
                const isSelected = primaryPerks[0] === keystone.id;
                return (
                  <button
                    key={keystone.id}
                    type="button"
                    onClick={() => handleSelectPrimaryRune(0, keystone.id)}
                    onMouseEnter={() => setHoveredRuneId(keystone.id)}
                    onMouseLeave={() => setHoveredRuneId(null)}
                    onFocus={() => setHoveredRuneId(keystone.id)}
                    onBlur={() => setHoveredRuneId(null)}
                    title={keystone.name}
                    className="group relative flex items-center justify-center cursor-pointer focus:outline-none"
                  >
                    <div
                      className={`w-12 h-12 rounded-full flex items-center justify-center transition-all duration-150 shrink-0 ${
                        isSelected
                          ? 'scale-110 border-2 bg-[#081936]'
                          : 'opacity-35 grayscale hover:opacity-90 hover:grayscale-0 border border-transparent'
                      }`}
                      style={
                        isSelected
                          ? {
                              borderColor: primaryTree.color,
                              boxShadow: `0 0 16px ${primaryTree.color}66`,
                            }
                          : undefined
                      }
                    >
                      <img
                        src={`${DDRAGON_IMG_BASE}${keystone.icon}`}
                        alt={keystone.name}
                        className="w-9 h-9 object-contain"
                      />
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Filas 1, 2 y 3: Runas Menores Primarias */}
          <div className="space-y-4">
            {[1, 2, 3].map((slotIdx) => {
              const slotRunes = primaryTree.slots[slotIdx] || [];
              return (
                <div
                  key={slotIdx}
                  className="flex items-center gap-3 py-1.5 px-3 bg-[#030814]/60 border border-[#184282]/60"
                >
                  <span className="w-12 shrink-0 text-[10px] font-black uppercase tracking-wider text-[#7E9BB8] font-mono">
                    {PRIMARY_ROW_LABELS[slotIdx]}
                  </span>
                  <div className="flex-1 flex items-center justify-around gap-2">
                    {slotRunes.map((rune) => {
                      const isSelected = primaryPerks[slotIdx] === rune.id;
                      return (
                        <button
                          key={rune.id}
                          type="button"
                          onClick={() => handleSelectPrimaryRune(slotIdx, rune.id)}
                          onMouseEnter={() => setHoveredRuneId(rune.id)}
                          onMouseLeave={() => setHoveredRuneId(null)}
                          onFocus={() => setHoveredRuneId(rune.id)}
                          onBlur={() => setHoveredRuneId(null)}
                          title={rune.name}
                          className="group relative flex items-center justify-center cursor-pointer focus:outline-none"
                        >
                          <div
                            className={`w-10 h-10 rounded-full flex items-center justify-center transition-all duration-150 shrink-0 ${
                              isSelected
                                ? 'scale-110 border-2 bg-[#081936]'
                                : 'opacity-35 grayscale hover:opacity-90 hover:grayscale-0 border border-[#184282]'
                            }`}
                            style={
                              isSelected
                                ? {
                                    borderColor: primaryTree.color,
                                    boxShadow: `0 0 12px ${primaryTree.color}55`,
                                  }
                                : undefined
                            }
                          >
                            <img
                              src={`${DDRAGON_IMG_BASE}${rune.icon}`}
                              alt={rune.name}
                              className="w-7 h-7 object-contain rounded-full"
                            />
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* COLUMNA DERECHA: RAMA SECUNDARIA + FRAGMENTOS (STAT SHARDS) */}
        <div className="bg-[#051028] border border-[#184282] p-5 flex flex-col justify-between space-y-5">
          {/* Selector de Rama Secundaria */}
          <div>
            <div className="flex items-center justify-between mb-3 pb-2 border-b border-[#184282]">
              <span
                className="text-xs font-black uppercase tracking-wider font-p3r-head truncate"
                style={{ color: secondaryTree.color }}
              >
                {secondaryTree.name}
              </span>
              <span className="text-[10px] text-[#7E9BB8] font-mono uppercase shrink-0">
                Rama Secundaria
              </span>
            </div>

            <div className="flex items-center justify-around bg-[#030814] py-2.5 px-2 border border-[#184282]">
              {RUNE_TREES.filter((t) => t.id !== primaryTree.id).map((tree) => {
                const active = tree.id === secondaryTree.id;
                return (
                  <button
                    key={tree.id}
                    type="button"
                    onClick={() => handleSelectSecondaryTree(tree.id)}
                    title={`Secundaria: ${tree.name}`}
                    className={`w-10 h-10 rounded-full flex items-center justify-center transition-all cursor-pointer shrink-0 ${
                      active
                        ? 'scale-110 border-2 bg-[#081936]'
                        : 'opacity-40 grayscale hover:opacity-85 hover:grayscale-0'
                    }`}
                    style={active ? { borderColor: tree.color } : undefined}
                  >
                    <img
                      src={`${DDRAGON_IMG_BASE}${tree.icon}`}
                      alt={tree.name}
                      className="w-5 h-5 object-contain"
                    />
                  </button>
                );
              })}
            </div>
          </div>

          {/* Filas 1, 2 y 3 de la Rama Secundaria */}
          <div className="space-y-3.5">
            {[1, 2, 3].map((slotIdx, idx) => {
              const slotRunes = secondaryTree.slots[slotIdx] || [];
              return (
                <div
                  key={slotIdx}
                  className="flex items-center gap-3 py-1.5 px-3 bg-[#030814]/60 border border-[#184282]/60"
                >
                  <span className="w-12 shrink-0 text-[10px] font-black uppercase tracking-wider text-[#7E9BB8] font-mono">
                    {SECONDARY_ROW_LABELS[idx]}
                  </span>
                  <div className="flex-1 flex items-center justify-around gap-2">
                    {slotRunes.map((rune) => {
                      const isSelected = secondaryPerks.includes(rune.id);
                      return (
                        <button
                          key={rune.id}
                          type="button"
                          onClick={() => handleSelectSecondaryRune(slotIdx, rune.id)}
                          onMouseEnter={() => setHoveredRuneId(rune.id)}
                          onMouseLeave={() => setHoveredRuneId(null)}
                          onFocus={() => setHoveredRuneId(rune.id)}
                          onBlur={() => setHoveredRuneId(null)}
                          title={rune.name}
                          className="group relative flex items-center justify-center cursor-pointer focus:outline-none"
                        >
                          <div
                            className={`w-10 h-10 rounded-full flex items-center justify-center transition-all duration-150 shrink-0 ${
                              isSelected
                                ? 'scale-110 border-2 bg-[#081936]'
                                : 'opacity-35 grayscale hover:opacity-90 hover:grayscale-0 border border-[#184282]'
                            }`}
                            style={
                              isSelected
                                ? {
                                    borderColor: secondaryTree.color,
                                    boxShadow: `0 0 12px ${secondaryTree.color}55`,
                                  }
                                : undefined
                            }
                          >
                            <img
                              src={`${DDRAGON_IMG_BASE}${rune.icon}`}
                              alt={rune.name}
                              className="w-7 h-7 object-contain rounded-full"
                            />
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>

          {/* Separador y 3 Filas de Fragmentos de Estadísticas (Stat Shards) */}
          <div className="pt-3 border-t border-[#184282] space-y-2.5">
            <span className="text-[10px] font-black uppercase tracking-wider text-[#FFE277] block font-p3r-head">
              Fragmentos de Estadísticas (Shards)
            </span>
            <div className="space-y-2.5 bg-[#030814] p-3 border border-[#184282]">
              {STAT_SHARDS_ROWS.map((row, rowIdx) => {
                const selectedShardId = statShards[rowIdx] || row[0].id;
                const activeShard = row.find((s) => s.id === selectedShardId) || row[0];
                return (
                  <div key={rowIdx} className="flex flex-wrap sm:flex-nowrap items-center justify-between gap-2.5">
                    <span className="w-[68px] shrink-0 text-[9px] font-black uppercase tracking-wider text-[#7E9BB8] font-mono">
                      {SHARD_ROW_LABELS[rowIdx]}
                    </span>

                    <div className="flex items-center gap-2.5 shrink-0">
                      {row.map((shard) => {
                        const active = selectedShardId === shard.id;
                        return (
                          <button
                            key={`${rowIdx}-${shard.id}`}
                            type="button"
                            onClick={() => handleSelectShard(rowIdx, shard.id)}
                            onMouseEnter={() => setHoveredRuneId(shard.id)}
                            onMouseLeave={() => setHoveredRuneId(null)}
                            onFocus={() => setHoveredRuneId(shard.id)}
                            onBlur={() => setHoveredRuneId(null)}
                            title={shard.name}
                            className={`w-8 h-8 rounded-full flex items-center justify-center transition-all cursor-pointer shrink-0 ${
                              active
                                ? 'border-2 border-[#FFE277] bg-[#081936] shadow-[0_0_10px_rgba(255,226,119,0.4)] scale-110'
                                : 'opacity-35 grayscale hover:opacity-80 border border-[#184282]'
                            }`}
                          >
                            <img
                              src={`${DDRAGON_IMG_BASE}${shard.icon}`}
                              alt={shard.name}
                              className="w-5 h-5 object-contain"
                            />
                          </button>
                        );
                      })}
                    </div>

                    <span
                      className="px-2.5 py-0.5 bg-[#081936] border border-[#FFE277]/45 text-[#FFE277] text-[10px] font-mono font-bold whitespace-nowrap shrink-0 text-right"
                      title={activeShard.name}
                    >
                      {activeShard.shortLabel}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </div>

      {/* Inspector Limpio de Runa Activa / Hover (sin texto encimado en los íconos) */}
      <div className="bg-[#030A1C] p-4 border-2 border-[#184282] space-y-3 p3r-cut-tr">
        <div className="flex items-start gap-3">
          <div className="w-10 h-10 rounded-full bg-[#051028] border-2 border-[#1CE8FF] flex items-center justify-center shrink-0">
            <img
              src={getRuneIconUrl(inspectedId)}
              alt={inspectedTitle}
              className="w-7 h-7 object-contain"
            />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-xs font-black text-white uppercase tracking-wider font-p3r-head">
                {inspectedTitle}
              </span>
              <span className="px-1.5 py-0.5 bg-[#072B7A] text-[#1CE8FF] text-[9px] font-mono font-bold uppercase">
                {hoveredRuneId !== null ? 'INSPECCIÓN' : 'RUNA CLAVE ACTIVA'}
              </span>
            </div>
            <p className="text-[11px] text-[#C6F8FF] leading-relaxed mt-1">
              {inspectedDesc}
            </p>
          </div>
        </div>

        <div className="pt-2.5 border-t border-[#184282]/70 flex flex-wrap items-center justify-between gap-2 text-[11px] text-[#CBD5E1]">
          <div className="flex items-center space-x-2 min-w-0">
            <span className="w-2.5 h-2.5 rounded-full shrink-0" style={{ backgroundColor: primaryTree.color }} />
            <span className="font-bold text-white font-mono truncate">
              {primaryPerks.map((p) => getRuneName(p)).filter(Boolean).join(' • ')}
            </span>
          </div>
          <div className="flex items-center space-x-2 text-[#7E9BB8] font-mono text-[10px] shrink-0">
            <span className="w-2 h-2 rounded-full shrink-0" style={{ backgroundColor: secondaryTree.color }} />
            <span>+ {secondaryPerks.map((p) => getRuneName(p)).filter(Boolean).join(' • ')}</span>
          </div>
        </div>
      </div>

      {/* Barra de Acción Directa: Importar Runa Seleccionada a LoL */}
      <div className="bg-[#051028] border-2 border-[#184282] p-4 flex flex-col gap-3 p3r-cut-tr p3r-shadow-hard">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 min-w-0">
            <span className="w-2.5 h-2.5 bg-[#FF1E56] transform rotate-45 shrink-0" />
            <div className="min-w-0">
              <div className="text-xs font-black text-white uppercase tracking-wider font-p3r-head">
                Página lista para LCU ({primaryTree.name} / {secondaryTree.name})
              </div>
              <div className="text-[10px] text-[#7E9BB8] font-mono truncate">
                {isCustomized
                  ? 'Configuración personalizada manualmente • 9 perks validados'
                  : 'Sincronizada con la variante seleccionada • 9 perks validados'}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            {isCustomized && onResetCustom && (
              <button
                type="button"
                onClick={onResetCustom}
                className="px-3 py-2 bg-[#030A1C] border border-[#FFE277] text-[#FFE277] hover:bg-[#FFE277] hover:text-[#020A1B] text-[11px] font-black uppercase tracking-wider transition cursor-pointer font-p3r-head"
              >
                ↺ Restaurar estándar
              </button>
            )}

            <button
              type="button"
              onClick={handleImportClick}
              disabled={activeImporting}
              className={`px-5 py-2.5 font-p3r-head font-black text-xs uppercase tracking-wider transition-all duration-150 flex items-center space-x-2 transform -skew-x-10 cursor-pointer border-l-4 ${
                activeImporting
                  ? 'bg-[#072B7A] text-[#C6F8FF] border-[#1CE8FF] opacity-80 cursor-not-allowed'
                  : 'bg-white hover:bg-[#C6F8FF] text-[#020A1B] border-[#FF1E56] p3r-shadow-blue'
              }`}
            >
              <span className="transform skew-x-10 inline-flex items-center space-x-2">
                {activeImporting ? (
                  <>
                    <svg className="animate-spin h-4 w-4 text-[#1CE8FF]" fill="none" viewBox="0 0 24 24">
                      <circle className="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" strokeWidth="4" />
                      <path className="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8v8H4z" />
                    </svg>
                    <span>IMPORTANDO RUNA...</span>
                  </>
                ) : (
                  <>
                    <svg className="w-4 h-4 text-[#FF1E56]" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <path strokeLinecap="round" strokeLinejoin="round" strokeWidth="2.5" d="M13 10V3L4 14h7v7l9-11h-7z" />
                    </svg>
                    <span>IMPORTAR RUNA SELECCIONADA A LOL</span>
                  </>
                )}
              </span>
            </button>
          </div>
        </div>

        {effectiveFeedback && effectiveFeedback.message && (
          <div
            className={`px-3 py-2 border-2 text-xs font-bold flex items-start gap-2 whitespace-normal break-words ${
              effectiveFeedback.status === 'success'
                ? 'bg-[#031A12] border-[#00E676] text-[#00E676]'
                : effectiveFeedback.status === 'error'
                ? 'bg-[#2A050A] border-[#FF1E56] text-[#FF8FA3]'
                : 'bg-[#030A1C] border-[#1CE8FF] text-[#1CE8FF]'
            }`}
          >
            <span className="font-black shrink-0">
              {effectiveFeedback.status === 'success'
                ? '✓'
                : effectiveFeedback.status === 'error'
                ? '✕'
                : 'ℹ'}
            </span>
            <span className="font-mono leading-snug">{effectiveFeedback.message}</span>
          </div>
        )}
      </div>
    </div>
  );
};
