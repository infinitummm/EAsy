//! Closed-form O(1) suffix and interior-block solver for unseeded XXH3_64 (> 240 bytes).
//! Pure Rust implementation (no external runtime dependencies).

const PRIME32_1: u64 = 0x9E37_79B1;
const PRIME32_2: u64 = 0x85EB_CA77;
const PRIME32_3: u64 = 0xC2B2_AE3D;
const PRIME64_1: u64 = 0x9E37_79B1_85EB_CA87;
const PRIME64_2: u64 = 0xC2B2_AE3D_27D4_EB4F;
const PRIME64_3: u64 = 0x1656_67B1_9E37_79F9;
const PRIME64_4: u64 = 0x85EB_CA77_C2B2_AE63;
const PRIME64_5: u64 = 0x27D4_EB2F_1656_67C5;

const INV_AVALANCHE_PRIME: u64 = 0x08DA8EE41D6DF849;
const INV_PRIME32_1: u64 = 0xCFA4A56B0E8B2F51;

pub const XXH3_K_SECRET: [u8; 192] = [
    0xB8, 0xFE, 0x6C, 0x39, 0x23, 0xA4, 0x4B, 0xBE, 0x7C, 0x01, 0x81, 0x2C, 0xF7, 0x21, 0xAD, 0x1C,
    0xDE, 0xD4, 0x6D, 0xE9, 0x83, 0x90, 0x97, 0xDB, 0x72, 0x40, 0xA4, 0xA4, 0xB7, 0xB3, 0x67, 0x1F,
    0xCB, 0x79, 0xE6, 0x4E, 0xCC, 0xC0, 0xE5, 0x78, 0x82, 0x5A, 0xD0, 0x7D, 0xCC, 0xFF, 0x72, 0x21,
    0xB8, 0x08, 0x46, 0x74, 0xF7, 0x43, 0x24, 0x8E, 0xE0, 0x35, 0x90, 0xE6, 0x81, 0x3A, 0x26, 0x4C,
    0x3C, 0x28, 0x52, 0xBB, 0x91, 0xC3, 0x00, 0xCB, 0x88, 0xD0, 0x65, 0x8B, 0x1B, 0x53, 0x2E, 0xA3,
    0x71, 0x64, 0x48, 0x97, 0xA2, 0x0D, 0xF9, 0x4E, 0x38, 0x19, 0xEF, 0x46, 0xA9, 0xDE, 0xAC, 0xD8,
    0xA8, 0xFA, 0x76, 0x3F, 0xE3, 0x9C, 0x34, 0x3F, 0xF9, 0xDC, 0xBB, 0xC7, 0xC7, 0x0B, 0x4F, 0x1D,
    0x8A, 0x51, 0xE0, 0x4B, 0xCD, 0xB4, 0x59, 0x31, 0xC8, 0x9F, 0x7E, 0xC9, 0xD9, 0x78, 0x73, 0x64,
    0xEA, 0xC5, 0xAC, 0x83, 0x34, 0xD3, 0xEB, 0xC3, 0xC5, 0x81, 0xA0, 0xFF, 0xFA, 0x13, 0x63, 0xEB,
    0x17, 0x0D, 0xDD, 0x51, 0xB7, 0xF0, 0xDA, 0x49, 0xD3, 0x16, 0x55, 0x26, 0x29, 0xD4, 0x68, 0x9E,
    0x2B, 0x16, 0xBE, 0x58, 0x7D, 0x47, 0xA1, 0xFC, 0x8F, 0xF8, 0xB8, 0xD1, 0x7A, 0xD0, 0x31, 0xCE,
    0x45, 0xCB, 0x3A, 0x8F, 0x95, 0x16, 0x04, 0x28, 0xAF, 0xD7, 0xFB, 0xCA, 0xBB, 0x4B, 0x40, 0x7E,
];

#[inline(always)]
fn read_u64_le(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(buf[off..off + 8].try_into().unwrap())
}

#[inline(always)]
fn write_u64_le(buf: &mut [u8], off: usize, val: u64) {
    buf[off..off + 8].copy_from_slice(&val.to_le_bytes());
}

