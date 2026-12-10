import { describe, it, expect } from 'vitest';
import {
  OBSOLETE_PERK_REPLACEMENTS,
  sanitizeRunePagePerks,
  getRuneTreeById,
  STAT_SHARDS_ROWS,
} from '../../src/shared/runesData';
import { getAccurateFallbackRecommendation } from '../../src/shared/buildDatabase';

describe('Sanitizador de Páginas de Runas (runesData)', () => {
  it('expone el mapa oficial OBSOLETE_PERK_REPLACEMENTS para runas eliminadas', () => {
    expect(OBSOLETE_PERK_REPLACEMENTS).toEqual({
      8138: 8140,
      8136: 8141,
      8120: 8137,
      5002: 5011,
      5003: 5011,
    });
  });

  it('mapea perks obsoletos (8138->8140, 8136->8141, 8120->8137, 5002->5011, 5003->5011)', () => {
    const res1 = sanitizeRunePagePerks(
      8100,
      8200,
      [8112, 8143, 8138, 8106, 8226, 8210, 5008, 5008, 5003]
    );
    expect(res1.selectedPerkIds).toEqual([8112, 8143, 8140, 8106, 8226, 8210, 5008, 5008, 5011]);

    const res2 = sanitizeRunePagePerks(
      8000,
      8100,
      [8005, 9111, 9104, 8014, 8136, 8106, 5005, 5008, 5002]
    );
    expect(res2.selectedPerkIds[4]).toBe(8141);
    expect(res2.selectedPerkIds[8]).toBe(5011);

    const res3 = sanitizeRunePagePerks(
      8000,
      8100,
      [8005, 9111, 9104, 8014, 8120, 8106, 5005, 5008, 5011]
    );
    expect(res3.selectedPerkIds[4]).toBe(8137);
  });

  it('garantiza subStyleId !== primaryStyleId y corrige estilos inválidos', () => {
    const sameStyle = sanitizeRunePagePerks(8100, 8100, []);
    expect(sameStyle.primaryStyleId).toBe(8100);
    expect(sameStyle.subStyleId).not.toBe(8100);
    expect(sameStyle.selectedPerkIds).toHaveLength(9);

    const invalidStyles = sanitizeRunePagePerks(9999, 9999, []);
    expect(invalidStyles.primaryStyleId).toBe(8000);
    expect(invalidStyles.subStyleId).not.toBe(8000);
    expect(invalidStyles.selectedPerkIds).toHaveLength(9);
  });

  it('exige 2 runas secundarias distintas provenientes de 2 filas diferentes de subStyleId', () => {
    // 8306 (HextechFlashtraption) y 8304 (MagicalFootwear) pertenecen AMBOS a la fila 1 de Inspiración (8300)
    const sameRow = sanitizeRunePagePerks(
      8000,
      8300,
      [8005, 9111, 9104, 8014, 8306, 8304, 5008, 5008, 5011]
    );

    const subTree = getRuneTreeById(8300);
    const findRow = (id: number) =>
      [1, 2, 3].find((r) => subTree.slots[r].some((rune) => rune.id === id)) ?? -1;

    const sec1 = sameRow.selectedPerkIds[4];
    const sec2 = sameRow.selectedPerkIds[5];
    expect(sec1).not.toBe(sec2);
    expect(findRow(sec1)).toBeGreaterThanOrEqual(1);
    expect(findRow(sec2)).toBeGreaterThanOrEqual(1);
    expect(findRow(sec1)).not.toBe(findRow(sec2));
  });

  it('valida y repara shards inválidos en índices 6..8 para Temporada 14+', () => {
    const res = sanitizeRunePagePerks(
      8000,
      8200,
      [8005, 9111, 9104, 8014, 8226, 8210, 5002, 5003, 5002]
    );
    expect(STAT_SHARDS_ROWS[0].map((s) => s.id)).toContain(res.selectedPerkIds[6]);
    expect(STAT_SHARDS_ROWS[1].map((s) => s.id)).toContain(res.selectedPerkIds[7]);
    expect(STAT_SHARDS_ROWS[2].map((s) => s.id)).toContain(res.selectedPerkIds[8]);
    expect(res.selectedPerkIds.slice(6, 9)).toEqual([5008, 5008, 5011]);
  });

  it('mantiene buildDatabase actualizado al parche 26.24 y sin perks obsoletos', () => {
    const obsoleteIds = new Set([8138, 8136, 8120, 5002, 5003]);
    for (const champId of [103, 30, 238, 91]) {
      const rec = getAccurateFallbackRecommendation({
        championId: champId,
        opponentId: 24,
        role: 'MIDDLE',
        patch: '',
      });
      expect(rec.patchVersion).toBe('26.24');
      expect(rec.matchupSummary).toContain('Ajustes');
      expect(rec.runesRecommendation.selectedPerkIds).toHaveLength(9);
      for (const perk of rec.runesRecommendation.selectedPerkIds) {
        expect(obsoleteIds.has(perk)).toBe(false);
      }
    }
  });
});
