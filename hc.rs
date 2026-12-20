//! 蜂窝视图：驱动 YZ 注入器的字符设备 `/dev/yzhcrw6`。
//!
//! 那个包不是改我们的模块，它自己注册了一个字符设备，协议是：
//! 写 16 字节请求 `{magic, op, build, nonce}`，读 64 字节状态（16 个 u32）。
//! `op=1` 应用蜂窝布局，`op=2` 还原成官方布局。
//! 设备不存在（没装过那个注入器）时一律按"未安装"处理，不去碰它。

const FW_OPEN: usize = 0x1C15_80E4;
const FW_READ: usize = 0x1C15_8720;
const FW_WRITE: usize = 0x1C15_9A2C;
const FW_CLOSE: usize = 0x1C15_4D9C;

const DEV: &[u8] = b"/dev/yzhcrw6\0";
const MAGIC: u32 = 0x5948_5A32;
const BUILD: u32 = 0x4852_3607;
const OP_APPLY: u32 = 1;
const OP_RESTORE: u32 = 2;

const ST_MAGIC: usize = 0;
const ST_STATE: usize = 2;
const ST_APPLIED: usize = 3;
const ST_ERROR: usize = 5;
const ST_NONCE: usize = 10;

static mut NONCE: u32 = 0;

type OpenFn = unsafe extern "C" fn(*const u8, i32, u32) -> i32;
type ReadFn = unsafe extern "C" fn(i32, *mut u8, u32) -> i32;
type WriteFn = unsafe extern "C" fn(i32, *const u8, u32) -> i32;
type CloseFn = unsafe extern "C" fn(i32) -> i32;

#[inline]
unsafe fn open_fn() -> OpenFn {
    core::mem::transmute(FW_OPEN | 1)
}
#[inline]
unsafe fn read_fn() -> ReadFn {
    core::mem::transmute(FW_READ | 1)
}
#[inline]
unsafe fn write_fn() -> WriteFn {
    core::mem::transmute(FW_WRITE | 1)
}
#[inline]
unsafe fn close_fn() -> CloseFn {
    core::mem::transmute(FW_CLOSE | 1)
}

/// 注入器在不在（设备节点存在即视为已安装）。
pub unsafe fn present() -> bool {
    let fd = open_fn()(DEV.as_ptr(), 0, 0);
    if fd < 0 {
        return false;
    }
    let _ = close_fn()(fd);
    true
}

/// 读一次状态。返回 16 个字。
unsafe fn status() -> Option<[u32; 16]> {
    let fd = open_fn()(DEV.as_ptr(), 0, 0);
    if fd < 0 {
        return None;
    }
    let mut raw = [0u8; 64];
    let n = read_fn()(fd, raw.as_mut_ptr(), 64);
    let _ = close_fn()(fd);
    if n != 64 {
        return None;
    }
    let mut w = [0u32; 16];
    let mut i = 0usize;
    while i < 16 {
        let o = i * 4;
        w[i] = (raw[o] as u32)
            | ((raw[o + 1] as u32) << 8)
            | ((raw[o + 2] as u32) << 16)
            | ((raw[o + 3] as u32) << 24);
        i += 1;
    }
    if w[ST_MAGIC] != MAGIC {
        return None;
    }
    Some(w)
}

/// 0 = 未安装，1 = 已开启，2 = 已关闭。
pub unsafe fn state() -> u32 {
    match status() {
        None => {
            if present() {
                2
            } else {
                0
            }
        }
        Some(w) => {
            if w[ST_APPLIED] != 0 {
                1
            } else {
                2
            }
        }
    }
}

/// 发一条请求，等状态回来确认。返回 0 表示成功，否则是错误码。
unsafe fn request(op: u32) -> u32 {
    NONCE = NONCE.wrapping_add(1);
    let nonce = NONCE;
    let fd = open_fn()(DEV.as_ptr(), 6, 0o640);
    if fd < 0 {
        return 1;
    }
    let mut req = [0u8; 16];
    let words = [MAGIC, op, BUILD, nonce];
    let mut i = 0usize;
    while i < 4 {
        let o = i * 4;
        let b = words[i].to_le_bytes();
        req[o] = b[0];
        req[o + 1] = b[1];
        req[o + 2] = b[2];
        req[o + 3] = b[3];
        i += 1;
    }
    let written = write_fn()(fd, req.as_ptr(), 16);
    let _ = close_fn()(fd);
    if written != 16 {
        return 2;
    }
    // 等它落地：最多看 40 次，每次读一次状态
    let mut wait = 0;
    while wait < 40 {
        if let Some(w) = status() {
            if w[ST_ERROR] != 0 {
                return w[ST_ERROR];
            }
            if w[ST_NONCE] == nonce && w[ST_STATE] == 1 {
                if op == OP_APPLY {
                    if w[ST_APPLIED] != 0 {
                        return 0;
                    }
                } else if w[ST_APPLIED] == 0 {
                    return 0;
                }
            }
        }
        wait += 1;
    }
    3
}

/// 切成蜂窝。返回 0 表示成功。
pub unsafe fn apply() -> u32 {
    request(OP_APPLY)
}

/// 还原官方布局。返回 0 表示成功。
pub unsafe fn restore() -> u32 {
    request(OP_RESTORE)
}
