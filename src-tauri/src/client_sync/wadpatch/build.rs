//! Builds a single in-place WAD patch from one or more `.fantome`/`.zip` skin or mod archives.
//! Keeps every WAD header and TOC byte-for-byte identical to the game's originals.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use regex::bytes::Regex;
use walkdir::WalkDir;
use zip::ZipArchive;

use super::super::config::wad_donors_path;
use super::super::loader::WadDonors;
use super::propbin::{pad_prop_exact, replace_prop_string_values, split_prop};
use super::textures::bgra_tex_as_dxt5;
use super::wad::{
    cached_toc, content_digest, decompress, det_filler, holds_patch, make_frame, path_hash,
    prefix_budget, read_head_and_toc, sha256_hex, wad_toc_data, xx3, Toc, TocEntry, SKIP_MAGIC,
};
use super::xxh3_align::{choose_construction, solve_xxh3_64_at_block, solve_xxh3_64_suffix};

pub const DEFAULT_GLOBAL_BORROW_SLOTS: &[&str] = &[
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_AurelionSol_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_TwistedFate_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_TahmKench_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_LeeSin_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_Caitlyn_2048.tex",
    "ASSETS/Maps/Particles/TFT/Booms/UnboundLeblanc_Coven/PetStyleTwoLeblanc_Coven_Boom_AlterEgo.skn",
    "ASSETS/Maps/Particles/TFT/Booms/Chibi_Leesin_DragonFist/PetChibiLeeSin_DragonFist_Boom_ANM2.skn",
    "ASSETS/Maps/Particles/TFT/Zooms/Portal2_Worlds2025/TFT_Portal2_Worlds2025_Yunara_Ani_ZoomArrive.skn",
    "ASSETS/Loot/Companions/Ghosty/Loot_Ghosty_Sentinel_Sentinel1_Tier1.tex",
    "ASSETS/Loot/Companions/Buglet/Loot_Buglet_Sentinel_Sentinel1_Tier1.tex",
    "ASSETS/Loot/Companions/Gargoyle/Loot_Gargoyle_Sentinel_Sentinel1_Tier1.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Lovestruck_Tier3.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Firecracker_Tier3.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Fuwa_Tier3.tex",
];

const VO_LOCALES: &[&str] = &[
    "fr_FR", "de_DE", "es_ES", "it_IT", "ko_KR", "ja_JP", "zh_CN", "pt_BR", "ru_RU", "pl_PL",
    "tr_TR", "es_MX",
];

const SKN_MAGIC: [u8; 4] = [0x33, 0x22, 0x11, 0x00];

#[derive(Debug, Clone)]
pub struct SlotPatch {
    pub off: u64,
    pub csz: usize,
    pub data: Vec<u8>,
    pub orig_digest: String,
    pub new_digest: String,
    pub orig: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct WadPatch {
    pub game: PathBuf,
    pub size: u64,
    pub toc_sha256: String,
    pub slots: Vec<SlotPatch>,
}

#[derive(Debug, Clone)]
pub struct Patch {
    pub wads: Vec<WadPatch>,
    pub skins: Vec<String>,
    pub final_dir: PathBuf,
}

fn default_map_events_donors(map_id: u32) -> &'static [(&'static str, &'static str)] {
    match map_id {
        11 => &[
            ("Maps/Shipping/Map11.wad.client", "assets/sounds/wwise2016/sfx/shared/mode_ruby_global_sfx_events.bnk"),
            ("Maps/Shipping/Map11.wad.client", "assets/sounds/wwise2016/sfx/shared/items_sightward_skin09_events.bnk"),
            ("Maps/Shipping/Map11.wad.client", "assets/sounds/wwise2016/sfx/shared/env_map11_bloom2025_events.bnk"),
        ],
        12 => &[
            ("Maps/Shipping/Map12.wad.client", "assets/sounds/wwise2016/sfx/shared/mode_jade_sfx_events.bnk"),
            ("Maps/Shipping/Map12.wad.client", "assets/sounds/wwise2016/sfx/shared/mode_slime2018_sfx_events.bnk"),
            ("Maps/Shipping/Map12.wad.client", "assets/sounds/wwise2016/sfx/shared/items_sightward_skin09_events.bnk"),
            ("Maps/Shipping/Map12.wad.client", "assets/sounds/wwise2016/sfx/shared/env_map11_bloom2025_events.bnk"),
            ("Maps/Shipping/Map12.wad.client", "assets/sounds/wwise2016/sfx/shared/env_map14_sfx_events.bnk"),
        ],
        _ => &[],
    }
}

fn load_effective_donors() -> WadDonors {
    let synced = std::fs::read(wad_donors_path())
        .ok()
        .and_then(|b| serde_json::from_slice::<WadDonors>(&b).ok());

    let mut global_slots = Vec::new();
    let mut seen_global = HashSet::new();
    if let Some(ref d) = synced {
        for s in &d.global_borrow_slots {
            if seen_global.insert(s.to_ascii_lowercase()) {
                global_slots.push(s.clone());
            }
        }
    }
    for &s in DEFAULT_GLOBAL_BORROW_SLOTS {
        if seen_global.insert(s.to_ascii_lowercase()) {
            global_slots.push(s.to_string());
        }
    }

    let map11_donors = synced
        .as_ref()
        .filter(|d| !d.map11_donors.is_empty())
        .map(|d| d.map11_donors.clone())
        .unwrap_or_else(|| {
            default_map_events_donors(11)
                .iter()
                .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
                .collect()
        });

    let map12_donors = synced
        .as_ref()
        .filter(|d| !d.map12_donors.is_empty())
        .map(|d| d.map12_donors.clone())
        .unwrap_or_else(|| {
            default_map_events_donors(12)
                .iter()
                .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
                .collect()
        });

    WadDonors {
        global_borrow_slots: global_slots,
        map11_donors,
        map12_donors,
    }
}

