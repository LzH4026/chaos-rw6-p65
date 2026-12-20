//! SysPatch 模糊内核的 Rust 实现（替代 supervisor/syspatch_blur/syspatch_blur.c）。
//!
//! 算法与 C 版一致：每通道 12 位定点一阶 IIR，
//! `sum = (sum*intensity)>>12 + v*inv`，输出 `(sum+add)>>12`，
//! 先按列（自上而下、再自下而上），再按行（同向两遍）。
//! 通道按 B、G、R 处理，alpha 不动；px_bytes == 1 时按单通道灰度处理。

const BITS: u32 = 12;
const ONE: u32 = 1 << BITS;
const HALF: u32 = 1 << (BITS - 1);
const RADIUS_MAX: u32 = 64;

#[repr(C)]
pub struct Buf {
    pub data: *mut u8,
    pub w: u32,
    pub h: u32,
    pub stride: u32,
    pub px_bytes: u32,
}

#[repr(C)]
pub struct Cfg {
    pub radius: u32,
    pub corner_radius: u32,
    pub quality: u32,
    pub warm_start: u32,
    pub skip: u32,
    pub round_out: u32,
}

#[no_mangle]
pub unsafe extern "C" fn syspatch_blur_cfg_default(cfg: *mut Cfg) {
    if cfg.is_null() {
        return;
    }
    let c = &mut *cfg;
    c.radius = 12;
    c.corner_radius = 0;
    c.quality = 0;
    c.warm_start = 1;
    c.skip = 0;
    c.round_out = 0;
}

#[inline(always)]
unsafe fn step(base: *mut u8, off: usize, ch: usize, sum: &mut [u32; 3], intensity: u32, add: u32) {
    let inv = ONE - intensity;
    let p = base.add(off + ch);
    let v = ((sum[ch] * intensity) >> BITS) + ((*p as u32) * inv);
    sum[ch] = v;
    let o = (v + add) >> BITS;
    *p = if o > 255 { 255 } else { o as u8 };
}

/// 用样本均值给累加器预热，避免扫描起点被拉向 0 出现黑边。
#[inline(always)]
unsafe fn seed(base: *const u8, off: usize, step_bytes: isize, n: u32, ch: usize, sum: &mut [u32; 3]) {
    let mut acc: u32 = 0;
    let mut p = base;
    let mut o = off;
    for _ in 0..n {
        acc += *p.add(o + ch) as u32;
        o = (o as isize + step_bytes) as usize;
    }
    let _ = p;
    p = base;
    sum[ch] = if n == 0 { 0 } else { (acc << BITS) / n };
}

#[no_mangle]
pub unsafe extern "C" fn syspatch_blur_run(buf: *const Buf, cfg: *const Cfg) -> u32 {
    if buf.is_null() || cfg.is_null() {
        return 0;
    }
    let b = &*buf;
    let c = &*cfg;
    if b.data.is_null() || b.w == 0 || b.h == 0 || b.px_bytes == 0 || b.px_bytes > 4 || c.radius == 0 {
        return 0;
    }

    let radius = if c.radius > RADIUS_MAX { RADIUS_MAX } else { c.radius };
    let stride = if b.stride != 0 { b.stride } else { b.w * b.px_bytes };
    let px = b.px_bytes;
    let base = b.data;
    let w = b.w as usize;
    let h = b.h as usize;

    // skip 与 C 版一致：1..=3 直接取；否则 AUTO 时按半径决定
    let mut skip_cnt = 1u32;
    if c.skip >= 1 && c.skip <= 3 {
        skip_cnt = c.skip;
    } else if radius >= 32 && b.w * b.h > 160 * 160 {
        skip_cnt = 3;
    } else if radius >= 8 {
        skip_cnt = 2;
    }
    if skip_cnt > b.w || skip_cnt > b.h {
        skip_cnt = 1;
    }
    let skip = skip_cnt as usize;

    let r_eff = radius / skip_cnt;
    let intensity = (ONE * r_eff) / (r_eff + 4);
    let mut sample_len = r_eff / 2;
    if sample_len < 1 {
        sample_len = 1;
    }
    let sl = sample_len as usize;
    let add = if c.round_out != 0 { HALF } else { 0 };

    let nch = if px == 1 { 1 } else { 3 };
    let mut visited: u32 = 0;

    // ---- 列：每个第 skip 列，自上而下，再自下而上 ----
    let mut x = 0usize;
    while x < w {
        let mut sum = [0u32; 3];
        // 前向
        for ch in 0..nch {
            sum[ch] = 0;
            let mut acc: u32 = 0;
            for k in 0..sl {
                let y = k;
                if y >= h {
                    break;
                }
                acc += *base.add(y * stride as usize + x * px as usize + ch) as u32;
            }
            sum[ch] = (acc << BITS) / sl as u32;
        }
        let mut y = 0usize;
        while y < h {
            let off = y * stride as usize + x * px as usize;
            for ch in 0..nch {
                step(base, off, ch, &mut sum, intensity, add);
            }
            visited = visited.wrapping_add(1);
            y += skip;
        }
        // 反向
        for ch in 0..nch {
            let mut acc: u32 = 0;
            let mut cnt: u32 = 0;
            for k in 0..sl {
                if k >= h {
                    break;
                }
                let yy = h - 1 - k;
                acc += *base.add(yy * stride as usize + x * px as usize + ch) as u32;
                cnt += 1;
            }
            sum[ch] = if cnt == 0 { 0 } else { (acc << BITS) / cnt };
        }
        let mut yy = h;
        loop {
            if yy < skip {
                break;
            }
            let y2 = yy - 1;
            let off = y2 * stride as usize + x * px as usize;
            for ch in 0..nch {
                step(base, off, ch, &mut sum, intensity, add);
            }
            visited = visited.wrapping_add(1);
            yy = y2;
            if yy == 0 {
                break;
            }
        }
        x += skip;
    }

    // ---- 行：每个第 skip 行，左到右，再右到左 ----
    let mut y = 0usize;
    while y < h {
        let row = y * stride as usize;
        let mut sum = [0u32; 3];
        for ch in 0..nch {
            let mut acc: u32 = 0;
            for k in 0..sl {
                if k >= w {
                    break;
                }
                acc += *base.add(row + k * px as usize + ch) as u32;
            }
            sum[ch] = (acc << BITS) / sl as u32;
        }
        let mut x = 0usize;
        while x < w {
            let off = row + x * px as usize;
            for ch in 0..nch {
                step(base, off, ch, &mut sum, intensity, add);
            }
            visited = visited.wrapping_add(1);
            x += skip;
        }
        for ch in 0..nch {
            let mut acc: u32 = 0;
            let mut cnt: u32 = 0;
            for k in 0..sl {
                if k >= w {
                    break;
                }
                let xx = w - 1 - k;
                acc += *base.add(row + xx * px as usize + ch) as u32;
                cnt += 1;
            }
            sum[ch] = if cnt == 0 { 0 } else { (acc << BITS) / cnt };
        }
        let mut xx = w;
        loop {
            if xx < skip {
                break;
            }
            let x2 = xx - 1;
            let off = row + x2 * px as usize;
            for ch in 0..nch {
                step(base, off, ch, &mut sum, intensity, add);
            }
            visited = visited.wrapping_add(1);
            xx = x2;
            if xx == 0 {
                break;
            }
        }
        y += skip;
    }

    let _ = seed;
    visited
}