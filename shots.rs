//! 截屏：抓一帧活动屏，写 24 位 BMP 到 `/data/chaos/shot<N>.bmp`。
//!
//! 帧源就是模糊那条采集链（`lv_snapshot_take_to_buf` → RGB888），
//! 只是把采集根换成活动屏。`FRAME_BUF` 里是 BGR 顺序，正好是 BMP 要的次序，
//! 而且 432×3 = 1296 已经是 4 的倍数，行不需要补齐。

use crate::blur;

const FW_OPEN: usize = 0x1C15_80E4;
const FW_WRITE: usize = 0x1C15_9A2C;
const FW_CLOSE: usize = 0x1C15_4D9C;

const PREFIX: &[u8] = b"/data/chaos/shot";
const SUFFIX: &[u8] = b".bmp\0";

/// 本次开机第几张。关机后重来，重名时自动往后找空位。
static mut SEQ: u32 = 0;

type OpenFn = unsafe extern "C" fn(*const u8, i32, u32) -> i32;
type WriteFn = unsafe extern "C" fn(i32, *const u8, u32) -> i32;
type CloseFn = unsafe extern "C" fn(i32) -> i32;

#[inline]
unsafe fn open_fn() -> OpenFn {
    core::mem::transmute(FW_OPEN | 1)
}
#[inline]
unsafe fn close_fn() -> CloseFn {
    core::mem::transmute(FW_CLOSE | 1)
}

/// 拼 `/data/chaos/shot<N>.bmp`，返回有效长度（含结尾 0）。
unsafe fn path_of(seq: u32, buf: *mut u8) -> usize {
    let mut n = 0usize;
    for &b in PREFIX {
        core::ptr::write_volatile(buf.add(n), b);
        n += 1;
    }
    // 三位十进制，够用到 999 张
    let d = [
        (seq / 100) % 10,
        (seq / 10) % 10,
        seq % 10,
    ];
    let mut started = false;
    for v in d {
        if v != 0 || started || seq >= 100 {
            core::ptr::write_volatile(buf.add(n), b'0' + v as u8);
            n += 1;
            started = true;
        }
    }
    if !started {
        core::ptr::write_volatile(buf.add(n), b'0');
        n += 1;
    }
    for &b in SUFFIX {
        core::ptr::write_volatile(buf.add(n), b);
        n += 1;
    }
    n
}

unsafe fn write_full(fd: i32, mut data: *const u8, mut len: usize) -> bool {
    let write: WriteFn = core::mem::transmute(FW_WRITE | 1);
    while len != 0 {
        let n = write(fd, data, len as u32);
        if n <= 0 {
            return false;
        }
        data = data.add(n as usize);
        len -= n as usize;
    }
    true
}

/// 截一张图。返回 true 表示文件已写完。
pub unsafe fn save() -> bool {
    if !blur::grab_screen() {
        return false;
    }
    let (pixels, w, h, stride) = blur::frame();
    if pixels.is_null() || w == 0 || h == 0 {
        return false;
    }
    let row = w * 3;
    let image = (row * h) as u32;
    let mut path = [0u8; 40];
    // 找第一个不存在的编号，最多试 12 个
    let mut seq = SEQ;
    let mut fd = -1i32;
    let mut tries = 0;
    while tries < 12 {
        let n = path_of(seq, path.as_mut_ptr());
        let probe = open_fn()(path.as_ptr(), 0, 0);
        if probe >= 0 {
            let _ = close_fn()(probe);
            seq = seq.wrapping_add(1);
            tries += 1;
            continue;
        }
        fd = open_fn()(path.as_ptr(), 6, 0o640);
        break;
    }
    if fd < 0 {
        return false;
    }
    // BMP：14 字节文件头 + 40 字节信息头
    let mut hdr = [0u8; 54];
    hdr[0] = b'B';
    hdr[1] = b'M';
    let file_size = 54u32 + image;
    hdr[2..6].copy_from_slice(&file_size.to_le_bytes());
    hdr[10..14].copy_from_slice(&54u32.to_le_bytes());
    hdr[14..18].copy_from_slice(&40u32.to_le_bytes());
    hdr[18..22].copy_from_slice(&(w as i32).to_le_bytes());
    hdr[22..26].copy_from_slice(&(h as i32).to_le_bytes());
    hdr[26..28].copy_from_slice(&1u16.to_le_bytes());
    hdr[28..30].copy_from_slice(&24u16.to_le_bytes());
    hdr[34..38].copy_from_slice(&image.to_le_bytes());
    // 72 dpi
    hdr[38..42].copy_from_slice(&2835i32.to_le_bytes());
    hdr[42..46].copy_from_slice(&2835i32.to_le_bytes());

    let mut ok = write_full(fd, hdr.as_ptr(), hdr.len());
    // BMP 是自下而上存的
    let mut y = h as isize - 1;
    while ok && y >= 0 {
        ok = write_full(fd, pixels.add(y as usize * stride), row);
        y -= 1;
    }
    let _ = close_fn()(fd);
    if ok {
        SEQ = seq.wrapping_add(1);
    }
    ok
}

/// 最近一张的文件名（给界面显示用），没有就返回空串。
pub unsafe fn last_name(buf: *mut u8, cap: usize) -> usize {
    if cap == 0 {
        return 0;
    }
    let seq = if SEQ == 0 { 0 } else { SEQ - 1 };
    let mut tmp = [0u8; 40];
    let n = path_of(seq, tmp.as_mut_ptr());
    let n = if n > cap { cap } else { n };
    let mut i = 0usize;
    while i < n {
        core::ptr::write_volatile(buf.add(i), tmp[i]);
        i += 1;
    }
    i
}

#[allow(dead_code)]
pub unsafe fn count() -> u32 {
    SEQ
}