pub fn wwise_hash(stem: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for b in stem.to_ascii_lowercase().bytes() {
        h = h.wrapping_mul(16_777_619) ^ (b as u32);
    }
    h
}

pub fn pad_bnk_exact(raw_bnk: &[u8], target_size: usize) -> Result<Vec<u8>, String> {
    if raw_bnk.len() == target_size {
        return Ok(raw_bnk.to_vec());
    }
    if raw_bnk.len() > target_size {
        return Err(format!("BNK ({} B) exceeds slot usz ({target_size} B)", raw_bnk.len()));
    }
    if raw_bnk.len() < 8 || &raw_bnk[0..4] != b"BKHD" {
        return Err("invalid Wwise .bnk header".into());
    }
    let need = target_size - raw_bnk.len();
    let bkhd_size = u32::from_le_bytes(raw_bnk[4..8].try_into().unwrap()) as usize;
    let bkhd_end = 8 + bkhd_size;
    if bkhd_end > raw_bnk.len() {
        return Err("truncated BKHD chunk".into());
    }
    let mut out = Vec::with_capacity(target_size);
    out.extend_from_slice(b"BKHD");
    out.extend_from_slice(&((bkhd_size + need) as u32).to_le_bytes());
    out.extend_from_slice(&raw_bnk[8..bkhd_end]);
    out.resize(out.len() + need, 0);
    out.extend_from_slice(&raw_bnk[bkhd_end..]);
    Ok(out)
}

fn retarget_play_actions(bnk: &mut [u8], start: usize, old_id: u32, new_id: u32) -> Result<usize, String> {
    let old_bytes = old_id.to_le_bytes();
    let new_bytes = new_id.to_le_bytes();
    let mut renamed = 0usize;
    let mut q = start;
    while q + 8 <= bnk.len() {
        let size = u32::from_le_bytes(bnk[q + 4..q + 8].try_into().unwrap()) as usize;
        if &bnk[q..q + 4] == b"HIRC" {
            let end = q + 8 + size;
            if end > bnk.len() {
                return Err("truncated HIRC section".into());
            }
            let count = u32::from_le_bytes(bnk[q + 8..q + 12].try_into().unwrap()) as usize;
            let mut p = q + 12;
            for _ in 0..count {
                if p + 5 > end {
                    return Err("truncated HIRC object".into());
                }
                let obj_type = bnk[p];
                let body_size = u32::from_le_bytes(bnk[p + 1..p + 5].try_into().unwrap()) as usize;
                let body = p + 5;
                if obj_type == 3
                    && body_size >= 14
                    && &bnk[body + 4..body + 6] == b"\x03\x04"
                    && bnk[body + body_size - 8..body + body_size - 4] == old_bytes
                {
                    bnk[body + body_size - 8..body + body_size - 4].copy_from_slice(&new_bytes);
                    renamed += 1;
                }
                p = body + body_size;
            }
        }
        q += 8 + size;
    }
    Ok(renamed)
}