#[inline(always)]
fn acc_512(acc: &mut [u64; 8], data: &[u8], sec: &[u8], start_lane: usize) {
    for i in start_lane..8 {
        let dv = read_u64_le(data, i * 8);
        let sk = read_u64_le(sec, i * 8);
        let dk = dv ^ sk;
        acc[i ^ 1] = acc[i ^ 1].wrapping_add(dv);
        acc[i] = acc[i].wrapping_add((dk & 0xFFFF_FFFF).wrapping_mul(dk >> 32));
    }
}

#[inline(always)]
fn scramble(acc: &mut [u64; 8], sec: &[u8]) {
    for i in 0..8 {
        let sk = read_u64_le(sec, i * 8);
        let mut v = acc[i];
        v ^= v >> 47;
        v ^= sk;
        acc[i] = v.wrapping_mul(PRIME32_1);
    }
}

fn accumulate_blocks(acc: &mut [u64; 8], buf: &[u8], first: usize, last: usize) {
    let scramble_sec = &XXH3_K_SECRET[128..192];
    for b in first..last {
        let base = b * 1024;
        for s in 0..16 {
            acc_512(
                acc,
                &buf[base + s * 64..base + (s + 1) * 64],
                &XXH3_K_SECRET[s * 8..s * 8 + 64],
                0,
            );
        }
        scramble(acc, scramble_sec);
    }
}

#[inline(always)]
fn scramble_lane(mut x: u64, sk: u64) -> u64 {
    x ^= x >> 47;
    x ^= sk;
    x.wrapping_mul(PRIME32_1)
}

#[inline(always)]
fn inv_scramble_lane(mut x: u64, sk: u64) -> u64 {
    x = x.wrapping_mul(INV_PRIME32_1);
    x ^= sk;
    x ^ (x >> 47)
}

#[inline(always)]
fn inv_avalanche(out: u64) -> u64 {
    let h2 = out ^ (out >> 32);
    let h1 = h2.wrapping_mul(INV_AVALANCHE_PRIME);
    h1 ^ (h1 >> 37)
}

#[inline(always)]
fn mul128_fold64(a: u64, b: u64) -> u64 {
    let p = (a as u128).wrapping_mul(b as u128);
    (p as u64) ^ ((p >> 64) as u64)
}

fn acc_init() -> [u64; 8] {
    [
        PRIME32_3, PRIME64_1, PRIME64_2, PRIME64_3,
        PRIME64_4, PRIME32_2, PRIME64_5, PRIME32_1,
    ]
}

fn target_mix(target_hash: u64, total_len: usize, acc: &[u64; 8]) -> u64 {
    let target_res = inv_avalanche(target_hash);
    let mut other_mix = (total_len as u64).wrapping_mul(PRIME64_1);
    for i in 1..4 {
        let s0 = read_u64_le(&XXH3_K_SECRET, 11 + i * 16);
        let s1 = read_u64_le(&XXH3_K_SECRET, 11 + i * 16 + 8);
        other_mix = other_mix.wrapping_add(mul128_fold64(acc[2 * i] ^ s0, acc[2 * i + 1] ^ s1));
    }
    target_res.wrapping_sub(other_mix)
}

#[allow(clippy::too_many_arguments)]
fn write_window(
    buf: &mut [u8],
    off_a: usize,
    off_b: usize,
    delta0: u64,
    delta1: u64,
    k0_a: u64,
    k1_a: u64,
    k0_b: u64,
    k1_b: u64,
) {
    let t0 = delta0
        .wrapping_sub(k1_a & 0xFFFF_FFFF)
        .wrapping_sub((k1_b >> 32) << 32);
    let d1_a = ((t0 >> 32) << 32) | (k1_a & 0xFFFF_FFFF);
    let d1_b = (k1_b & 0xFFFF_FFFF_0000_0000) | (t0 & 0xFFFF_FFFF);

    let t1 = delta1
        .wrapping_sub(k0_a & 0xFFFF_FFFF)
        .wrapping_sub((k0_b >> 32) << 32);
    let d0_a = ((t1 >> 32) << 32) | (k0_a & 0xFFFF_FFFF);
    let d0_b = (k0_b & 0xFFFF_FFFF_0000_0000) | (t1 & 0xFFFF_FFFF);

    write_u64_le(buf, off_a, d0_a);
    write_u64_le(buf, off_a + 8, d1_a);
    write_u64_le(buf, off_b, d0_b);
    write_u64_le(buf, off_b + 8, d1_b);
}

