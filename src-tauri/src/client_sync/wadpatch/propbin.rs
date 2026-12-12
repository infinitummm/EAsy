//! Minimal, exact reader/writer for League of Legends PROP v3 binary files.

use std::collections::HashMap;

const PROP_MAGIC: &[u8; 4] = b"PROP";
const VERSION: u32 = 3;
const STRING_TYPE: u8 = 16;
const DUMMY_CLASS_HASH: u32 = 0x45CD_899F;
const DUMMY_FIELD_HASH: u32 = 0xECF1_C6BC;
const DUMMY_PATH_BASE: u32 = 0x7F9A_0001;
const DUMMY_STRING_MAX: usize = 65_500;

#[derive(Debug, Clone)]
pub struct PropBin {
    pub version: u32,
    pub dependencies: Vec<Vec<u8>>,
    pub classes: Vec<u32>,
    pub objects: Vec<Vec<u8>>,
}

impl PropBin {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < 12 || &data[0..4] != PROP_MAGIC {
            return Err("not a PROP file".into());
        }
        let version = u32::from_le_bytes(data[4..8].try_into().unwrap());
        let dep_count = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
        if version != VERSION {
            return Err(format!("unsupported PROP version {version}"));
        }
        let mut pos = 12usize;
        let mut dependencies = Vec::with_capacity(dep_count);
        for _ in 0..dep_count {
            if pos + 2 > data.len() {
                return Err("truncated dependency length".into());
            }
            let n = u16::from_le_bytes(data[pos..pos + 2].try_into().unwrap()) as usize;
            pos += 2;
            if pos + n > data.len() {
                return Err("truncated dependency string".into());
            }
            dependencies.push(data[pos..pos + n].to_vec());
            pos += n;
        }
        if pos + 4 > data.len() {
            return Err("truncated object count".into());
        }
        let obj_count = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        if obj_count > 100_000 {
            return Err(format!("implausible object count {obj_count}"));
        }
        if pos + 4 * obj_count > data.len() {
            return Err("truncated class hash table".into());
        }
        let mut classes = Vec::with_capacity(obj_count);
        for _ in 0..obj_count {
            classes.push(u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()));
            pos += 4;
        }
        let mut objects = Vec::with_capacity(obj_count);
        for i in 0..obj_count {
            if pos + 4 > data.len() {
                return Err(format!("truncated object {i} size"));
            }
            let size = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            if size < 6 || pos + size > data.len() {
                return Err(format!("object {i} size {size} invalid"));
            }
            let blob = data[pos..pos + size].to_vec();
            let prop_count = u16::from_le_bytes(blob[4..6].try_into().unwrap());
            if prop_count > 10_000 {
                return Err(format!("object {i} has implausible prop count"));
            }
            objects.push(blob);
            pos += size;
        }
        if pos != data.len() {
            return Err(format!("{} trailing bytes in PROP", data.len() - pos));
        }
        Ok(Self {
            version,
            dependencies,
            classes,
            objects,
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        if self.classes.len() != self.objects.len() {
            return Err("class/object count mismatch".into());
        }
        let mut out = Vec::new();
        out.extend_from_slice(PROP_MAGIC);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&(self.dependencies.len() as u32).to_le_bytes());
        for dep in &self.dependencies {
            out.extend_from_slice(&(dep.len() as u16).to_le_bytes());
            out.extend_from_slice(dep);
        }
        out.extend_from_slice(&(self.classes.len() as u32).to_le_bytes());
        for c in &self.classes {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for blob in &self.objects {
            out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
            out.extend_from_slice(blob);
        }
        Ok(out)
    }

    pub fn append_dummy(&mut self, string_len: usize, path_index: u32) -> Result<(), String> {
        if string_len > DUMMY_STRING_MAX {
            return Err(format!("dummy string len {string_len} out of range"));
        }
        let ph = DUMMY_PATH_BASE.wrapping_add(path_index);
        let mut blob = Vec::with_capacity(13 + string_len);
        blob.extend_from_slice(&ph.to_le_bytes());
        blob.extend_from_slice(&1u16.to_le_bytes());
        blob.extend_from_slice(&DUMMY_FIELD_HASH.to_le_bytes());
        blob.push(STRING_TYPE);
        blob.extend_from_slice(&(string_len as u16).to_le_bytes());
        blob.resize(blob.len() + string_len, b'a');
        self.objects.push(blob);
        self.classes.push(DUMMY_CLASS_HASH);
        Ok(())
    }
}

#[inline]
pub const fn dummy_entry_cost(string_len: usize) -> usize {
    4 + 4 + 4 + 2 + 5 + 2 + string_len
}

