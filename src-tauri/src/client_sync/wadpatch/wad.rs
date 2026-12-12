//! WAD v3 archive parser, zstd compression/frame inspection, and XXH3/XXH64 helpers.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use sha2::{Digest, Sha256};
use xxhash_rust::xxh3::{xxh3_128_with_seed, xxh3_64};
use xxhash_rust::xxh64::xxh64;

use super::xxh3_align::tail_plan;

pub const HEADER_SIZE: usize = 272;
pub const ENTRY_SIZE: usize = 32;
pub const SKIP_MAGIC: u32 = 0x184D_2A50;
const DIGEST_SEED: u64 = 0x526F_7365;
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

#[derive(Debug, Clone)]
pub struct TocEntry {
    pub path_hash: u64,
    pub off: u64,
    pub csz: usize,
    pub usz: usize,
    pub entry_type: u8,
    pub dup: bool,
    pub ck: u64,
}

pub type Toc = HashMap<u64, TocEntry>;

#[inline]
pub fn xx3(data: &[u8]) -> u64 {
    xxh3_64(data)
}

#[inline]
pub fn content_digest(data: &[u8]) -> String {
    let h = xxh3_128_with_seed(data, DIGEST_SEED);
    format!("{h:032x}")
}

#[inline]
pub fn path_hash(path: &str) -> u64 {
    let lower = path.to_ascii_lowercase();
    xxh64(lower.as_bytes(), 0)
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

pub fn decompress(buf: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut decoder = zstd::stream::read::Decoder::new(buf)
        .map_err(|e| format!("zstd init failed: {e}"))?;
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("zstd decompress failed: {e}"))?;
    Ok(out)
}

pub fn zstd_frame_end(chunk: &[u8]) -> Option<usize> {
    let n = chunk.len();
    if n < 6 || chunk[..4] != ZSTD_MAGIC {
        return None;
    }
    let desc = chunk[4];
    if desc & 0x08 != 0 {
        return None;
    }
    let single_segment = (desc & 0x20) != 0;
    let dict_bytes = [0usize, 1, 2, 4][(desc & 3) as usize];
    let fcs_bytes = [if single_segment { 1usize } else { 0 }, 2, 4, 8][(desc >> 6) as usize];
    let mut at = 5 + if single_segment { 0 } else { 1 } + dict_bytes + fcs_bytes;

    loop {
        if at + 3 > n {
            return None;
        }
        let header = (chunk[at] as usize)
            | ((chunk[at + 1] as usize) << 8)
            | ((chunk[at + 2] as usize) << 16);
        let kind = (header >> 1) & 3;
        if kind == 3 {
            return None;
        }
        let block_size = if kind == 1 { 1 } else { header >> 3 };
        at += 3 + block_size;
        if (header & 1) != 0 {
            break;
        }
    }
    if (desc & 0x04) != 0 {
        at += 4;
    }
    if at <= n { Some(at) } else { None }
}

pub fn holds_patch(chunk: &[u8]) -> bool {
    let Some(end) = zstd_frame_end(chunk) else {
        return false;
    };
    if chunk.len() - end < 8 {
        return false;
    }
    let magic = u32::from_le_bytes(chunk[end..end + 4].try_into().unwrap());
    let payload_len = u32::from_le_bytes(chunk[end + 4..end + 8].try_into().unwrap()) as usize;
    magic == SKIP_MAGIC && end + 8 + payload_len == chunk.len()
}

pub fn make_frame(data: &[u8], level: i32) -> Result<Vec<u8>, String> {
    let mut enc = zstd::stream::write::Encoder::new(Vec::new(), level)
        .map_err(|e| format!("zstd encoder init: {e}"))?;
    enc.include_checksum(false).ok();
    enc.set_pledged_src_size(Some(data.len() as u64)).ok();
    std::io::Write::write_all(&mut enc, data).map_err(|e| format!("zstd write: {e}"))?;
    enc.finish().map_err(|e| format!("zstd finish: {e}"))
}

pub fn det_filler(key: &str, n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n + 32);
    let mut i = 0u64;
    while out.len() < n {
        let mut h = Sha256::new();
        h.update(format!("{key}|{i}").as_bytes());
        out.extend_from_slice(&h.finalize());
        i += 1;
    }
    out.truncate(n);
    out
}