fn trim_skn_to_fit(skn: &[u8], target_usz: usize) -> Result<Vec<u8>, String> {
    if skn.len() <= target_usz {
        let mut out = skn.to_vec();
        out.resize(target_usz, 0);
        return Ok(out);
    }
    if skn.len() < 12 {
        return Err("truncated SKN".into());
    }
    let magic = u32::from_le_bytes(skn[0..4].try_into().unwrap());
    let major = u16::from_le_bytes(skn[4..6].try_into().unwrap());
    let minor = u16::from_le_bytes(skn[6..8].try_into().unwrap());
    if magic != 0x0011_2233 || major < 4 {
        return Err(format!("unsupported SKN {major}.{minor}"));
    }
    let nsub = u32::from_le_bytes(skn[8..12].try_into().unwrap()) as usize;
    let mut pos = 12usize;
    let mut subs: Vec<([u8; 64], u32, u32, u32, u32)> = Vec::with_capacity(nsub);
    for _ in 0..nsub {
        let mut name = [0u8; 64];
        name.copy_from_slice(&skn[pos..pos + 64]);
        let sv = u32::from_le_bytes(skn[pos + 64..pos + 68].try_into().unwrap());
        let nv = u32::from_le_bytes(skn[pos + 68..pos + 72].try_into().unwrap());
        let si = u32::from_le_bytes(skn[pos + 72..pos + 76].try_into().unwrap());
        let ni = u32::from_le_bytes(skn[pos + 76..pos + 80].try_into().unwrap());
        subs.push((name, sv, nv, si, ni));
        pos += 80;
    }
    let flags = u32::from_le_bytes(skn[pos..pos + 4].try_into().unwrap());
    let nidx = u32::from_le_bytes(skn[pos + 4..pos + 8].try_into().unwrap()) as usize;
    let nvert = u32::from_le_bytes(skn[pos + 8..pos + 12].try_into().unwrap()) as usize;
    let vtx_size = u32::from_le_bytes(skn[pos + 12..pos + 16].try_into().unwrap()) as usize;
    let vtx_type = u32::from_le_bytes(skn[pos + 16..pos + 20].try_into().unwrap());
    let bbox = &skn[pos + 20..pos + 60];
    let data_off = pos + 60;
    let idx_bytes = nidx * 2;
    let vtx_bytes = nvert * vtx_size;
    if data_off + idx_bytes + vtx_bytes > skn.len() {
        return Err("SKN layout mismatch".into());
    }
    let tail = &skn[data_off + idx_bytes + vtx_bytes..];

    let last_geo = subs
        .iter()
        .rposition(|s| s.2 > 0)
        .ok_or_else(|| "SKN has no geometry submesh to trim".to_string())?;
    let (_, sv, nv, si, ni) = subs[last_geo];
    if (sv + nv) as usize != nvert || (si + ni) as usize != nidx {
        return Err("last geometry submesh not at buffer end".into());
    }
    subs[last_geo].1 = 0;
    subs[last_geo].2 = 0;
    subs[last_geo].3 = 0;
    subs[last_geo].4 = 0;

    let mut out = Vec::with_capacity(target_usz);
    out.extend_from_slice(&magic.to_le_bytes());
    out.extend_from_slice(&major.to_le_bytes());
    out.extend_from_slice(&minor.to_le_bytes());
    out.extend_from_slice(&(nsub as u32).to_le_bytes());
    for (name, sv, nv, si, ni) in &subs {
        out.extend_from_slice(name);
        out.extend_from_slice(&sv.to_le_bytes());
        out.extend_from_slice(&nv.to_le_bytes());
        out.extend_from_slice(&si.to_le_bytes());
        out.extend_from_slice(&ni.to_le_bytes());
    }
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&si.to_le_bytes());
    out.extend_from_slice(&sv.to_le_bytes());
    out.extend_from_slice(&(vtx_size as u32).to_le_bytes());
    out.extend_from_slice(&vtx_type.to_le_bytes());
    out.extend_from_slice(bbox);
    out.extend_from_slice(&skn[data_off..data_off + (si as usize) * 2]);
    out.extend_from_slice(&skn[data_off + idx_bytes..data_off + idx_bytes + (sv as usize) * vtx_size]);
    out.extend_from_slice(tail);

    if out.len() > target_usz {
        return Err(format!("SKN still {} B after trim (target {target_usz} B)", out.len()));
    }
    out.resize(target_usz, 0);
    Ok(out)
}

fn align_zstd_slot(
    payload: &[u8],
    slot: &TocEntry,
    key: &str,
    min_level: i32,
    zero_filler: bool,
) -> Result<Vec<u8>, String> {
    let budget = prefix_budget(slot.csz);
    if budget == 0 {
        return Err(format!("{key}: slot too small ({} B)", slot.csz));
    }
    let levels: Vec<i32> = if zero_filler {
        [min_level, 6, 9, 14, 19, 22]
            .into_iter()
            .filter(|&l| l >= min_level)
            .collect()
    } else {
        (min_level..=22).collect()
    };

    let mut frame = None;
    for lv in levels {
        let cand = make_frame(payload, lv)?;
        if cand.len() + 8 <= budget {
            frame = Some(cand);
            break;
        }
    }
    let frame = frame.ok_or_else(|| {
        format!("{key}: compressed payload exceeds slot budget {budget} B (csz {})", slot.csz)
    })?;

    let skip_len = (slot.csz - frame.len() - 8) as u32;
    let mut prefix = Vec::with_capacity(frame.len() + 8);
    prefix.extend_from_slice(&frame);
    prefix.extend_from_slice(&SKIP_MAGIC.to_le_bytes());
    prefix.extend_from_slice(&skip_len.to_le_bytes());

    if choose_construction(prefix.len(), slot.csz).is_none() {
        return Err(format!("{key}: no XXH3 window for csz {}", slot.csz));
    }
    let need = slot.csz - prefix.len();
    let filler = if zero_filler {
        vec![0u8; need]
    } else {
        det_filler(key, need)
    };
    let aligned = solve_xxh3_64_suffix(&prefix, slot.csz, slot.ck, &filler)?;
    if xx3(&aligned) != slot.ck {
        return Err(format!("{key}: XXH3_64 mismatch after solve"));
    }
    Ok(aligned)
}