pub fn pad_prop_exact(raw_bin: &[u8], target_size: usize, dummy_index: u32) -> Result<Vec<u8>, String> {
    if raw_bin.len() == target_size {
        return Ok(raw_bin.to_vec());
    }
    if raw_bin.len() > target_size {
        return Err(format!(
            "PROP bin ({} B) exceeds slot usz ({target_size} B)",
            raw_bin.len()
        ));
    }
    let mut pb = PropBin::parse(raw_bin)?;
    let need = target_size - pb.to_bytes()?.len();
    let overhead = dummy_entry_cost(0);
    if need < overhead {
        return Err(format!("PROP bin needs {need} B pad (min dummy {overhead} B)"));
    }
    let max_per = overhead + DUMMY_STRING_MAX;
    let k = (need + max_per - 1) / max_per;
    let mut rem = need - overhead * k;
    for i in 0..k {
        let slen = DUMMY_STRING_MAX.min(rem);
        rem -= slen;
        pb.append_dummy(slen, dummy_index + i as u32)?;
    }
    let out = pb.to_bytes()?;
    if out.len() != target_size {
        return Err(format!("padded PROP is {} B, expected {target_size} B", out.len()));
    }
    PropBin::parse(&out)?;
    Ok(out)
}

pub fn split_prop(raw_bin: &[u8], parts: usize) -> Result<Vec<Vec<u8>>, String> {
    if parts == 1 {
        return Ok(vec![raw_bin.to_vec()]);
    }
    let pb = PropBin::parse(raw_bin)?;
    if pb.objects.len() < parts {
        return Err(format!("{} objects cannot split into {parts}", pb.objects.len()));
    }
    let sizes: Vec<usize> = pb.objects.iter().map(|o| o.len() + 8).collect();
    let total: usize = sizes.iter().sum();
    let mut cuts = vec![0usize];
    let mut run = 0usize;
    let mut k = 1usize;
    for (i, &s) in sizes.iter().enumerate() {
        if k < parts && run * parts >= total * k && i > *cuts.last().unwrap() {
            cuts.push(i);
            k += 1;
        }
        run += s;
    }
    while cuts.len() < parts {
        let prev = *cuts.last().unwrap();
        cuts.push((prev + 1).max(pb.objects.len() - (parts - cuts.len())));
    }
    cuts.push(pb.objects.len());

    let mut out = Vec::with_capacity(parts);
    for (n, w) in cuts.windows(2).enumerate() {
        let part = PropBin {
            version: pb.version,
            dependencies: if n == 0 { pb.dependencies.clone() } else { Vec::new() },
            classes: pb.classes[w[0]..w[1]].to_vec(),
            objects: pb.objects[w[0]..w[1]].to_vec(),
        };
        out.push(part.to_bytes()?);
    }
    Ok(out)
}

fn fixed_size(tid: u8) -> Option<usize> {
    Some(match tid {
        0 => 0,
        1 | 2 | 3 | 0x87 => 1,
        4 | 5 => 2,
        6 | 7 | 10 | 15 | 17 | 0x84 => 4,
        8 | 9 | 11 | 18 => 8,
        12 => 12,
        13 => 16,
        14 => 64,
        _ => return None,
    })
}