pub fn tail_plan(total_len: usize, last_start: usize, prefix_len: usize) -> Option<(usize, usize)> {
    let nb_stripes = (total_len - 1 - last_start) / 64;
    let s0 = if prefix_len > last_start {
        (prefix_len - last_start + 63) / 64
    } else {
        0
    };
    let s1 = s0 + 1;
    if s1 >= nb_stripes {
        return None;
    }
    if last_start + s1 * 64 + 16 > total_len - 64 {
        return None;
    }
    Some((s0, s1))
}

fn last32_ok(total_len: usize, prefix_len: usize) -> bool {
    (total_len - 1) % 64 >= 31 && prefix_len <= total_len - 32
}

fn block_ok(total_len: usize, nb_blocks: usize, prefix_len: usize) -> bool {
    if nb_blocks < 1 {
        return false;
    }
    let base = (nb_blocks - 1) * 1024;
    let mut s0 = 0usize;
    while base + s0 * 64 < prefix_len {
        s0 += 2;
    }
    s0 + 1 < 16 && base + (s0 + 1) * 64 + 16 <= total_len - 64
}

pub fn choose_construction(prefix_len: usize, total_len: usize) -> Option<&'static str> {
    if total_len <= 240 {
        return None;
    }
    let nb_blocks = (total_len - 1) / 1024;
    let last_start = nb_blocks * 1024;
    if tail_plan(total_len, last_start, prefix_len).is_some() {
        return Some("tail");
    }
    if block_ok(total_len, nb_blocks, prefix_len) {
        return Some("block");
    }
    if last32_ok(total_len, prefix_len) {
        return Some("last32");
    }
    None
}

fn solve_tail(
    acc: &mut [u64; 8],
    buf: &mut [u8],
    total_len: usize,
    target_hash: u64,
    nb_blocks: usize,
    last_start: usize,
    plan: (usize, usize),
) {
    let (s0, s1) = plan;
    accumulate_blocks(acc, buf, 0, nb_blocks);
    let nb_stripes = (total_len - 1 - last_start) / 64;
    for s in 0..nb_stripes {
        let start_lane = if s == s0 || s == s1 { 2 } else { 0 };
        acc_512(
            acc,
            &buf[last_start + s * 64..last_start + (s + 1) * 64],
            &XXH3_K_SECRET[s * 8..s * 8 + 64],
            start_lane,
        );
    }
    acc_512(acc, &buf[total_len - 64..total_len], &XXH3_K_SECRET[121..185], 0);

    let target_mix0 = target_mix(target_hash, total_len, acc);
    let k0 = read_u64_le(&XXH3_K_SECRET, 11);
    let k1 = read_u64_le(&XXH3_K_SECRET, 19);
    let want_acc0 = target_mix0 ^ k0;
    let want_acc1 = 1u64 ^ k1;
    let want_d0 = want_acc0.wrapping_sub(acc[0]);
    let want_d1 = want_acc1.wrapping_sub(acc[1]);

    let k0_a = read_u64_le(&XXH3_K_SECRET, 8 * s0);
    let k1_a = read_u64_le(&XXH3_K_SECRET, 8 * s0 + 8);
    let k0_b = read_u64_le(&XXH3_K_SECRET, 8 * s1);
    let k1_b = read_u64_le(&XXH3_K_SECRET, 8 * s1 + 8);
    write_window(
        buf,
        last_start + s0 * 64,
        last_start + s1 * 64,
        want_d0,
        want_d1,
        k0_a,
        k1_a,
        k0_b,
        k1_b,
    );
}