fn align_bnk_slot(
    raw_bnk: &[u8],
    slot: &TocEntry,
    target_path: &str,
    key: &str,
) -> Result<Vec<u8>, String> {
    if raw_bnk.len() < 16 || &raw_bnk[0..4] != b"BKHD" {
        return Err(format!("{key}: invalid Wwise .bnk"));
    }
    let mut bnk = raw_bnk.to_vec();
    let bkhd_end = 8 + u32::from_le_bytes(bnk[4..8].try_into().unwrap()) as usize;
    let stem = Path::new(target_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(target_path);
    let new_id = wwise_hash(stem);
    let old_id = u32::from_le_bytes(bnk[12..16].try_into().unwrap());
    if new_id != old_id {
        bnk[12..16].copy_from_slice(&new_id.to_le_bytes());
        let _ = retarget_play_actions(&mut bnk, bkhd_end, old_id, new_id)?;
    }

    if slot.entry_type == 0 && slot.usz == slot.csz {
        let need = slot.csz.checked_sub(bnk.len()).ok_or("BNK exceeds raw slot")?;
        let block = (bkhd_end + 1023) / 1024;
        if (block + 1) * 1024 > bkhd_end + need || block >= (slot.csz - 1) / 1024 {
            return Err("no room in raw BNK slot".into());
        }
        let padded = pad_bnk_exact(&bnk, slot.csz)?;
        let out = solve_xxh3_64_at_block(&padded, slot.ck, block)?;
        if xx3(&out) != slot.ck {
            return Err("raw BNK XXH3 mismatch".into());
        }
        return Ok(out);
    }
    if slot.entry_type != 3 {
        return Err(format!("{key}: unsupported BNK slot type {}", slot.entry_type));
    }
    let padded = pad_bnk_exact(&bnk, slot.usz)?;
    align_zstd_slot(&padded, slot, key, 3, false)
}

struct ReadPackage {
    champion: Option<String>,
    mod_files: HashMap<u64, (String, Vec<u8>)>,
}

fn read_archive(path: &Path) -> Result<ReadPackage, String> {
    let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("zip {}: {e}", path.display()))?;

    let mut wad_entries: Vec<(String, Vec<u8>, Toc)> = Vec::new();
    let mut names: Vec<String> = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().map(|f| f.name().to_string()))
        .filter(|n| n.to_ascii_lowercase().ends_with(".wad.client"))
        .collect();
    names.sort();

    for name in names {
        let mut entry = zip.by_name(&name).map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        entry.read_to_end(&mut raw).map_err(|e| e.to_string())?;
        let toc = wad_toc_data(&raw)?;
        let base_name = Path::new(&name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&name)
            .to_string();
        wad_entries.push((base_name, raw, toc));
    }

    let mut champion = None;
    for (wname, _, toc) in &wad_entries {
        let stem = wname.split('.').next().unwrap_or("");
        let s0 = path_hash(&format!("data/characters/{stem}/skins/skin0.bin"));
        if toc.contains_key(&s0) {
            champion = Some(stem.to_string());
            break;
        }
    }

    let mut mod_files = HashMap::new();
    for (wname, raw, toc) in wad_entries {
        for (ph, e) in toc {
            let chunk = &raw[e.off as usize..e.off as usize + e.csz];
            let dec = if e.entry_type == 3 || e.entry_type == 4 {
                decompress(chunk)?
            } else {
                chunk.to_vec()
            };
            mod_files.insert(ph, (wname.clone(), dec));
        }
    }

    Ok(ReadPackage { champion, mod_files })
}

pub struct PatchBuilder {
    final_dir: PathBuf,
    champions_dir: PathBuf,
    global_wad: PathBuf,
    map_id: Option<u32>,
    pool: Vec<(String, u64, TocEntry)>,
    used_pool: HashSet<u64>,
    used_slots: HashSet<(String, u64)>,
    chunks_by_wad: HashMap<String, (PathBuf, Vec<(TocEntry, Vec<u8>)>)>,
    wad_cache: HashMap<String, (Toc, HashSet<u64>)>,
    game_wads: HashMap<String, PathBuf>,
    donors: WadDonors,
    pub skins: Vec<String>,
}

impl PatchBuilder {
    pub fn new(final_dir: PathBuf, map_id: Option<u32>) -> Result<Self, String> {
        let champions_dir = final_dir.join("Champions");
        let global_wad = final_dir.join("Global.wad.client");
        let global_toc = cached_toc(&global_wad)?;
        let donors = load_effective_donors();

        let mut pool = Vec::new();
        for p in &donors.global_borrow_slots {
            let ph = path_hash(p);
            if let Some(e) = global_toc.get(&ph) {
                if e.entry_type == 3 && !e.dup {
                    pool.push((p.clone(), ph, e.clone()));
                }
            }
        }

        Ok(Self {
            final_dir,
            champions_dir,
            global_wad,
            map_id,
            pool,
            used_pool: HashSet::new(),
            used_slots: HashSet::new(),
            chunks_by_wad: HashMap::new(),
            wad_cache: HashMap::new(),
            game_wads: HashMap::new(),
            donors,
            skins: Vec::new(),
        })
    }