pub fn prefix_budget(csz: usize) -> usize {
    if csz <= 240 {
        return 0;
    }
    let nb_blocks = (csz - 1) / 1024;
    let last_start = nb_blocks * 1024;
    let mut tail = 0usize;
    if tail_plan(csz, last_start, 1).is_some() {
        let (mut lo, mut hi) = (1usize, csz);
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if tail_plan(csz, last_start, mid).is_some() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        tail = lo;
    }
    let mut block = 0usize;
    if nb_blocks >= 1 {
        let base = (nb_blocks - 1) * 1024;
        if csz >= base + 80 {
            let max_s = (csz - base - 80) / 64;
            if max_s >= 1 {
                let mut s0 = 14usize.min(max_s - 1);
                s0 -= s0 % 2;
                block = base + s0 * 64;
            }
        }
    }
    let last32 = if (csz - 1) % 64 >= 31 { csz - 32 } else { 0 };
    tail.max(block).max(last32)
}

fn parse_toc(toc_bytes: &[u8], count: usize) -> Toc {
    let mut map = HashMap::with_capacity(count);
    for i in 0..count {
        let o = i * ENTRY_SIZE;
        let ph = u64::from_le_bytes(toc_bytes[o..o + 8].try_into().unwrap());
        let off = u32::from_le_bytes(toc_bytes[o + 8..o + 12].try_into().unwrap()) as u64;
        let csz = u32::from_le_bytes(toc_bytes[o + 12..o + 16].try_into().unwrap()) as usize;
        let usz = u32::from_le_bytes(toc_bytes[o + 16..o + 20].try_into().unwrap()) as usize;
        let entry_type = toc_bytes[o + 20] & 0x0F;
        let dup = toc_bytes[o + 21] != 0;
        let ck = u64::from_le_bytes(toc_bytes[o + 24..o + 32].try_into().unwrap());
        map.insert(
            ph,
            TocEntry {
                path_hash: ph,
                off,
                csz,
                usz,
                entry_type,
                dup,
                ck,
            },
        );
    }
    map
}

pub fn wad_toc_data(data: &[u8]) -> Result<Toc, String> {
    if data.len() < HEADER_SIZE || &data[0..2] != b"RW" {
        return Err("not a RW WAD archive".into());
    }
    let count = u32::from_le_bytes(data[268..272].try_into().unwrap()) as usize;
    let end = HEADER_SIZE + count * ENTRY_SIZE;
    if data.len() < end {
        return Err("truncated WAD TOC".into());
    }
    Ok(parse_toc(&data[HEADER_SIZE..end], count))
}

pub fn head_and_toc_of(file: &mut File, name: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("{name}: seek 0 failed: {e}"))?;
    let mut head = vec![0u8; HEADER_SIZE];
    file.read_exact(&mut head)
        .map_err(|e| format!("{name}: header read failed: {e}"))?;
    if &head[0..2] != b"RW" {
        return Err(format!("{name}: not a RW archive"));
    }
    let count = u32::from_le_bytes(head[268..272].try_into().unwrap()) as usize;
    let mut toc = vec![0u8; count * ENTRY_SIZE];
    file.read_exact(&mut toc)
        .map_err(|e| format!("{name}: TOC read failed: {e}"))?;
    Ok((head, toc))
}

pub fn read_head_and_toc(path: &Path) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut f = File::open(path).map_err(|e| format!("{}: open failed: {e}", path.display()))?;
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("wad");
    head_and_toc_of(&mut f, name)
}

static TOC_CACHE: OnceLock<Mutex<HashMap<String, ([u8; 32], Toc)>>> = OnceLock::new();

pub fn cached_toc(path: &Path) -> Result<Toc, String> {
    let key = path.to_string_lossy().to_ascii_lowercase();
    let (head, raw) = read_head_and_toc(path)?;
    let mut h = Sha256::new();
    h.update(&head);
    h.update(&raw);
    let stamp: [u8; 32] = h.finalize().into();

    let cache = TOC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((old_stamp, toc)) = guard.get(&key) {
            if *old_stamp == stamp {
                return Ok(toc.clone());
            }
        }
    }
    let count = u32::from_le_bytes(head[268..272].try_into().unwrap()) as usize;
    let toc = parse_toc(&raw, count);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 24 {
            guard.clear();
        }
        guard.insert(key, (stamp, toc.clone()));
    }
    Ok(toc)
}