fn solve_block(
    acc: &mut [u64; 8],
    buf: &mut [u8],
    total_len: usize,
    target_hash: u64,
    nb_blocks: usize,
    last_start: usize,
    prefix_len: usize,
) -> Result<(), String> {
    let base = (nb_blocks - 1) * 1024;
    let mut s0 = 0usize;
    while base + s0 * 64 < prefix_len {
        s0 += 2;
    }
    if s0 + 1 >= 16 {
        return Err("prefix reaches too far into last full block".into());
    }
    let s1 = s0 + 1;

    accumulate_blocks(acc, buf, 0, nb_blocks - 1);
    for s in 0..16 {
        let start_lane = if s == s0 || s == s1 { 2 } else { 0 };
        acc_512(
            acc,
            &buf[base + s * 64..base + (s + 1) * 64],
            &XXH3_K_SECRET[s * 8..s * 8 + 64],
            start_lane,
        );
    }
    let pre = *acc;
    scramble(acc, &XXH3_K_SECRET[128..192]);

    let nb_stripes = (total_len - 1 - last_start) / 64;
    for s in 0..nb_stripes {
        acc_512(
            acc,
            &buf[last_start + s * 64..last_start + (s + 1) * 64],
            &XXH3_K_SECRET[s * 8..s * 8 + 64],
            0,
        );
    }
    acc_512(acc, &buf[total_len - 64..total_len], &XXH3_K_SECRET[121..185], 0);

    let target_mix0 = target_mix(target_hash, total_len, acc);
    let k0 = read_u64_le(&XXH3_K_SECRET, 11);
    let k1 = read_u64_le(&XXH3_K_SECRET, 19);
    let want_acc0 = target_mix0 ^ k0;
    let want_acc1 = 1u64 ^ k1;

    let sk0 = read_u64_le(&XXH3_K_SECRET, 128);
    let sk1 = read_u64_le(&XXH3_K_SECRET, 136);
    let d0 = want_acc0.wrapping_sub(acc[0]);
    let d1 = want_acc1.wrapping_sub(acc[1]);
    let pre0 = inv_scramble_lane(scramble_lane(pre[0], sk0).wrapping_add(d0), sk0);
    let pre1 = inv_scramble_lane(scramble_lane(pre[1], sk1).wrapping_add(d1), sk1);
    let delta0 = pre0.wrapping_sub(pre[0]);
    let delta1 = pre1.wrapping_sub(pre[1]);

    let k0_a = read_u64_le(&XXH3_K_SECRET, 8 * s0);
    let k1_a = read_u64_le(&XXH3_K_SECRET, 8 * s0 + 8);
    let k0_b = read_u64_le(&XXH3_K_SECRET, 8 * s1);
    let k1_b = read_u64_le(&XXH3_K_SECRET, 8 * s1 + 8);
    write_window(
        buf,
        base + s0 * 64,
        base + s1 * 64,
        delta0,
        delta1,
        k0_a,
        k1_a,
        k0_b,
        k1_b,
    );
    Ok(())
}

