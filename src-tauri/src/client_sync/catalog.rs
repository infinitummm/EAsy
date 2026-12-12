//! Resolves local archives (official skins, chromas, special forms, classic)
//! and custom mods under `%LOCALAPPDATA%\EAsy\engine`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use walkdir::WalkDir;

use super::config::{classic_dir, mods_dir, skins_dir};

pub const MOD_CATEGORIES: &[&str] = &[
    "skins",
    "maps",
    "fonts",
    "announcers",
    "ui",
    "voiceover",
    "loading_screen",
    "vfx",
    "sfx",
    "others",
];

pub const CLASSIC_SKIN_OFFSET: u32 = 60_000;

/// Maps special form IDs to their base skin folder ID.
pub fn form_parent_skin_id(skin_id: u32) -> Option<u32> {
    match skin_id {
        99991..=99999 => Some(99007),
        82998..=82999 => Some(82054),
        25999 => Some(25080),
        875998..=875999 => Some(875066),
        147002..=147003 => Some(147001),
        21997..=21999 => Some(21016),
        _ => None,
    }
}

pub fn is_default_skin(skin_id: u32) -> bool {
    skin_id % 1000 == 0
}

fn find_archive_in_dir(dir: &Path, stem: &str) -> Option<PathBuf> {
    for ext in ["fantome", "zip"] {
        let cand = dir.join(format!("{stem}.{ext}"));
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Resolves a skin/chroma/form ID to its local `.fantome` or `.zip` archive.
pub fn resolve_archive(champion_id: u32, skin_id: u32, is_classic: bool) -> Option<PathBuf> {
    if is_classic {
        let base_id = skin_id.checked_sub(CLASSIC_SKIN_OFFSET).unwrap_or(skin_id);
        let cdir = classic_dir().join(champion_id.to_string()).join(base_id.to_string());
        if let Some(p) = find_archive_in_dir(&cdir, &base_id.to_string()) {
            return Some(p);
        }
    }

    let champ_root = skins_dir().join(champion_id.to_string());
    let skin_str = skin_id.to_string();

    if let Some(p) = find_archive_in_dir(&champ_root.join(&skin_str), &skin_str) {
        return Some(p);
    }

    if let Some(parent) = form_parent_skin_id(skin_id) {
        let fdir = champ_root.join(parent.to_string()).join(&skin_str);
        if let Some(p) = find_archive_in_dir(&fdir, &skin_str) {
            return Some(p);
        }
    }

    if let Ok(entries) = fs::read_dir(&champ_root) {
        for entry in entries.flatten() {
            let sub = entry.path().join(&skin_str);
            if sub.is_dir() {
                if let Some(p) = find_archive_in_dir(&sub, &skin_str) {
                    return Some(p);
                }
            }
        }
    }

    None
}

pub fn resolve_preview_png(champion_id: &str, skin_id: &str, chroma_id: &str) -> Option<PathBuf> {
    let base = skins_dir().join(champion_id).join(skin_id);
    let cand = if chroma_id == skin_id {
        base.join(format!("{skin_id}.png"))
    } else {
        base.join(chroma_id).join(format!("{chroma_id}.png"))
    };
    if cand.is_file() { Some(cand) } else { None }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedMod {
    pub id: String,
    pub name: String,
    pub path: String,
    pub updated_at: u64,
    pub needs_refresh: bool,
}

pub fn list_category_mods(category: &str) -> Vec<ListedMod> {
    let root = mods_dir();
    let cat_dir = root.join(category);
    if !cat_dir.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for entry in WalkDir::new(&cat_dir).max_depth(3).into_iter().filter_map(Result::ok) {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "fantome" | "zip") {
            continue;
        }
        let Ok(rel) = path.strip_prefix(&root) else { continue };
        let id = rel.to_string_lossy().replace('\\', "/");
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&id)
            .to_string();
        let updated_at = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        out.push(ListedMod {
            id: id.clone(),
            name,
            path: id,
            updated_at,
            needs_refresh: false,
        });
    }
    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    out
}

pub fn resolve_safe_mod_path(relative_id: &str) -> Option<PathBuf> {
    let cleaned = relative_id.trim().replace('\\', "/");
    if cleaned.is_empty() || cleaned.starts_with('/') || cleaned.contains("..") || cleaned.contains(':') {
        return None;
    }
    let root = mods_dir();
    let full = root.join(&cleaned);
    if full.is_file() { Some(full) } else { None }
}