fn patch_value(
    blob: &[u8],
    pos: usize,
    tid: u8,
    low_map: &HashMap<String, String>,
) -> Result<(Vec<u8>, usize), String> {
    if let Some(n) = fixed_size(tid) {
        if pos + n > blob.len() {
            return Err("truncated fixed PROP value".into());
        }
        return Ok((blob[pos..pos + n].to_vec(), pos + n));
    }
    match tid {
        0x10 => {
            let ln = u16::from_le_bytes(blob[pos..pos + 2].try_into().unwrap()) as usize;
            let raw = &blob[pos + 2..pos + 2 + ln];
            let s: String = raw.iter().map(|&b| b as char).collect();
            if let Some(rep) = low_map.get(&s.to_ascii_lowercase()) {
                let rb: Vec<u8> = rep.chars().map(|c| c as u8).collect();
                let mut v = Vec::with_capacity(2 + rb.len());
                v.extend_from_slice(&(rb.len() as u16).to_le_bytes());
                v.extend_from_slice(&rb);
                return Ok((v, pos + 2 + ln));
            }
            Ok((blob[pos..pos + 2 + ln].to_vec(), pos + 2 + ln))
        }
        0x80 | 0x81 => {
            let elem_t = blob[pos];
            let sz = u32::from_le_bytes(blob[pos + 1..pos + 5].try_into().unwrap()) as usize;
            let cnt = u32::from_le_bytes(blob[pos + 5..pos + 9].try_into().unwrap()) as usize;
            let end = pos + 5 + sz;
            let mut cur = pos + 9;
            let mut body = Vec::new();
            body.extend_from_slice(&(cnt as u32).to_le_bytes());
            for _ in 0..cnt {
                let (eb, next) = patch_value(blob, cur, elem_t, low_map)?;
                body.extend_from_slice(&eb);
                cur = next;
            }
            if cur != end {
                return Err(format!("PROP list walk mismatch {cur} != {end}"));
            }
            let mut out = Vec::with_capacity(5 + body.len());
            out.push(elem_t);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&body);
            Ok((out, end))
        }
        0x82 | 0x83 => {
            let cls = u32::from_le_bytes(blob[pos..pos + 4].try_into().unwrap());
            if tid == 0x82 && cls == 0 {
                return Ok((blob[pos..pos + 4].to_vec(), pos + 4));
            }
            let sz = u32::from_le_bytes(blob[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let fcnt = u16::from_le_bytes(blob[pos + 8..pos + 10].try_into().unwrap()) as usize;
            let end = pos + 8 + sz;
            let mut cur = pos + 10;
            let mut body = Vec::new();
            body.extend_from_slice(&(fcnt as u16).to_le_bytes());
            for _ in 0..fcnt {
                let nh = &blob[cur..cur + 4];
                let ft = blob[cur + 4];
                cur += 5;
                let (vb, next) = patch_value(blob, cur, ft, low_map)?;
                body.extend_from_slice(nh);
                body.push(ft);
                body.extend_from_slice(&vb);
                cur = next;
            }
            if cur != end {
                return Err(format!("PROP struct walk mismatch {cur} != {end}"));
            }
            let mut out = Vec::with_capacity(8 + body.len());
            out.extend_from_slice(&cls.to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&body);
            Ok((out, end))
        }
        0x85 => {
            let elem_t = blob[pos];
            let present = blob[pos + 1];
            if present == 0 {
                return Ok((blob[pos..pos + 2].to_vec(), pos + 2));
            }
            let (vb, end) = patch_value(blob, pos + 2, elem_t, low_map)?;
            let mut out = Vec::with_capacity(2 + vb.len());
            out.push(elem_t);
            out.push(present);
            out.extend_from_slice(&vb);
            Ok((out, end))
        }
        0x86 => {
            let kt = blob[pos];
            let vt = blob[pos + 1];
            let sz = u32::from_le_bytes(blob[pos + 2..pos + 6].try_into().unwrap()) as usize;
            let cnt = u32::from_le_bytes(blob[pos + 6..pos + 10].try_into().unwrap()) as usize;
            let end = pos + 6 + sz;
            let mut cur = pos + 10;
            let mut body = Vec::new();
            body.extend_from_slice(&(cnt as u32).to_le_bytes());
            for _ in 0..cnt {
                let (kb, next1) = patch_value(blob, cur, kt, low_map)?;
                let (vb, next2) = patch_value(blob, next1, vt, low_map)?;
                body.extend_from_slice(&kb);
                body.extend_from_slice(&vb);
                cur = next2;
            }
            if cur != end {
                return Err(format!("PROP map walk mismatch {cur} != {end}"));
            }
            let mut out = Vec::with_capacity(6 + body.len());
            out.push(kt);
            out.push(vt);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&body);
            Ok((out, end))
        }
        _ => Err(format!("unsupported PROP type 0x{tid:02x} at {pos}")),
    }
}

fn patch_blob_strings(
    blob: &[u8],
    cls_hash: u32,
    low_map: &HashMap<String, String>,
) -> Result<Vec<u8>, String> {
    let mut out = blob[0..6].to_vec();
    let prop_count = u16::from_le_bytes(blob[4..6].try_into().unwrap()) as usize;
    let mut pos = 6usize;
    for _ in 0..prop_count {
        let nh_bytes = &blob[pos..pos + 4];
        let nh = u32::from_le_bytes(nh_bytes.try_into().unwrap());
        let tid = blob[pos + 4];
        pos += 5;
        let eff_tid = if tid == 17 && cls_hash == 0xFF9D_3409 && nh == 0x8D39_BDE6 {
            18
        } else {
            tid
        };
        let (val_bytes, next) = patch_value(blob, pos, eff_tid, low_map)?;
        out.extend_from_slice(nh_bytes);
        out.push(tid);
        out.extend_from_slice(&val_bytes);
        pos = next;
    }
    if pos != blob.len() {
        return Err(format!("PROP string walker ended at {pos}, expected {}", blob.len()));
    }
    Ok(out)
}

pub fn replace_prop_string_values(
    raw_bin: &[u8],
    replacements: &HashMap<String, String>,
) -> Result<Vec<u8>, String> {
    if replacements.is_empty() {
        return Ok(raw_bin.to_vec());
    }
    let mut pb = PropBin::parse(raw_bin)?;
    let low_map: HashMap<String, String> = replacements
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
        .collect();

    for dep in &mut pb.dependencies {
        let s: String = dep.iter().map(|&b| b as char).collect();
        if let Some(rep) = low_map.get(&s.to_ascii_lowercase()) {
            *dep = rep.chars().map(|c| c as u8).collect();
        }
    }

    let key_bytes: Vec<Vec<u8>> = low_map.keys().map(|k| k.as_bytes().to_vec()).collect();
    for idx in 0..pb.objects.len() {
        let low_blob: Vec<u8> = pb.objects[idx].iter().map(|b| b.to_ascii_lowercase()).collect();
        let has_any = key_bytes
            .iter()
            .any(|kb| !kb.is_empty() && low_blob.windows(kb.len()).any(|w| w == kb.as_slice()));
        if has_any {
            pb.objects[idx] = patch_blob_strings(&pb.objects[idx], pb.classes[idx], &low_map)?;
        }
    }

    let out = pb.to_bytes()?;
    PropBin::parse(&out)?;
    Ok(out)
}
