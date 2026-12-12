//! Atomic WAD patching and crash-safe restoration (`applied.json` v2).

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::build::Patch;
use super::wad::{content_digest, head_and_toc_of, read_head_and_toc, sha256_hex};

const STATE_VERSION: u32 = 2;
const STATE_JSON: &str = "applied.json";
const STATE_BIN: &str = "applied.bin";
const LOCK_RETRY_MS: u64 = 250;

#[derive(Debug, Serialize, Deserialize)]
struct AppliedSlot {
    off: u64,
    csz: usize,
    orig_digest: String,
    new_digest: String,
    orig_at: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct AppliedWad {
    game: String,
    size: u64,
    toc_sha256: String,
    rel: Option<String>,
    slots: Vec<AppliedSlot>,
}

#[derive(Debug, Serialize, Deserialize)]
struct AppliedState {
    version: u32,
    bin_digest: String,
    skins: Vec<String>,
    final_dir: String,
    applied_at: f64,
    wads: Vec<AppliedWad>,
}

fn write_durably(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(data).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn open_rw(path: &Path, timeout: Duration) -> Result<File, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(f) => return Ok(f),
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(LOCK_RETRY_MS));
            }
            Err(e) => return Err(format!("{} is locked: {e}", path.display())),
        }
    }
}

fn toc_id(path: &Path) -> Result<String, String> {
    let (h, t) = read_head_and_toc(path)?;
    let mut all = Vec::with_capacity(h.len() + t.len());
    all.extend_from_slice(&h);
    all.extend_from_slice(&t);
    Ok(sha256_hex(&all))
}

pub struct PatchStore {
    state_dir: PathBuf,
    lock: Mutex<()>,
}

impl PatchStore {
    pub fn new(state_dir: PathBuf) -> Self {
        Self {
            state_dir,
            lock: Mutex::new(()),
        }
    }

    fn json_path(&self) -> PathBuf {
        self.state_dir.join(STATE_JSON)
    }

    fn bin_path(&self) -> PathBuf {
        self.state_dir.join(STATE_BIN)
    }

    pub fn is_applied(&self) -> bool {
        self.json_path().exists()
    }

    pub fn apply(&self, patch: &Patch, lock_timeout: Duration) -> Result<(), String> {
        let _guard = self.lock.lock().map_err(|_| "PatchStore lock poisoned")?;
        if self.is_applied() {
            return Err("a patch is already applied: restore it first".into());
        }

        let mut opened_files: Vec<File> = Vec::with_capacity(patch.wads.len());
        let mut state_wads: Vec<AppliedWad> = Vec::with_capacity(patch.wads.len());
        let mut originals: Vec<u8> = Vec::new();

        for w in &patch.wads {
            let name = w.game.file_name().and_then(|s| s.to_str()).unwrap_or("wad");
            let mut f = open_rw(&w.game, lock_timeout)?;
            let meta = f.metadata().map_err(|e| e.to_string())?;
            let (h, t) = head_and_toc_of(&mut f, name)?;
            let mut combined = Vec::with_capacity(h.len() + t.len());
            combined.extend_from_slice(&h);
            combined.extend_from_slice(&t);
            if meta.len() != w.size || sha256_hex(&combined) != w.toc_sha256 {
                return Err(format!("{name}: game WAD changed since patch build"));
            }

            let mut rows = Vec::with_capacity(w.slots.len());
            for s in &w.slots {
                let mut cur = vec![0u8; s.csz];
                f.seek(SeekFrom::Start(s.off)).map_err(|e| e.to_string())?;
                f.read_exact(&mut cur).map_err(|e| e.to_string())?;
                if content_digest(&cur) != s.orig_digest {
                    return Err(format!("{name}: slot at {} modified externally", s.off));
                }
                let orig_at = originals.len();
                originals.extend_from_slice(&cur);
                rows.push(AppliedSlot {
                    off: s.off,
                    csz: s.csz,
                    orig_digest: s.orig_digest.clone(),
                    new_digest: s.new_digest.clone(),
                    orig_at,
                });
            }
            let rel = w
                .game
                .strip_prefix(&patch.final_dir)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"));
            state_wads.push(AppliedWad {
                game: w.game.to_string_lossy().to_string(),
                size: w.size,
                toc_sha256: w.toc_sha256.clone(),
                rel,
                slots: rows,
            });
            opened_files.push(f);
        }

        let now_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let state = AppliedState {
            version: STATE_VERSION,
            bin_digest: content_digest(&originals),
            skins: patch.skins.clone(),
            final_dir: patch.final_dir.to_string_lossy().to_string(),
            applied_at: now_s,
            wads: state_wads,
        };
        let state_bytes = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
        write_durably(&self.bin_path(), &originals)?;
        write_durably(&self.json_path(), &state_bytes)?;

        for (w, mut f) in patch.wads.iter().zip(opened_files.into_iter()) {
            for s in &w.slots {
                if let Err(e) = f
                    .seek(SeekFrom::Start(s.off))
                    .and_then(|_| f.write_all(&s.data))
                {
                    drop(f);
                    let _ = self.restore_inner(Duration::from_secs(10), Some(&patch.final_dir));
                    return Err(format!("write patch failed: {e}"));
                }
            }
        }
        Ok(())
    }

