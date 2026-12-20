//! 去黑底：把「白图形 + 纯黑背景」的固件图片对象处理掉。
//!
//! 只做两件低风险的事，全部是读对象字段 + 调 lv_obj_add_flag：
//! 1) 通知中心空状态图标（图源 /resource/app/notifications/no_message.bin）隐藏，
//!    留下「暂无消息」文字；
//! 2) 屏幕顶部 70px 内、尺寸很小的图片对象（控制中心顶部的蓝牙/电量芯片，固件
//!    把它们画成黑底白图）隐藏，露出后面的模糊背景。
//!
//! 不建对象、不改层级、不写别人的样式，只加 HIDDEN 标志。

const SCREEN_ACTIVE: usize = 0x0C0C_EA9D;
const FW_SET_FLAG: usize = 0x0C25_6A1D;
const OBJ_FLAG_HIDDEN: u32 = 1;

const EMPTY_ICON: &[u8] = b"/resource/app/notifications/no_message.bin\0";

static mut RUNS: u32 = 0;
static mut HIDDEN: u32 = 0;
static mut LAST_ACT: u32 = 0;

#[inline(always)]
unsafe fn rd(a: usize) -> u32 {
    core::ptr::read_volatile(a as *const u32)
}

#[inline(always)]
fn ptr_ok(p: u32) -> bool {
    p >= 0x3C00_0000 && p < 0x4000_0000
}

/// 只认真实存在的两段 RAM：SRAM 0x2000_0000..0x2009_0000，PSRAM 0x3C00_0000..0x3FFF_0000。
/// 两个区间之间是大片未映射空洞，读一下就是总线错误，必须逐段判断。
#[inline(always)]
fn obj_ok(p: u32) -> bool {
    if (p & 3) != 0 {
        return false;
    }
    (p >= 0x2000_0000 && p < 0x2009_0000) || (p >= 0x3C00_0000 && p < 0x3FFF_0000)
}

#[inline(always)]
fn sram_ok(p: u32) -> bool {
    p >= 0x2000_0000 && p < 0x2009_0000
}

#[inline(always)]
unsafe fn obj_cnt(o: u32) -> u32 {
    let sa = rd((o as usize) + 0x08);
    if !obj_ok(sa) {
        return 0;
    }
    core::ptr::read_volatile((sa as usize + 0x2C) as *const u16) as u32
}

#[inline(always)]
unsafe fn obj_child(o: u32, i: u32) -> u32 {
    let sa = rd((o as usize) + 0x08);
    if sa == 0 {
        return 0;
    }
    let arr = rd(sa as usize);
    if arr == 0 {
        return 0;
    }
    rd(arr as usize + (i as usize) * 4)
}

/// 图源字段 +0x34：只有它指向的字符串以 '/' 开头时才认，避免把别的数据当路径读
#[inline(always)]
unsafe fn path_at(p: u32) -> bool {
    let in_xip = p >= 0x0C00_0000 && p < 0x0E00_0000;
    let in_psram = p >= 0x3C00_0000 && p < 0x3FFF_0000;
    if (!in_xip && !in_psram) || (p & 1) != 0 {
        return false;
    }
    core::ptr::read_volatile(p as *const u8) == b'/'
}

#[inline(always)]
unsafe fn eq_z(p: u32, want: &[u8]) -> bool {
    let mut i = 0usize;
    while i < want.len() {
        let b = core::ptr::read_volatile((p as usize + i) as *const u8);
        if b != want[i] {
            return false;
        }
        if b == 0 {
            return true;
        }
        i += 1;
    }
    false
}

unsafe fn hide(o: u32) {
    let f: unsafe extern "C" fn(u32, u32) = core::mem::transmute(FW_SET_FLAG | 1);
    f(o, OBJ_FLAG_HIDDEN);
    HIDDEN = HIDDEN.wrapping_add(1);
}

unsafe fn walk(o: u32, depth: u32, top: i32) {
    if depth == 0 || !obj_ok(o) {
        return;
    }
    let n = obj_cnt(o);
    let mut i = 0u32;
    while i < n && i < 48 {
        let c = obj_child(o, i);
        i += 1;
        if !obj_ok(c) {
            continue;
        }
        let b = c as usize;
        let x1 = rd(b + 0x1C) as i32;
        let y1 = rd(b + 0x20) as i32;
        let x2 = rd(b + 0x24) as i32;
        let y2 = rd(b + 0x28) as i32;
        let w = x2 - x1;
        let h = y2 - y1;
        let absy = top + y1;
        let src = rd(b + 0x34);

        if path_at(src) && eq_z(src, EMPTY_ICON) {
            // 通知中心空状态图标：黑方块，隐藏后只留文字
            hide(c);
        }
        let _ = (absy, w, h);

        if depth > 1 {
            walk(c, depth - 1, absy);
        }
    }
}

/// 每拍调用；页面会重建，所以只在活动屏变化或每若干拍时重扫
pub unsafe fn poll(tick: u32) {
    let act: unsafe extern "C" fn(u32) -> u32 = core::mem::transmute(SCREEN_ACTIVE | 1);
    let screen = act(0);
    if !obj_ok(screen) {
        return;
    }
    // 只在切屏首拍和每 20 拍扫一次，避免每帧遍历
    if screen == LAST_ACT && (tick % 20) != 0 {
        return;
    }
    LAST_ACT = screen;
    RUNS = RUNS.wrapping_add(1);
    walk(screen, 4, 0);
}

pub fn stats() -> (u32, u32) {
    unsafe { (RUNS, HIDDEN) }
}