    fn ensure_game_wads(&mut self) {
        if !self.game_wads.is_empty() {
            return;
        }
        for entry in WalkDir::new(&self.final_dir).into_iter().filter_map(Result::ok) {
            if entry.file_type().is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    if name.to_ascii_lowercase().ends_with(".wad.client") {
                        self.game_wads
                            .entry(name.to_ascii_lowercase())
                            .or_insert_with(|| entry.path().to_path_buf());
                    }
                }
            }
        }
    }

    fn wkey(p: &Path) -> String {
        p.to_string_lossy().to_ascii_lowercase()
    }

    fn slots_of(&mut self, path: &Path) -> Result<(Toc, HashSet<u64>), String> {
        let key = Self::wkey(path);
        if let Some(v) = self.wad_cache.get(&key) {
            return Ok(v.clone());
        }
        let toc = cached_toc(path)?;
        let mut counts: HashMap<u64, usize> = HashMap::new();
        for e in toc.values() {
            *counts.entry(e.off).or_insert(0) += 1;
        }
        let shared: HashSet<u64> = counts
            .into_iter()
            .filter(|&(_, c)| c > 1)
            .map(|(off, _)| off)
            .collect();
        self.wad_cache.insert(key, (toc.clone(), shared.clone()));
        Ok((toc, shared))
    }

    fn alloc_global_slot(
        pool: &[(String, u64, TocEntry)],
        used_pool: &mut HashSet<u64>,
        min_usz: usize,
        min_csz: usize,
    ) -> Result<(String, u64, TocEntry), String> {
        let mut cands: Vec<&(String, u64, TocEntry)> = pool
            .iter()
            .filter(|(_, ph, e)| {
                !used_pool.contains(ph) && e.usz >= min_usz && prefix_budget(e.csz) >= min_csz
            })
            .collect();
        cands.sort_by_key(|(_, _, e)| (e.usz, e.csz));
        let chosen = cands
            .first()
            .ok_or_else(|| format!("no free Global.wad.client slot for usz>={min_usz}, csz>={min_csz}"))?;
        used_pool.insert(chosen.1);
        Ok((*chosen).clone())
    }

    pub fn add(&mut self, package_path: &Path) -> Result<bool, String> {
        let pkg = read_archive(package_path)?;
        let label = package_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pkg")
            .to_string();

        if let Some(ref champ) = pkg.champion {
            match self.place_skin(champ, &pkg.mod_files, &label) {
                Ok(()) => {
                    self.skins.push(label);
                    return Ok(true);
                }
                Err(_) => {
                    self.place_custom_mod(&pkg.mod_files, &label)?;
                    self.skins.push(label);
                    return Ok(true);
                }
            }
        }
        self.place_custom_mod(&pkg.mod_files, &label)?;
        self.skins.push(label);
        Ok(true)
    }

    fn place_skin(
        &mut self,
        champion: &str,
        mod_files: &HashMap<u64, (String, Vec<u8>)>,
        label: &str,
    ) -> Result<(), String> {
        let champ_wad = self.champions_dir.join(format!("{champion}.wad.client"));
        if !champ_wad.is_file() {
            return Err(format!("missing {}", champ_wad.display()));
        }
        let (champ_toc, champ_shared) = self.slots_of(&champ_wad)?;
        let mut used_pool = self.used_pool.clone();
        let mut used_slots = self.used_slots.clone();
        let mut chunks: Vec<(PathBuf, TocEntry, Vec<u8>)> = Vec::new();

        let skin0_path = format!("data/characters/{}/skins/skin0.bin", champion.to_ascii_lowercase());
        let anim0_path = format!("data/characters/{}/animations/skin0.bin", champion.to_ascii_lowercase());
        let skin0_ph = path_hash(&skin0_path);
        let anim0_ph = path_hash(&anim0_path);

        let skin0_raw = &mod_files
            .get(&skin0_ph)
            .ok_or("skin0.bin missing in package")?
            .1;

        let custom_magics: &[&[u8]] = &[b"DDS ", b"TEX\0", b"r3d2Mesh", b"r3d2sklt", b"r3d2anmd", b"r3d2canm"];
        for (wname, dec) in mod_files.values() {
            if wname.to_ascii_lowercase().starts_with(&format!("{}.", champion.to_ascii_lowercase()))
                && custom_magics.iter().any(|m| dec.starts_with(m))
            {
                return Err("contains custom skin assets".into());
            }
        }

        let mut hash_to_path: HashMap<u64, String> = HashMap::new();
        hash_to_path.insert(anim0_ph, format!("DATA/Characters/{champion}/Animations/Skin0.bin"));
        let path_re = Regex::new(r"(?i)[A-Za-z0-9_/.-]{8,180}\.(?:bin|skn|skl|bnk|wpk|tex|dds)").unwrap();
        for m in path_re.find_iter(skin0_raw) {
            let s: String = m.as_bytes().iter().map(|&b| b as char).collect();
            hash_to_path.insert(path_hash(&s), s.clone());
            let low = s.to_ascii_lowercase();
            if low.contains("/vo/en_us/") {
                for &loc in VO_LOCALES {
                    let ls = low.replace("/vo/en_us/", &format!("/vo/{}/", loc.to_ascii_lowercase()));
                    hash_to_path.insert(path_hash(&ls), s.clone());
                }
            }
        }

        let mut replacements: HashMap<String, String> = HashMap::new();
        let mut banks: Vec<(String, u64, &Vec<u8>, Option<String>)> = Vec::new();
        let mut own_bins: Vec<(u64, &Vec<u8>)> = Vec::new();

        for (&ph, (wname, dec)) in mod_files {
            if ph == skin0_ph {
                continue;
            }
            if !wname.to_ascii_lowercase().starts_with(&format!("{}.", champion.to_ascii_lowercase())) {
                continue;
            }
            let orig_path = hash_to_path.get(&ph).cloned();
            if dec.starts_with(&SKN_MAGIC) {
                let slot = champ_toc.get(&ph).ok_or("SKN slot missing")?;
                let key = (Self::wkey(&champ_wad), ph);
                if used_slots.contains(&key) {
                    return Err("SKN slot already used".into());
                }
                used_slots.insert(key);
                let trimmed = trim_skn_to_fit(dec, slot.usz)?;
                let aligned = align_zstd_slot(&trimmed, slot, &format!("{champion}|skn|{ph}"), 19, false)?;
                chunks.push((champ_wad.clone(), slot.clone(), aligned));
            } else if dec.starts_with(b"PROP") && orig_path.is_none() && ph != anim0_ph && champ_toc.contains_key(&ph) {
                own_bins.push((ph, dec));
            } else if dec.starts_with(b"PROP") {
                let est = make_frame(dec, 3)?.len() + 64;
                let (gpath, gph, gslot) = Self::alloc_global_slot(&self.pool, &mut used_pool, dec.len() + 21, est)?;
                let padded = pad_prop_exact(dec, gslot.usz, 100)?;
                let aligned = align_zstd_slot(&padded, &gslot, &format!("Global|prop|{gph}"), 3, false)?;
                chunks.push((self.global_wad.clone(), gslot, aligned));
                if let Some(op) = orig_path {
                    replacements.insert(op, gpath.clone());
                }
                replacements.insert(
                    format!("DATA/Characters/{}/Animations/Skin0.bin", champion.to_ascii_lowercase()),
                    gpath,
                );
            } else if dec.starts_with(b"BKHD") {
                banks.push((wname.clone(), ph, dec, orig_path));
            }
        }

        banks.sort_by(|a, b| b.2.len().cmp(&a.2.len()));
        let skin0_lower: Vec<u8> = skin0_raw.iter().map(|b| b.to_ascii_lowercase()).collect();
        let mut moved_out: HashSet<String> = HashSet::new();
        for (_wname, _ph, dec, orig_path) in banks {
            let Some(orig_path) = orig_path else { continue };
            let mut candidates: Vec<(PathBuf, String, u64, TocEntry)> = Vec::new();

            let own_ph = path_hash(&orig_path);
            if let Some(e) = champ_toc.get(&own_ph) {
                if (e.entry_type == 3 || e.entry_type == 0)
                    && !e.dup
                    && !champ_shared.contains(&e.off)
                    && !used_slots.contains(&(Self::wkey(&champ_wad), own_ph))
                    && e.usz >= dec.len()
                {
                    candidates.push((champ_wad.clone(), orig_path.clone(), own_ph, e.clone()));
                }
            }

            for n in 0..100u32 {
                let sname = if n == 0 { "Base".to_string() } else { format!("Skin{n}") };
                for kind in ["SFX", "MUS"] {
                    let p = format!("ASSETS/Sounds/Wwise2016/SFX/Characters/{champion}/Skins/{sname}/{champion}_{sname}_{kind}_events.bnk");
                    let pl = p.to_ascii_lowercase();
                    if pl == orig_path.to_ascii_lowercase() {
                        continue;
                    }
                    let referenced = skin0_lower.windows(pl.len()).any(|w| w == pl.as_bytes());
                    if referenced && !moved_out.contains(&pl) {
                        continue;
                    }
                    let sph = path_hash(&p);
                    if let Some(e) = champ_toc.get(&sph) {
                        if e.entry_type == 3
                            && !e.dup
                            && !champ_shared.contains(&e.off)
                            && !used_slots.contains(&(Self::wkey(&champ_wad), sph))
                            && e.usz >= dec.len()
                        {
                            candidates.push((champ_wad.clone(), p, sph, e.clone()));
                        }
                    }
                }
            }

            if let Some(mid) = self.map_id {
                let map_donors: Vec<(String, String)> = match mid {
                    11 => self.donors.map11_donors.clone(),
                    12 => self.donors.map12_donors.clone(),
                    _ => Vec::new(),
                };
                for (rel, p) in &map_donors {
                    let mw = self.final_dir.join(rel);
                    if !mw.is_file() {
                        continue;
                    }
                    if let Ok((mtoc, mshared)) = self.slots_of(&mw) {
                        let sph = path_hash(p);
                        if let Some(e) = mtoc.get(&sph) {
                            if e.entry_type == 3
                                && !e.dup
                                && !mshared.contains(&e.off)
                                && !used_slots.contains(&(Self::wkey(&mw), sph))
                                && e.usz >= dec.len()
                            {
                                candidates.push((mw, p.clone(), sph, e.clone()));
                            }
                        }
                    }
                }
            }

            for (wad_path, target, sph, slot) in candidates {
                let key = format!("{}|bnk|{sph}", wad_path.file_name().and_then(|s| s.to_str()).unwrap_or("wad"));
                if let Ok(aligned) = align_bnk_slot(dec, &slot, &target, &key) {
                    used_slots.insert((Self::wkey(&wad_path), sph));
                    chunks.push((wad_path, slot, aligned));
                    if !target.eq_ignore_ascii_case(&orig_path) {
                        replacements.insert(orig_path.clone(), target);
                        moved_out.insert(orig_path.to_ascii_lowercase());
                    }
                    break;
                }
            }
        }

        let rewritten_skin0 = replace_prop_string_values(skin0_raw, &replacements)?;
        let mut hosted_parts = None;
        for n_parts in 1..=4usize {
            let Ok(parts) = split_prop(&rewritten_skin0, n_parts) else { continue };
            let snapshot = used_pool.clone();
            let mut acc_hosts = Vec::with_capacity(parts.len());
            let mut ok = true;
            for part in parts {
                let est = make_frame(&part, 3).map(|f| f.len() + 64).unwrap_or(usize::MAX);
                match Self::alloc_global_slot(&self.pool, &mut used_pool, part.len() + 21, est) {
                    Ok((gp, gph, gs)) => acc_hosts.push((part, gp, gph, gs)),
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                hosted_parts = Some(acc_hosts);
                break;
            }
            used_pool = snapshot;
        }
        let hosted_parts = hosted_parts.ok_or("skin0.bin does not fit Global.wad.client slots")?;

        let mut links = Vec::with_capacity(hosted_parts.len());
        for (i, (part, gpath, gph, gslot)) in hosted_parts.into_iter().enumerate() {
            let padded = pad_prop_exact(&part, gslot.usz, 100 + (i as u32) * 16)?;
            let aligned = align_zstd_slot(&padded, &gslot, &format!("Global|skin0|{gph}"), 3, false)?;
            chunks.push((self.global_wad.clone(), gslot, aligned));
            links.push(gpath);
        }

        let champ_s0 = champ_toc.get(&skin0_ph).ok_or("champion skin0 slot missing")?;
        if used_slots.contains(&(Self::wkey(&champ_wad), skin0_ph)) {
            return Err("champion skin0 slot already taken".into());
        }
        used_slots.insert((Self::wkey(&champ_wad), skin0_ph));
        let mut stub = Vec::new();
        stub.extend_from_slice(b"PROP");
        stub.extend_from_slice(&3u32.to_le_bytes());
        stub.extend_from_slice(&(links.len() as u32).to_le_bytes());
        for link in &links {
            let lb = link.as_bytes();
            stub.extend_from_slice(&(lb.len() as u16).to_le_bytes());
            stub.extend_from_slice(lb);
        }
        stub.extend_from_slice(&0u32.to_le_bytes());
        let padded_stub = pad_prop_exact(&stub, champ_s0.usz, 200)?;
        let aligned_stub = align_zstd_slot(&padded_stub, champ_s0, &format!("{champion}|stub|{skin0_ph}"), 3, false)?;
        chunks.push((champ_wad.clone(), champ_s0.clone(), aligned_stub));

        for (ph, dec) in own_bins {
            if let Some(slot) = champ_toc.get(&ph) {
                if !used_slots.contains(&(Self::wkey(&champ_wad), ph)) && slot.entry_type == 3 {
                    if let Ok(padded) = pad_prop_exact(dec, slot.usz, 300) {
                        if let Ok(aligned) = align_zstd_slot(&padded, slot, &format!("{champion}|bin|{ph}"), 3, false) {
                            used_slots.insert((Self::wkey(&champ_wad), ph));
                            chunks.push((champ_wad.clone(), slot.clone(), aligned));
                        }
                    }
                }
            }
        }

        for (wpath, slot, data) in chunks {
            self.chunks_by_wad
                .entry(Self::wkey(&wpath))
                .or_insert_with(|| (wpath, Vec::new()))
                .1
                .push((slot, data));
        }
        self.used_pool = used_pool;
        self.used_slots = used_slots;
        let _ = label;
        Ok(())
    }

    fn place_custom_mod(
        &mut self,
        mod_files: &HashMap<u64, (String, Vec<u8>)>,
        label: &str,
    ) -> Result<(), String> {
        self.ensure_game_wads();
        let mut placed_any = false;
        for (&ph, (wname, dec)) in mod_files {
            let Some(game_wad) = self.game_wads.get(&wname.to_ascii_lowercase()).cloned() else {
                continue;
            };
            let (toc, shared) = self.slots_of(&game_wad)?;
            let Some(slot) = toc.get(&ph).cloned() else { continue };
            let wkey = Self::wkey(&game_wad);
            if slot.dup || shared.contains(&slot.off) || self.used_slots.contains(&(wkey.clone(), ph)) {
                continue;
            }
            let key = format!("{label}|{ph:016x}");
            let aligned = if dec.starts_with(b"PROP") && slot.entry_type == 3 {
                pad_prop_exact(dec, slot.usz, 400)
                    .and_then(|p| align_zstd_slot(&p, &slot, &key, 3, true))
            } else if dec.starts_with(b"BKHD") {
                align_bnk_slot(dec, &slot, &format!("{ph:016x}.bnk"), &key)
            } else if dec.starts_with(b"TEX\0") && slot.entry_type == 3 {
                let candidate = bgra_tex_as_dxt5(dec, None).unwrap_or_else(|| dec.clone());
                if candidate.len() <= slot.usz {
                    let mut padded = candidate;
                    padded.resize(slot.usz, 0);
                    align_zstd_slot(&padded, &slot, &key, 3, true)
                } else {
                    Err("TEX too large for slot".into())
                }
            } else if slot.entry_type == 3 && dec.len() <= slot.usz {
                let mut padded = dec.clone();
                padded.resize(slot.usz, 0);
                align_zstd_slot(&padded, &slot, &key, 3, true)
            } else if slot.entry_type == 0 && slot.usz == slot.csz && dec.len() + 2048 <= slot.csz {
                let filler = vec![0u8; slot.csz - dec.len()];
                solve_xxh3_64_suffix(dec, slot.csz, slot.ck, &filler)
            } else {
                Err("slot incompatible".into())
            };

            if let Ok(data) = aligned {
                self.used_slots.insert((wkey.clone(), ph));
                self.chunks_by_wad
                    .entry(wkey)
                    .or_insert_with(|| (game_wad, Vec::new()))
                    .1
                    .push((slot, data));
                placed_any = true;
            }
        }
        if !placed_any {
            return Err(format!("{label}: no compatible slots could be placed"));
        }
        Ok(())
    }

    pub fn build(self) -> Result<Patch, String> {
        let global_key = Self::wkey(&self.global_wad);
        let champs_prefix = format!("{}\\", Self::wkey(&self.champions_dir));

        let mut ordered: Vec<(PathBuf, Vec<(TocEntry, Vec<u8>)>)> =
            self.chunks_by_wad.into_values().collect();
        ordered.sort_by_key(|(path, _)| {
            let k = Self::wkey(path);
            let tier = if k == global_key {
                0u8
            } else if k.starts_with(&champs_prefix) {
                2u8
            } else {
                1u8
            };
            (tier, k)
        });

        let mut wads = Vec::with_capacity(ordered.len());
        for (src, mut rows) in ordered {
            let (head, toc) = read_head_and_toc(&src)?;
            let mut combined = Vec::with_capacity(head.len() + toc.len());
            combined.extend_from_slice(&head);
            combined.extend_from_slice(&toc);
            let toc_sha256 = sha256_hex(&combined);
            let size = std::fs::metadata(&src).map_err(|e| e.to_string())?.len();

            rows.sort_by_key(|(s, _)| s.off);
            for pair in rows.windows(2) {
                if pair[0].0.off + pair[0].0.csz as u64 > pair[1].0.off {
                    return Err(format!("{}: overlapping chunks", src.display()));
                }
            }

            let mut f = File::open(&src).map_err(|e| e.to_string())?;
            let mut slots = Vec::with_capacity(rows.len());
            for (slot, data) in rows {
                if data.len() != slot.csz || xx3(&data) != slot.ck {
                    return Err(format!("{}: chunk checksum mismatch", src.display()));
                }
                let mut orig = vec![0u8; slot.csz];
                f.seek(SeekFrom::Start(slot.off)).map_err(|e| e.to_string())?;
                f.read_exact(&mut orig).map_err(|e| e.to_string())?;
                if xx3(&orig) != slot.ck {
                    return Err(format!("{}: original slot checksum mismatch", src.display()));
                }
                if orig == data || holds_patch(&orig) {
                    return Err(format!("{}: game file still holds an un-restored patch", src.display()));
                }
                slots.push(SlotPatch {
                    off: slot.off,
                    csz: slot.csz,
                    orig_digest: content_digest(&orig),
                    new_digest: content_digest(&data),
                    data,
                    orig: Some(orig),
                });
            }
            wads.push(WadPatch {
                game: src,
                size,
                toc_sha256,
                slots,
            });
        }

        Ok(Patch {
            wads,
            skins: self.skins,
            final_dir: self.final_dir,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_patch_builder_finds_global_borrow_slots_when_lol_installed() {
        let final_dir = PathBuf::from(r"C:\Riot Games\League of Legends\Game\DATA\FINAL");
        if !final_dir.join("Global.wad.client").is_file() {
            return;
        }
        let builder = PatchBuilder::new(final_dir, Some(11)).expect("PatchBuilder::new failed");
        assert!(
            !builder.pool.is_empty(),
            "GLOBAL_BORROW_SLOTS pool must not be empty in Global.wad.client"
        );
    }

    #[test]
    fn test_patch_builder_builds_cached_skin_readonly() {
        let final_dir = PathBuf::from(r"C:\Riot Games\League of Legends\Game\DATA\FINAL");
        let local_app_data = match std::env::var_os("LOCALAPPDATA") {
            Some(v) => PathBuf::from(v),
            None => return,
        };
        let fantome = local_app_data
            .join("EAsy")
            .join("engine")
            .join("skins")
            .join("142")
            .join("142045")
            .join("142045.fantome");
        if !final_dir.join("Global.wad.client").is_file() || !fantome.is_file() {
            return;
        }
        let t0 = std::time::Instant::now();
        let mut builder = PatchBuilder::new(final_dir, Some(12)).expect("PatchBuilder::new failed");
        builder.add(&fantome).expect("PatchBuilder::add failed");
        let patch = builder.build().expect("PatchBuilder::build failed");
        let elapsed_ms = t0.elapsed().as_millis();
        println!(
            "[WADALIGN-TEST] Built 142045.fantome patch in {elapsed_ms} ms ({} wads, skins={:?})",
            patch.wads.len(),
            patch.skins
        );
        assert!(patch.wads.len() >= 2, "expected at least 2 patched WADs");
        assert!(!patch.skins.is_empty(), "expected non-empty skins list");
    }
}