fn solve_last32(
    acc: &mut [u64; 8],
    buf: &mut [u8],
    total_len: usize,
    target_hash: u64,
    nb_blocks: usize,
    last_start: usize,
) {
    accumulate_blocks(acc, buf, 0, nb_blocks);
    let nb_stripes = (total_len - 1 - last_start) / 64;
    for s in 0..nb_stripes {
        acc_512(
            acc,
            &buf[last_start + s * 64..last_start + (s + 1) * 64],
            &XXH3_K_SECRET[s * 8..s * 8 + 64],
            0,
        );
    }

    let off = total_len - 64;
    let sec = &XXH3_K_SECRET[121..185];
    for i in 0..4 {
        let dv = read_u64_le(buf, off + i * 8);
        let sk = read_u64_le(sec, i * 8);
        let dk = dv ^ sk;
        acc[i ^ 1] = acc[i ^ 1].wrapping_add(dv);
        acc[i] = acc[i].wrapping_add((dk & 0xFFFF_FFFF).wrapping_mul(dk >> 32));
    }

    let k0 = read_u64_le(&XXH3_K_SECRET, 11);
    let k1 = read_u64_le(&XXH3_K_SECRET, 19);
    let k2 = read_u64_le(&XXH3_K_SECRET, 27);
    let k3 = read_u64_le(&XXH3_K_SECRET, 35);
    let k4 = read_u64_le(&XXH3_K_SECRET, 43);
    let k5 = read_u64_le(&XXH3_K_SECRET, 51);
    let k6 = read_u64_le(&XXH3_K_SECRET, 59);
    let k7 = read_u64_le(&XXH3_K_SECRET, 67);

    let head_mix = mul128_fold64(acc[0] ^ k0, acc[1] ^ k1)
        .wrapping_add(mul128_fold64(acc[2] ^ k2, acc[3] ^ k3));
    let want_sum = inv_avalanche(target_hash).wrapping_sub((total_len as u64).wrapping_mul(PRIME64_1));
    let want_45_67 = want_sum.wrapping_sub(head_mix);

    let sk4 = read_u64_le(sec, 32);
    let sk5 = read_u64_le(sec, 40);
    let sk6 = read_u64_le(sec, 48);
    let sk7 = read_u64_le(sec, 56);

    let dv4 = (1u64 ^ k5).wrapping_sub(acc[5]);
    let dv6 = ((1u64 << 32) ^ k7).wrapping_sub(acc[7]);
    let d4 = dv4 ^ sk4;
    let d6 = dv6 ^ sk6;
    let sk5_lo = sk5 & 0xFFFF_FFFF;
    let sk7_lo = sk7 & 0xFFFF_FFFF;

    let acc4_base = acc[4]
        .wrapping_add(sk5_lo)
        .wrapping_add((d4 & 0xFFFF_FFFF).wrapping_mul(d4 >> 32));
    let acc6_base = acc[6]
        .wrapping_add(sk7_lo)
        .wrapping_add((d6 & 0xFFFF_FFFF).wrapping_mul(d6 >> 32));

    let x6_lo = (acc6_base ^ k6) & 0xFFFF_FFFF;
    let m45_lo = (acc4_base ^ k4) & 0xFFFF_FFFF;
    let want_m67_lo = want_45_67.wrapping_sub(m45_lo) & 0xFFFF_FFFF;
    let dv7_hi = (want_m67_lo ^ (k6 >> 32)).wrapping_sub(acc6_base >> 32) & 0xFFFF_FFFF;
    let mix67 = (x6_lo << 32) | want_m67_lo;

    let want_m45 = want_45_67.wrapping_sub(mix67);
    let want_acc4_hi = (want_m45 ^ k4) >> 32;
    let dv5_hi = want_acc4_hi.wrapping_sub(acc4_base >> 32) & 0xFFFF_FFFF;

    let dv5 = (dv5_hi << 32) | sk5_lo;
    let dv7 = (dv7_hi << 32) | sk7_lo;

    write_u64_le(buf, off + 32, dv4);
    write_u64_le(buf, off + 40, dv5);
    write_u64_le(buf, off + 48, dv6);
    write_u64_le(buf, off + 56, dv7);
}

pub fn solve_xxh3_64_suffix(
    prefix: &[u8],
    total_len: usize,
    target_hash: u64,
    filler: &[u8],
) -> Result<Vec<u8>, String> {
    if total_len <= 240 {
        return Err("total_len must be > 240 bytes".into());
    }
    if prefix.len() + filler.len() != total_len {
        return Err("prefix.len() + filler.len() must equal total_len".into());
    }
    let nb_blocks = (total_len - 1) / 1024;
    let last_start = nb_blocks * 1024;

    let mut buf = Vec::with_capacity(total_len);
    buf.extend_from_slice(prefix);
    buf.extend_from_slice(filler);

    let mut acc = acc_init();
    match choose_construction(prefix.len(), total_len) {
        Some("tail") => {
            let plan = tail_plan(total_len, last_start, prefix.len()).unwrap();
            solve_tail(&mut acc, &mut buf, total_len, target_hash, nb_blocks, last_start, plan);
        }
        Some("block") => {
            solve_block(&mut acc, &mut buf, total_len, target_hash, nb_blocks, last_start, prefix.len())?;
        }
        Some("last32") => {
            solve_last32(&mut acc, &mut buf, total_len, target_hash, nb_blocks, last_start);
        }
        _ => {
            return Err(format!(
                "No closed-form XXH3 window fits {total_len} B with {}-byte prefix",
                prefix.len()
            ));
        }
    }
    Ok(buf)
}