    pub fn restore(&self, lock_timeout: Duration, final_dir: Option<&Path>) -> Result<bool, String> {
        let _guard = self.lock.lock().map_err(|_| "PatchStore lock poisoned")?;
        self.restore_inner(lock_timeout, final_dir)
    }

    fn restore_inner(&self, lock_timeout: Duration, final_dir: Option<&Path>) -> Result<bool, String> {
        if !self.is_applied() {
            return Ok(true);
        }
        let json_bytes = match fs::read(self.json_path()) {
            Ok(b) => b,
            Err(_) => return Ok(true),
        };
        let originals = fs::read(self.bin_path()).map_err(|e| {
            self.discard();
            format!("applied.bin missing: {e}")
        })?;
        let mut state: AppliedState = serde_json::from_slice(&json_bytes).map_err(|e| {
            self.discard();
            format!("applied.json corrupt: {e}")
        })?;
        if content_digest(&originals) != state.bin_digest {
            self.discard();
            return Err("saved original bytes digest mismatch".into());
        }

        for i in (0..state.wads.len()).rev() {
            let w = &state.wads[i];
            let mut target = PathBuf::from(&w.game);
            if !target.is_file() {
                if let (Some(fd), Some(rel)) = (final_dir, &w.rel) {
                    let moved = fd.join(rel);
                    if moved.is_file() {
                        target = moved;
                    }
                }
            }
            if !target.exists() {
                continue;
            }
            let cur_size = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
            if cur_size != w.size || toc_id(&target).ok().as_deref() != Some(w.toc_sha256.as_str()) {
                continue;
            }

            let res: Result<(), String> = (|| {
                let mut f = open_rw(&target, lock_timeout)?;
                for s in &w.slots {
                    let orig = &originals[s.orig_at..s.orig_at + s.csz];
                    let mut cur = vec![0u8; s.csz];
                    f.seek(SeekFrom::Start(s.off)).map_err(|e| e.to_string())?;
                    f.read_exact(&mut cur).map_err(|e| e.to_string())?;
                    if content_digest(&cur) == s.orig_digest {
                        continue;
                    }
                    f.seek(SeekFrom::Start(s.off)).map_err(|e| e.to_string())?;
                    f.write_all(orig).map_err(|e| e.to_string())?;
                }
                f.sync_all().map_err(|e| e.to_string())?;
                Ok(())
            })();

            if res.is_err() {
                state.wads.truncate(i + 1);
                if let Ok(updated) = serde_json::to_vec_pretty(&state) {
                    let _ = write_durably(&self.json_path(), &updated);
                }
                return Ok(false);
            }
        }

        self.discard();
        Ok(true)
    }

    pub fn discard(&self) {
        let _ = fs::remove_file(self.json_path());
        let _ = fs::remove_file(self.bin_path());
    }
}