pub fn solve_xxh3_64_at_block(
    input: &[u8],
    target_hash: u64,
    solve_block_idx: usize,
) -> Result<Vec<u8>, String> {
    let mut out = input.to_vec();
    let total_len = out.len();
    let nb_blocks = (total_len - 1) / 1024;
    let last_start = nb_blocks * 1024;
    if solve_block_idx >= nb_blocks {
        return Err(format!(
            "solve_block {solve_block_idx} out of range (nb_blocks={nb_blocks})"
        ));
    }

    let mut acc = acc_init();
    accumulate_blocks(&mut acc, &out, 0, solve_block_idx);

    let base = solve_block_idx * 1024;
    for s in 0..16 {
        let start_lane = if s == 0 || s == 1 { 2 } else { 0 };
        acc_512(
            &mut acc,
            &out[base + s * 64..base + (s + 1) * 64],
            &XXH3_K_SECRET[s * 8..s * 8 + 64],
            start_lane,
        );
    }
    let pre_solve = acc;
    scramble(&mut acc, &XXH3_K_SECRET[128..192]);

    let mut block_deltas: Vec<(u64, u64)> = Vec::with_capacity(nb_blocks - solve_block_idx - 1);
    for b in (solve_block_idx + 1)..nb_blocks {
        let mut d = [0u64; 8];
        let bb = b * 1024;
        for s in 0..16 {
            acc_512(
                &mut d,
                &out[bb + s * 64..bb + (s + 1) * 64],
                &XXH3_K_SECRET[s * 8..s * 8 + 64],
                0,
            );
        }
        for i in 0..8 {
            acc[i] = acc[i].wrapping_add(d[i]);
        }
        block_deltas.push((d[0], d[1]));
        scramble(&mut acc, &XXH3_K_SECRET[128..192]);
    }

    let mut tail_d = [0u64; 8];
    let nb_stripes = (total_len - 1 - last_start) / 64;
    for s in 0..nb_stripes {
        acc_512(
            &mut tail_d,
            &out[last_start + s * 64..last_start + (s + 1) * 64],
            &XXH3_K_SECRET[s * 8..s * 8 + 64],
            0,
        );
    }
    acc_512(&mut tail_d, &out[total_len - 64..total_len], &XXH3_K_SECRET[121..185], 0);
    for i in 0..8 {
        acc[i] = acc[i].wrapping_add(tail_d[i]);
    }

    let target_mix0 = target_mix(target_hash, total_len, &acc);
    let k0 = read_u64_le(&XXH3_K_SECRET, 11);
    let k1 = read_u64_le(&XXH3_K_SECRET, 19);
    let mut w0 = (target_mix0 ^ k0).wrapping_sub(tail_d[0]);
    let mut w1 = (1u64 ^ k1).wrapping_sub(tail_d[1]);
    let sk0 = read_u64_le(&XXH3_K_SECRET, 128);
    let sk1 = read_u64_le(&XXH3_K_SECRET, 136);
    for (d0, d1) in block_deltas.into_iter().rev() {
        w0 = inv_scramble_lane(w0, sk0).wrapping_sub(d0);
        w1 = inv_scramble_lane(w1, sk1).wrapping_sub(d1);
    }
    w0 = inv_scramble_lane(w0, sk0);
    w1 = inv_scramble_lane(w1, sk1);

    let delta0 = w0.wrapping_sub(pre_solve[0]);
    let delta1 = w1.wrapping_sub(pre_solve[1]);
    let k0_a = read_u64_le(&XXH3_K_SECRET, 0);
    let k1_a = read_u64_le(&XXH3_K_SECRET, 8);
    let k0_b = read_u64_le(&XXH3_K_SECRET, 8);
    let k1_b = read_u64_le(&XXH3_K_SECRET, 16);
    write_window(&mut out, base, base + 64, delta0, delta1, k0_a, k1_a, k0_b, k1_b);
    Ok(out)
}
