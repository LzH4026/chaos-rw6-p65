//! 背景层模糊：独立采集活动表盘 root，不读取合成后的整帧。
//!
//! 当前是先导探针：只采集、校验、复制并导出原始 RGB888 快照，不上屏。
//! 这样可先证明启动器图标、卡片、文字和通知不在背景源中，再接 IIR 与背景 DRAW。

const FW_OPEN: usize = 0x1C15_80E4;
const FW_READ: usize = 0x1C15_8720;
const FW_WRITE: usize = 0x1C15_9A2C;
const FW_CLOSE: usize = 0x1C15_4D9C;
const FW_UNLINK: usize = 0x1C15_9914;

/// 经固件反汇编确认的 LVGL 9.3 入口。
const LV_DRAW_BUF_CREATE: usize = 0x0C71_9550;
const LV_DRAW_BUF_DESTROY: usize = 0x0C71_9798;
const LV_SNAPSHOT_TAKE_TO_BUF: usize = 0x0C74_17C0;
const LV_DRAW_IMAGE_DSC_INIT: usize = 0x0C71_9EC4;
const LV_DRAW_IMAGE: usize = 0x0C71_9F84;
const ADD_EVENT: usize = 0x0C25_70BD;
/// 摘除区域绘制后让原生背景重画的入口：lv_obj_add_flag / lv_obj_clear_flag。
/// 同一拍内 set→clear HIDDEN，净状态不变，只让对象区域失效。
const FW_SET_FLAG: usize = 0x0C25_6A1D;
const FW_CLR_FLAG: usize = 0x0C25_6B0D;
const OBJ_FLAGS: usize = 0x2C;
const OBJ_FLAG_HIDDEN: u32 = 1;
// p65 原生图片类在 23=DRAW_MAIN 绘制；lv_obj_delete 实发 0x23=DELETE。
const DRAW_MAIN_END: u32 = 24;
const EVENT_DELETE: u32 = 35;
/// LVGL 全局块字面量；全局块 +0x14 是默认 display。
const LAYER_GLOBAL_LITERAL: usize = 0x0C0C_F2EC;
/// 当前活动表盘内容根。0x3C456C3C 是转场 crossview 目标，不能作为采集源。
const WATCHFACE_ROOT_SLOT: usize = 0x3C45_6BD4;
#[cfg(all(feature = "blurdiag", feature = "bglaunchprobe"))]
const OPEN_APP: usize = 0x1C13_4189;
/// 启动器稳定槽：当前网格及其 pageview 父容器；对象地址每次运行动态读取。
#[cfg(feature = "bglaunchprobe")]
const LAUNCHER_GRID_SLOT: usize = 0x3C45_6FA0;
#[cfg(feature = "bglaunchprobe")]
const LAUNCHER_PAGEVIEW_SLOT: usize = 0x3C45_6FA8;
/// 控制中心 pageview 的稳定引用；退出时清零，重进时更新。
#[cfg(feature = "bglaunchprobe")]
const CONTROL_CENTER_PAGE_SLOT: usize = 0x3C45_3B64;
/// 通知窗口及其父链稳定槽；对象常驻，靠全屏坐标判断当前是否可见。
#[cfg(feature = "bglaunchprobe")]
const NOTIFICATION_XWIN_SLOT: usize = 0x3C45_9A08;
#[cfg(feature = "bglaunchprobe")]
const NOTIFICATION_PARENT_SLOT: usize = 0x3C45_6C34;
#[cfg(feature = "bglaunchprobe")]
const NOTIFICATION_ROOT_SLOT: usize = 0x3C45_6C28;
/// 小部件外层全屏窗口；内层窗口和卡片均在其后绘制。
#[cfg(feature = "bglaunchprobe")]
const WIDGET_OUTER_SLOT: usize = 0x3C45_6B9C;
#[cfg(feature = "bglaunchprobe")]
const WIDGET_INNER_SLOT: usize = 0x3C45_6BA8;
#[cfg(feature = "bglaunchprobe")]
const WIDGET_PARENT_SLOT: usize = 0x3C45_6BCC;
#[cfg(feature = "bglaunchprobe")]
const WIDGET_ROOT_SLOT: usize = 0x3C45_6BC0;
#[cfg(feature = "bglaunchprobe")]
const LV_OBJ_CLASS: u32 = 0x3C1D_E5C8;
#[cfg(feature = "bglaunchprobe")]
const XWIN_CLASS: u32 = 0x3C34_DE84;
#[cfg(feature = "bglaunchprobe")]
const LV_IMAGE_CLASS: u32 = 0x3C22_42A0;
#[cfg(feature = "bglaunchprobe")]
const LAUNCHER_GRID_CLASS: u32 = 0x3C23_E928;
#[cfg(feature = "bglaunchprobe")]
const PAGEVIEW_CLASS: u32 = 0x3C35_471C;
#[cfg(feature = "bglaunchprobe")]
const EVENTDISPATCH_CLASS: u32 = 0x3C35_467C;

const W: usize = 432;
const H: usize = 514;
const PX: usize = 3;
const STRIDE: usize = W * PX;
const FRAME: usize = STRIDE * H;
const CF_RGB888: u32 = 15;
const DARKEN: u32 = 70;
const RADIUS: u32 = 12;

#[cfg(feature = "blurdiag")]
static TRIGGER: &[u8] = b"/data/chaos/blur_once\0";
#[cfg(feature = "blurdiag")]
static SNAPSHOT_PATH: &[u8] = b"/data/chaos/blur_snapshot.bin\0";
#[cfg(feature = "blurdiag")]
static FILTERED_PATH: &[u8] = b"/data/chaos/blur_filtered.bin\0";

/// 与 navdbg 已有字段隔离；每 tick 全量重写，避免 guest 覆盖单次诊断写。
const DIAG: usize = 0x3C7F_F200 + 0x80;
const DIAG_WORDS: usize = 51;
const D_MAGIC: usize = 0;
const D_TICK: usize = 1;
const D_STAGE: usize = 2;
const D_ERROR: usize = 3;
const D_ROOT: usize = 4;
const D_DISPLAY: usize = 5;
const D_ACTIVE: usize = 6;
const D_RENDER_BITS: usize = 7;
const D_LAYER: usize = 8;
const D_DESCRIPTOR: usize = 9;
const D_RESULT: usize = 10;
const D_DIMENSIONS: usize = 11;
const D_STRIDE: usize = 12;
const D_SIZE: usize = 13;
const D_DATA: usize = 14;
const D_ALLOCATION: usize = 15;
const D_NONZERO: usize = 16;
const D_HASH: usize = 17;
const D_CAPTURES: usize = 18;
const D_EXPORTED: usize = 19;
const D_REQUESTS: usize = 20;
const D_ROOT_FLAGS: usize = 21;
const D_COORDS: usize = 22;
const D_PENDING_FREE: usize = 23;
const D_FILTER_VISITED: usize = 24;
const D_FILTER_EXPORTED: usize = 25;
const D_PROBE_OWNER: usize = 26;
const D_PROBE_ADD_DRAW: usize = 27;
const D_PROBE_ADD_DELETE: usize = 28;
const D_DRAW_COUNT: usize = 29;
const D_DRAW_REJECT: usize = 30;
const D_EVENT_OBJ: usize = 31;
const D_EVENT_TARGET: usize = 32;
const D_EVENT_CODE: usize = 33;
const D_EVENT_GEN: usize = 34;
const D_EVENT_LAYER: usize = 35;
const D_CLIP_SAVED: usize = 36;
const D_CLIP_USED: usize = 40;
const D_CLIP_RESTORED: usize = 44;
const D_DRAW_IMAGE_CALLS: usize = 45;
const D_DRAW_SOURCE: usize = 46;
const D_DELETE_COUNT: usize = 47;
const D_PROBE_GENERATION: usize = 48;
const D_PROBE_READY: usize = 49;
const D_REJECT_REASON: usize = 50;

static mut FRAME_BUF: [u8; FRAME] = [0; FRAME];
static mut VALUES: [u32; DIAG_WORDS] = [0; DIAG_WORDS];
/// 系统模糊页当前配置：只有静态背景图模式（1）进入新后端。
static mut BLUR_ACTIVE: bool = false;
/// 位 0..3 = 启动器 / 控制中心 / 通知中心 / 小部件。
static mut ZONE_MASK: u32 = 0x0F;
static mut CAPTURING: bool = false;
static mut PENDING_FREE: u32 = 0;
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut PROBE_IMAGE: [u32; 5] = [0; 5];
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
const PROBE_SLOTS: usize = 6;
/// 当前共享背景源对应的表盘根；0 表示没有有效源。
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut SOURCE_ROOT: u32 = 0;
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut CAPTURE_PENDING: bool = false;
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut CAPTURE_TICK: u32 = 0;
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
#[derive(Clone, Copy)]
struct ProbeBinding {
    owner: u32,
    tag: u32,
}
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut BINDINGS: [ProbeBinding; PROBE_SLOTS] =
    [ProbeBinding { owner: 0, tag: 0 }; PROBE_SLOTS];
/// 低四位是绑定槽，高位是逐次递增的代号；旧对象事件会因代号不符被拒绝。
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut NEXT_TAG: u32 = 0x4247_0000;
/// 仅为诊断记录最后绑定的对象；绘制判定使用各槽自己的 BINDINGS。
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut PROBE_OWNER: u32 = 0;
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut PROBE_READY: bool = false;
/// 页面开合时主动整屏失效一次：系统新开页面只失效页面内容区，
/// 屏幕四周的底色不会被重画，模糊只落在内容卡片里。
#[cfg(feature = "bglaunchprobe")]
static mut LAST_OWNER: u32 = 0;
#[cfg(feature = "bglaunchprobe")]
static mut ROOT_KICK: u32 = 0;
/// 页面槽最后一次绘制所在拍。页面从静默转为绘制 = 刚被打开，
/// 这时才需要整屏重绘；页面常驻但隐藏时不会绘制。
#[cfg(feature = "bglaunchprobe")]
static mut LAST_PAGE_DRAW: u32 = 0;
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
static mut PROBE_DRAW: bool = true;

#[repr(C)]
struct PixelView {
    data: *mut u8,
    stride: usize,
    size: usize,
    allocation: u32,
}

#[repr(C)]
struct Buf {
    data: *mut u8,
    w: u32,
    h: u32,
    stride: u32,
    px_bytes: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Cfg {
    radius: u32,
    corner_radius: u32,
    quality: u32,
    warm_start: u32,
    skip: u32,
    round_out: u32,
}

// 内核改为 crate 内 Rust 实现（本机无 C 编译器时的等价替代）
unsafe fn syspatch_blur_cfg_default(cfg: *mut Cfg) {
    crate::blur_kernel::syspatch_blur_cfg_default(cfg as *mut crate::blur_kernel::Cfg)
}

unsafe fn syspatch_blur_run(buf: *const Buf, cfg: *const Cfg) -> u32 {
    crate::blur_kernel::syspatch_blur_run(
        buf as *const crate::blur_kernel::Buf,
        cfg as *const crate::blur_kernel::Cfg,
    )
}

type OpenFn = unsafe extern "C" fn(*const u8, i32, u32) -> i32;
type ReadFn = unsafe extern "C" fn(i32, *mut u8, u32) -> i32;
type CloseFn = unsafe extern "C" fn(i32) -> i32;
type UnlinkFn = unsafe extern "C" fn(*const u8) -> i32;

unsafe fn open_fn() -> OpenFn {
    core::mem::transmute(FW_OPEN | 1)
}

unsafe fn read_fn() -> ReadFn {
    core::mem::transmute(FW_READ | 1)
}

unsafe fn close_fn() -> CloseFn {
    core::mem::transmute(FW_CLOSE | 1)
}

unsafe fn unlink_fn() -> UnlinkFn {
    core::mem::transmute(FW_UNLINK | 1)
}

#[inline]
unsafe fn rd8(a: usize) -> u8 {
    core::ptr::read_volatile(a as *const u8)
}

#[inline]
unsafe fn rd16(a: usize) -> u16 {
    core::ptr::read_volatile(a as *const u16)
}

#[inline]
unsafe fn rd32(a: usize) -> u32 {
    core::ptr::read_volatile(a as *const u32)
}

#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
#[inline]
unsafe fn wr32(a: usize, v: u32) {
    core::ptr::write_volatile(a as *mut u32, v);
}

#[inline]
fn is_ram(p: u32) -> bool {
    (0x3C00_0000..0x3E00_0000).contains(&p) || (0x2000_0000..0x2020_0000).contains(&p)
}

unsafe fn name_is(ptr: u32, want: &[u8]) -> bool {
    if !is_ram(ptr) {
        return false;
    }
    let p = ptr as *const u8;
    for i in 0..want.len() {
        if core::ptr::read_volatile(p.add(i)) != want[i] {
            return false;
        }
    }
    core::ptr::read_volatile(p.add(want.len())) == 0
}

unsafe fn diag_set(index: usize, value: u32) {
    VALUES[index] = value;
}

unsafe fn publish_diag() {
    diag_set(D_MAGIC, 0x5047_5342); // "BSGP"
    diag_set(D_PENDING_FREE, PENDING_FREE);
    for i in 0..DIAG_WORDS {
        core::ptr::write_volatile((DIAG + i * 4) as *mut u32, VALUES[i]);
    }
}

unsafe fn display() -> u32 {
    let global = rd32(LAYER_GLOBAL_LITERAL);
    if !is_ram(global) {
        return 0;
    }
    let disp = rd32(global as usize + 0x14);
    diag_set(D_DISPLAY, disp);
    if is_ram(disp) {
        diag_set(D_ACTIVE, rd32(disp as usize + 0x2B0));
        disp
    } else {
        0
    }
}

/// 渲染中和尚未完成的 layer task 都不能采集；空 layer 或空任务链可以接受。
unsafe fn display_idle(disp: u32) -> bool {
    if !is_ram(disp) {
        return false;
    }
    let bits = rd8(disp as usize + 0x3A) as u32;
    diag_set(D_RENDER_BITS, bits);
    if bits & 2 != 0 {
        return false;
    }
    let mut layer = rd32(disp as usize + 0x2A0);
    diag_set(D_LAYER, layer);
    let mut count = 0u32;
    while layer != 0 {
        count += 1;
        if count > 16 || !is_ram(layer) {
            return false;
        }
        if rd32(layer as usize + 0x64) != 0 {
            return false;
        }
        layer = rd32(layer as usize + 0x6C);
    }
    bits & 2 == 0 && rd32(LAYER_GLOBAL_LITERAL) != 0
}

unsafe fn watchface_root() -> u32 {
    let root = rd32(WATCHFACE_ROOT_SLOT);
    diag_set(D_ROOT, root);
    if !is_ram(root) {
        return 0;
    }
    let class = rd32(root as usize);
    if !is_ram(class) || !name_is(rd32(class as usize + 0x14), b"obj") {
        return 0;
    }
    let x1 = rd32(root as usize + 0x1C) as i32;
    let y1 = rd32(root as usize + 0x20) as i32;
    let x2 = rd32(root as usize + 0x24) as i32;
    let y2 = rd32(root as usize + 0x28) as i32;
    diag_set(D_ROOT_FLAGS, rd32(root as usize + 0x2C));
    diag_set(D_COORDS, ((x1 as u32) & 0xFFFF) | (((y1 as u32) & 0xFFFF) << 16));
    if x1 != 0 || y1 != 0 || x2 != (W as i32 - 1) || y2 != (H as i32 - 1) {
        return 0;
    }
    root
}

/// 从稳定槽读取当前启动器，并验证 grid → pageview → eventdispatch → 活动屏。
/// 当前启动器页面容器（pageview）。这里优先绑 pageview 而不是 grid：
/// grid 在真机上可能是一张带边距的圆角卡片，绑它只能盖住卡片内部；
/// pageview 是整屏的，在它背景之后绘制才能把页面父层的黑底一起盖掉。
/// 图标签名只用于确认“这是启动器”，不再要求 grid 自身满屏。
#[cfg(feature = "bglaunchprobe")]
unsafe fn launcher_grid() -> u32 {
    let grid = rd32(LAUNCHER_GRID_SLOT);
    let page = rd32(LAUNCHER_PAGEVIEW_SLOT);
    if !is_ram(grid)
        || !is_ram(page)
        || rd32(grid as usize) != LAUNCHER_GRID_CLASS
        || rd32(grid as usize + 4) != page
        || rd32(page as usize) != PAGEVIEW_CLASS
    {
        return 0;
    }
    let dispatcher = rd32(page as usize + 4);
    if !is_ram(dispatcher) || rd32(dispatcher as usize) != EVENTDISPATCH_CLASS {
        return 0;
    }
    let screen = rd32(dispatcher as usize + 4);
    let disp = display();
    if !is_ram(screen)
        || !is_ram(disp)
        || rd32(disp as usize + 0x2B0) != screen
        || rd32(screen as usize) != LV_OBJ_CLASS
        || rd32(screen as usize + 4) != 0
    {
        return 0;
    }
    let grid_spec = rd32(grid as usize + 8);
    if !is_ram(grid_spec) {
        return 0;
    }
    let icons = rd32(grid_spec as usize);
    if !is_ram(icons) {
        return 0;
    }
    for n in 0..4 {
        let icon = rd32(icons as usize + n * 4);
        if !is_ram(icon)
            || rd32(icon as usize) != LV_IMAGE_CLASS
            || rd32(icon as usize + 4) != grid
        {
            return 0;
        }
    }
    // pageview 自身必须满屏，否则它的绘制区域仍是那张卡片，没有意义。
    if rd32(page as usize + 0x1C) != 0
        || rd32(page as usize + 0x20) != 0
        || rd32(page as usize + 0x24) != W as u32 - 1
        || rd32(page as usize + 0x28) != H as u32 - 1
    {
        return 0;
    }
    page
}

/// 当前控制中心全屏 pageview：pageview → eventdispatch → 活动屏。
///  DRAW_MAIN_END 落在它自身背景之后、九个原生按钮子对象之前。
#[cfg(feature = "bglaunchprobe")]
unsafe fn control_center_page() -> u32 {
    let page = rd32(CONTROL_CENTER_PAGE_SLOT);
    if !is_ram(page)
        || rd32(page as usize) != PAGEVIEW_CLASS
        || rd32(CONTROL_CENTER_PAGE_SLOT + 0x34) != page
        || rd32(page as usize + 0x1C) != 0
        || rd32(page as usize + 0x20) != 0
        || rd32(page as usize + 0x24) != W as u32 - 1
        || rd32(page as usize + 0x28) != H as u32 - 1
    {
        return 0;
    }
    let dispatcher = rd32(page as usize + 4);
    if !is_ram(dispatcher) || rd32(dispatcher as usize) != EVENTDISPATCH_CLASS {
        return 0;
    }
    let screen = rd32(dispatcher as usize + 4);
    let disp = display();
    if !is_ram(screen)
        || !is_ram(disp)
        || rd32(disp as usize + 0x2B0) != screen
        || rd32(screen as usize) != LV_OBJ_CLASS
        || rd32(screen as usize + 4) != 0
    {
        return 0;
    }
    page
}

/// 可见通知页的全屏 xwin。图标和文字都是其子对象，在本对象背景之后绘制。
#[cfg(feature = "bglaunchprobe")]
unsafe fn notification_xwin() -> u32 {
    let xwin = rd32(NOTIFICATION_XWIN_SLOT);
    let parent = rd32(NOTIFICATION_PARENT_SLOT);
    let root = rd32(NOTIFICATION_ROOT_SLOT);
    if !is_ram(xwin)
        || !is_ram(parent)
        || !is_ram(root)
        || rd32(xwin as usize) != XWIN_CLASS
        || rd32(xwin as usize + 4) != parent
        || rd32(parent as usize) != LV_OBJ_CLASS
        || rd32(parent as usize + 4) != root
        || rd32(root as usize) != LV_OBJ_CLASS
        || rd32(xwin as usize + 0x1C) != 0
        || rd32(xwin as usize + 0x20) != 0
        || rd32(xwin as usize + 0x24) != W as u32 - 1
        || rd32(xwin as usize + 0x28) != H as u32 - 1
        || rd32(parent as usize + 0x20) != 0
    {
        return 0;
    }
    let page = rd32(root as usize + 4);
    if !is_ram(page) || rd32(page as usize) != PAGEVIEW_CLASS {
        return 0;
    }
    let dispatcher = rd32(page as usize + 4);
    if !is_ram(dispatcher) || rd32(dispatcher as usize) != EVENTDISPATCH_CLASS {
        return 0;
    }
    let screen = rd32(dispatcher as usize + 4);
    let disp = display();
    if !is_ram(screen)
        || !is_ram(disp)
        || rd32(disp as usize + 0x2B0) != screen
        || rd32(screen as usize) != LV_OBJ_CLASS
        || rd32(screen as usize + 4) != 0
    {
        return 0;
    }
    xwin
}

/// 可见小部件页的外层全屏 xwin；不能绑到带顶部偏移的内层窗口。
#[cfg(feature = "bglaunchprobe")]
unsafe fn widget_xwin() -> u32 {
    let outer = rd32(WIDGET_OUTER_SLOT);
    let inner = rd32(WIDGET_INNER_SLOT);
    let parent = rd32(WIDGET_PARENT_SLOT);
    let root = rd32(WIDGET_ROOT_SLOT);
    if !is_ram(outer)
        || !is_ram(inner)
        || !is_ram(parent)
        || !is_ram(root)
        || rd32(outer as usize) != XWIN_CLASS
        || rd32(inner as usize) != XWIN_CLASS
        || rd32(outer as usize + 4) != parent
        || rd32(inner as usize + 4) != outer
        || rd32(parent as usize) != LV_OBJ_CLASS
        || rd32(parent as usize + 4) != root
        || rd32(root as usize) != LV_OBJ_CLASS
        || rd32(outer as usize + 0x1C) != 0
        || rd32(outer as usize + 0x20) != 0
        || rd32(outer as usize + 0x24) != W as u32 - 1
        || rd32(outer as usize + 0x28) != H as u32 - 1
        || rd32(parent as usize + 0x20) != 0
    {
        return 0;
    }
    let common = rd32(root as usize + 4);
    if !is_ram(common) || rd32(common as usize) != LV_OBJ_CLASS {
        return 0;
    }
    let page = rd32(common as usize + 4);
    if !is_ram(page) || rd32(page as usize) != PAGEVIEW_CLASS {
        return 0;
    }
    let dispatcher = rd32(page as usize + 4);
    if !is_ram(dispatcher) || rd32(dispatcher as usize) != EVENTDISPATCH_CLASS {
        return 0;
    }
    let screen = rd32(dispatcher as usize + 4);
    let disp = display();
    if !is_ram(screen)
        || !is_ram(disp)
        || rd32(disp as usize + 0x2B0) != screen
        || rd32(screen as usize) != LV_OBJ_CLASS
        || rd32(screen as usize + 4) != 0
    {
        return 0;
    }
    outer
}

/// 内层窗口也画一次，覆盖它自己的不透明底色；顶部外层绑定仍保留。
#[cfg(feature = "bglaunchprobe")]
unsafe fn widget_inner(outer: u32) -> u32 {
    let inner = rd32(WIDGET_INNER_SLOT);
    if outer == 0 || !is_ram(inner) {
        return 0;
    }
    let y1 = rd32(inner as usize + 0x20);
    if rd32(inner as usize) != XWIN_CLASS
        || rd32(inner as usize + 4) != outer
        || rd32(inner as usize + 0x1C) != 0
        || y1 >= H as u32
        || rd32(inner as usize + 0x24) != W as u32 - 1
        || rd32(inner as usize + 0x28) != H as u32 - 1
    {
        return 0;
    }
    inner
}

/// 活动屏自身：全屏、无父对象。绑定它后，所有透明底页面都能露出模糊，
/// 不再依赖每个页面各自的全屏容器（新页面/控制中心也能覆盖）。
#[cfg(feature = "bglaunchprobe")]
unsafe fn active_screen() -> u32 {
    let disp = display();
    if !is_ram(disp) {
        return 0;
    }
    let screen = rd32(disp as usize + 0x2B0);
    if !is_ram(screen)
        || rd32(screen as usize) != LV_OBJ_CLASS
        || rd32(screen as usize + 4) != 0
        || rd32(screen as usize + 0x1C) != 0
        || rd32(screen as usize + 0x20) != 0
        || rd32(screen as usize + 0x24) != W as u32 - 1
        || rd32(screen as usize + 0x28) != H as u32 - 1
    {
        return 0;
    }
    screen
}

/// 校验 lv_draw_buf_t 的 24 字节公开布局并返回实际像素视图。
unsafe fn descriptor_view(desc: u32) -> Option<PixelView> {
    if !is_ram(desc) {
        return None;
    }
    let header = rd32(desc as usize);
    let packed = rd32(desc as usize + 4);
    let stride = rd16(desc as usize + 8) as usize;
    let size = rd32(desc as usize + 0x0C) as usize;
    let data = rd32(desc as usize + 0x10);
    let allocation = rd32(desc as usize + 0x14);
    diag_set(D_DESCRIPTOR, desc);
    diag_set(D_DIMENSIONS, packed);
    diag_set(D_STRIDE, stride as u32);
    diag_set(D_SIZE, size as u32);
    diag_set(D_DATA, data);
    diag_set(D_ALLOCATION, allocation);
    if header & 0xFF != 0x19
        || (header >> 8) & 0xFF != CF_RGB888
        || packed != ((H as u32) << 16 | W as u32)
        || stride < STRIDE
        || stride > 2048
        || size < stride * H
        || size > 1024 * 1024
        || !is_ram(data)
        || !is_ram(allocation)
        || data < allocation
        || data - allocation > 63
    {
        return None;
    }
    Some(PixelView {
        data: data as *mut u8,
        stride,
        size,
        allocation,
    })
}

unsafe fn destroy_buf(desc: u32) {
    if desc != 0 {
        let destroy: unsafe extern "C" fn(u32) = core::mem::transmute(LV_DRAW_BUF_DESTROY | 1);
        destroy(desc);
    }
}

unsafe fn maintain_free() {
    if PENDING_FREE == 0 || CAPTURING {
        return;
    }
    let disp = display();
    if display_idle(disp) {
        let desc = PENDING_FREE;
        PENDING_FREE = 0;
        destroy_buf(desc);
    }
}

/// 将任意合法 stride 的快照整理为连续 RGB888，同时统计非黑像素和哈希。
unsafe fn copy_and_measure(view: &PixelView) -> (u32, u32, bool) {
    let dst = core::ptr::addr_of_mut!(FRAME_BUF) as *mut u8;
    let mut nonzero = 0u32;
    let mut hash = 0x811C_9DC5u32;
    let first = [
        core::ptr::read_volatile(view.data),
        core::ptr::read_volatile(view.data.add(1)),
        core::ptr::read_volatile(view.data.add(2)),
    ];
    let mut varied = false;
    for y in 0..H {
        let src = view.data.add(y * view.stride);
        for x in 0..STRIDE {
            let v = core::ptr::read_volatile(src.add(x));
            core::ptr::write_volatile(dst.add(y * STRIDE + x), v);
            hash = (hash ^ v as u32).wrapping_mul(0x0100_0193);
        }
        for x in 0..W {
            let p = dst.add(y * STRIDE + x * PX);
            let b = core::ptr::read_volatile(p);
            let g = core::ptr::read_volatile(p.add(1));
            let r = core::ptr::read_volatile(p.add(2));
            if b != 0 || g != 0 || r != 0 {
                nonzero += 1;
            }
            if b != first[0] || g != first[1] || r != first[2] {
                varied = true;
            }
        }
    }
    (nonzero, hash, varied)
}

unsafe fn write_full(fd: i32, mut data: *const u8, mut len: usize) -> bool {
    let write: unsafe extern "C" fn(i32, *const u8, u32) -> i32 = core::mem::transmute(FW_WRITE | 1);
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

/// 临时诊断导出：12 字节 LVGL 图片头 + 连续 RGB888 像素。仅回归版本启用。
#[cfg(feature = "blurdiag")]
unsafe fn export_frame(path: &[u8]) -> bool {
    let fd = open_fn()(path.as_ptr(), 6, 0o640);
    if fd < 0 {
        return false;
    }
    let mut header = [0u8; 12];
    header[0] = 0x19;
    header[1] = CF_RGB888 as u8;
    header[4..6].copy_from_slice(&(W as u16).to_le_bytes());
    header[6..8].copy_from_slice(&(H as u16).to_le_bytes());
    header[8..10].copy_from_slice(&(STRIDE as u16).to_le_bytes());
    let ok = write_full(fd, header.as_ptr(), header.len())
        && write_full(fd, core::ptr::addr_of!(FRAME_BUF) as *const u8, FRAME);
    let _ = close_fn()(fd);
    ok
}

unsafe fn filter_frame() -> u32 {
    let mut cfg = Cfg::default();
    syspatch_blur_cfg_default(&mut cfg);
    cfg.radius = RADIUS;
    cfg.quality = 2;
    cfg.skip = 1;
    cfg.warm_start = 1;
    cfg.round_out = 0;
    let buf = Buf {
        data: core::ptr::addr_of_mut!(FRAME_BUF) as *mut u8,
        w: W as u32,
        h: H as u32,
        stride: STRIDE as u32,
        px_bytes: PX as u32,
    };
    let visited = syspatch_blur_run(&buf, &cfg);
    let pixels = core::ptr::addr_of_mut!(FRAME_BUF) as *mut u8;
    for i in 0..FRAME {
        let v = core::ptr::read_volatile(pixels.add(i)) as u32;
        core::ptr::write_volatile(pixels.add(i), ((v * DARKEN) / 100) as u8);
    }
    visited
}

unsafe fn fail(error: u32) {
    diag_set(D_ERROR, error);
}

/// 截屏时的采集根：0 表示按默认（表盘根）抓。
static mut CAPTURE_ROOT: u32 = 0;

/// 抓一帧活动屏的原始画面（不做模糊、不改暗）到 `FRAME_BUF`。
/// 供截屏模块使用；失败时 `FRAME_BUF` 内容不可信。
pub unsafe fn grab_screen() -> bool {
    let get: unsafe extern "C" fn(u32) -> u32 = core::mem::transmute(0x0C0C_EA9Dusize);
    let screen = get(0);
    if screen == 0 {
        return false;
    }
    CAPTURE_ROOT = screen;
    let ok = capture_probe(false);
    CAPTURE_ROOT = 0;
    ok
}

/// `FRAME_BUF` 的只读视图：(基址, 宽, 高, 行字节数)。像素为 BGR 顺序。
pub unsafe fn frame() -> (*const u8, usize, usize, usize) {
    (
        core::ptr::addr_of!(FRAME_BUF) as *const u8,
        W,
        H,
        STRIDE,
    )
}

unsafe fn capture_probe(filter: bool) -> bool {
    diag_set(D_ERROR, 0);
    diag_set(D_STAGE, 1);
    diag_set(D_RESULT, 0);
    diag_set(D_EXPORTED, 0);
    diag_set(D_FILTER_VISITED, 0);
    diag_set(D_FILTER_EXPORTED, 0);
    diag_set(D_NONZERO, 0);
    diag_set(D_HASH, 0);
    if CAPTURING || PENDING_FREE != 0 {
        fail(1);
        return false;
    }
    let disp = display();
    if disp == 0 {
        fail(2);
        return false;
    }
    if !display_idle(disp) {
        fail(3);
        return false;
    }
    // 默认抓表盘根（模糊的输入就只有表盘）；截屏时由 grab_screen 指定活动屏。
    let root = if CAPTURE_ROOT != 0 { CAPTURE_ROOT } else { watchface_root() };
    if root == 0 {
        fail(4);
        return false;
    }
    diag_set(D_STAGE, 2);
    let create: unsafe extern "C" fn(u32, u32, u32, u32) -> u32 =
        core::mem::transmute(LV_DRAW_BUF_CREATE | 1);
    let desc = create(W as u32, H as u32, CF_RGB888, 0);
    diag_set(D_DESCRIPTOR, desc);
    if desc == 0 {
        fail(5);
        return false;
    }
    let view = match descriptor_view(desc) {
        Some(v) => v,
        None => {
            fail(6);
            destroy_buf(desc);
            return false;
        }
    };
    // 防止未写满的快照被旧内容误判为有效。
    core::ptr::write_bytes(view.data, 0, view.size);
    diag_set(D_STAGE, 3);
    CAPTURING = true;
    diag_set(D_CAPTURES, VALUES[D_CAPTURES].wrapping_add(1));
    publish_diag();
    let snapshot: unsafe extern "C" fn(u32, u32, u32) -> i32 =
        core::mem::transmute(LV_SNAPSHOT_TAKE_TO_BUF | 1);
    let result = snapshot(root, CF_RGB888, desc);
    diag_set(D_RESULT, result as u32);
    diag_set(D_STAGE, 4);
    CAPTURING = false;
    if !display_idle(display()) {
        PENDING_FREE = desc;
        fail(7);
        return false;
    }
    if result != 1 {
        fail(8);
        destroy_buf(desc);
        return false;
    }
    if watchface_root() != root {
        fail(9);
        destroy_buf(desc);
        return false;
    }
    let view = match descriptor_view(desc) {
        Some(v) => v,
        None => {
            fail(10);
            destroy_buf(desc);
            return false;
        }
    };
    diag_set(D_STAGE, 5);
    let (nonzero, hash, varied) = copy_and_measure(&view);
    diag_set(D_NONZERO, nonzero);
    diag_set(D_HASH, hash);
    if nonzero == 0 || !varied {
        fail(11);
        destroy_buf(desc);
        return false;
    }
    diag_set(D_STAGE, 6);
    #[cfg(feature = "blurdiag")]
    let exported = export_frame(SNAPSHOT_PATH);
    #[cfg(feature = "blurdiag")]
    diag_set(D_EXPORTED, exported as u32);
    destroy_buf(desc);
    #[cfg(feature = "blurdiag")]
    if !exported {
        fail(12);
        return false;
    }
    if !filter {
        #[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
        probe_publish_frame(root);
        diag_set(D_STAGE, 9);
        return true;
    }
    // 保留既有最高画质参数；只处理独立表盘源，不读取或改写合成帧。
    diag_set(D_STAGE, 7);
    let visited = filter_frame();
    diag_set(D_FILTER_VISITED, visited);
    if visited == 0 {
        fail(13);
        return false;
    }
    diag_set(D_STAGE, 8);
    #[cfg(feature = "blurdiag")]
    let filtered = export_frame(FILTERED_PATH);
    #[cfg(feature = "blurdiag")]
    diag_set(D_FILTER_EXPORTED, filtered as u32);
    #[cfg(feature = "blurdiag")]
    if !filtered {
        fail(14);
        return false;
    }
    #[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
    probe_publish_frame(root);
    diag_set(D_STAGE, 9);
    true
}

#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
unsafe fn probe_publish_frame(root: u32) {
    PROBE_IMAGE[0] = 0x0000_0F19;
    PROBE_IMAGE[1] = W as u32 | ((H as u32) << 16);
    PROBE_IMAGE[2] = STRIDE as u32;
    PROBE_IMAGE[3] = FRAME as u32;
    PROBE_IMAGE[4] = core::ptr::addr_of!(FRAME_BUF) as u32;
    PROBE_READY = true;
    SOURCE_ROOT = root;
    diag_set(D_PROBE_READY, 1);
}

/// 临时 DRAW 探针：在 Chaos 内容容器自身背景之后、子卡片之前画内存图片。
/// 回调内不做快照、滤波、文件 I/O 或分配；clip 四字段必须逐字恢复。
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
extern "C" fn probe_event(event: *mut u8) -> i32 {
    unsafe {
        if !is_ram(event as u32) {
            return 0;
        }
        let e = event as usize;
        let obj = rd32(e);
        let target = rd32(e + 4);
        let code = (rd16(e + 8) & 0x7FFF) as u32;
        let generation = rd32(e + 12);
        if code == DRAW_MAIN_END {
            diag_set(D_EVENT_OBJ, obj);
            diag_set(D_EVENT_TARGET, target);
            diag_set(D_EVENT_CODE, code);
            diag_set(D_EVENT_GEN, generation);
            diag_set(D_EVENT_LAYER, rd32(e + 16));
        }
        let slot = (generation & 0x0F) as usize;
        if slot >= PROBE_SLOTS {
            diag_set(D_REJECT_REASON, 7);
            diag_set(D_DRAW_REJECT, VALUES[D_DRAW_REJECT].wrapping_add(1));
            return 0;
        }
        let binding = BINDINGS[slot];
        if obj != binding.owner {
            diag_set(D_REJECT_REASON, 1);
            diag_set(D_DRAW_REJECT, VALUES[D_DRAW_REJECT].wrapping_add(1));
            return 0;
        }
        if target != obj {
            diag_set(D_REJECT_REASON, 2);
            diag_set(D_DRAW_REJECT, VALUES[D_DRAW_REJECT].wrapping_add(1));
            return 0;
        }
        if generation != binding.tag {
            diag_set(D_REJECT_REASON, 3);
            diag_set(D_DRAW_REJECT, VALUES[D_DRAW_REJECT].wrapping_add(1));
            return 0;
        }
        if code == EVENT_DELETE {
            BINDINGS[slot].owner = 0;
            BINDINGS[slot].tag = 0;
            if PROBE_OWNER == obj {
                PROBE_OWNER = 0;
                diag_set(D_PROBE_OWNER, 0);
            }
            diag_set(D_PROBE_GENERATION, 0);
            diag_set(D_DELETE_COUNT, VALUES[D_DELETE_COUNT].wrapping_add(1));
            return 0;
        }
        if code != DRAW_MAIN_END || !PROBE_READY || !PROBE_DRAW {
            diag_set(D_REJECT_REASON, 4);
            diag_set(D_DRAW_REJECT, VALUES[D_DRAW_REJECT].wrapping_add(1));
            return 0;
        }
        // 页面从长时间静默转为绘制 = 刚被打开。此时系统只失效了内容卡片，
        // 安排一次整屏失效，让四周底色也重新画上模糊。
        #[cfg(feature = "bglaunchprobe")]
        if slot < 5 {
            let now = VALUES[D_TICK];
            if LAST_PAGE_DRAW == 0 || now.wrapping_sub(LAST_PAGE_DRAW) > 60 {
                ROOT_KICK = 3;
            }
            LAST_PAGE_DRAW = now;
        }
        let layer = rd32(e + 16);
        if !is_ram(layer) {
            diag_set(D_REJECT_REASON, 5);
            diag_set(D_DRAW_REJECT, VALUES[D_DRAW_REJECT].wrapping_add(1));
            return 0;
        }
        let bounds = [0i32, 0, W as i32 - 1, H as i32 - 1];
        let mut saved = [0i32; 4];
        let mut clip = [0i32; 4];
        for i in 0..4 {
            saved[i] = rd32(layer as usize + 24 + i * 4) as i32;
            clip[i] = if i < 2 {
                saved[i].max(bounds[i])
            } else {
                saved[i].min(bounds[i])
            };
            diag_set(D_CLIP_SAVED + i, saved[i] as u32);
            diag_set(D_CLIP_USED + i, clip[i] as u32);
        }
        diag_set(D_DRAW_COUNT, VALUES[D_DRAW_COUNT].wrapping_add(1));
        diag_set(D_CLIP_RESTORED, 0);
        if clip[0] > clip[2] || clip[1] > clip[3] {
            diag_set(D_REJECT_REASON, 6);
            return 0;
        }
        for i in 0..4 {
            wr32(layer as usize + 24 + i * 4, clip[i] as u32);
        }
        let mut descriptor = [0u8; 92];
        let init: unsafe extern "C" fn(*mut u8) =
            core::mem::transmute(LV_DRAW_IMAGE_DSC_INIT | 1);
        init(descriptor.as_mut_ptr());
        wr32(descriptor.as_mut_ptr() as usize + 0x1C, core::ptr::addr_of!(PROBE_IMAGE) as u32);
        core::ptr::write_volatile(descriptor.as_mut_ptr().add(0x58), 0xFF);
        let source_area = [0i32, 0, W as i32 - 1, H as i32 - 1];
        diag_set(D_DRAW_SOURCE, core::ptr::addr_of!(PROBE_IMAGE) as u32);
        let draw: unsafe extern "C" fn(u32, *const u8, *const i32) =
            core::mem::transmute(LV_DRAW_IMAGE | 1);
        draw(layer, descriptor.as_ptr(), source_area.as_ptr());
        diag_set(D_DRAW_IMAGE_CALLS, VALUES[D_DRAW_IMAGE_CALLS].wrapping_add(1));
        let mut restored = true;
        for i in 0..4 {
            wr32(layer as usize + 24 + i * 4, saved[i] as u32);
            restored &= rd32(layer as usize + 24 + i * 4) as i32 == saved[i];
        }
        diag_set(D_CLIP_RESTORED, restored as u32);
    }
    0
}

#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
unsafe fn probe_bind_slot(slot: usize, owner: u32) {
    if slot >= PROBE_SLOTS || !is_ram(owner) || owner == BINDINGS[slot].owner {
        return;
    }
    NEXT_TAG = NEXT_TAG.wrapping_add(0x10) & 0xFFFF_FFF0;
    let tag = NEXT_TAG | slot as u32;
    BINDINGS[slot] = ProbeBinding { owner, tag };
    PROBE_OWNER = owner;
    diag_set(D_PROBE_OWNER, owner);
    diag_set(D_PROBE_GENERATION, tag);
    if !PROBE_READY {
        #[cfg(all(feature = "bgdrawprobe", not(feature = "bglaunchprobe")))]
        {
            let pixels = core::ptr::addr_of_mut!(FRAME_BUF) as *mut u8;
            for y in 0..H {
                for x in 0..W {
                    let p = pixels.add(y * STRIDE + x * PX);
                    let alternate = ((x / 16) + (y / 16)) & 1 != 0;
                    let grid = x % 16 == 0 || y % 16 == 0;
                    let (b, g, r) = if grid {
                        (0xE0, 0xE0, 0xE0)
                    } else if alternate {
                        (0xC0, 0x50, 0x20)
                    } else {
                        (0x20, 0x50, 0xC0)
                    };
                    core::ptr::write_volatile(p, b);
                    core::ptr::write_volatile(p.add(1), g);
                    core::ptr::write_volatile(p.add(2), r);
                }
            }
            probe_publish_frame(0);
        }
        // 真实区域：等表盘快照发布后由 poll 统一 invalidate，先不出任何占位背景。
        #[cfg(feature = "bglaunchprobe")]
        {
            CAPTURE_PENDING = true;
        }
    }
    let add: unsafe extern "C" fn(u32, u32, u32, u32) -> u32 =
        core::mem::transmute(ADD_EVENT | 1);
    let draw = add(owner, probe_event as *const () as usize as u32, DRAW_MAIN_END, tag);
    let delete = add(owner, probe_event as *const () as usize as u32, EVENT_DELETE, tag);
    diag_set(D_PROBE_ADD_DRAW, draw);
    diag_set(D_PROBE_ADD_DELETE, delete);
    if draw == 0 || delete == 0 {
        BINDINGS[slot] = ProbeBinding { owner: 0, tag: 0 };
        if PROBE_OWNER == owner {
            PROBE_OWNER = 0;
            diag_set(D_PROBE_OWNER, 0);
        }
        fail(15);
    } else if PROBE_READY {
        invalidate_obj(owner);
    }
}

/// 关闭区域：先清身份让 DRAW 回调立刻拒绝，再正式失效对象区域让原生背景重画。
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
unsafe fn probe_unbind_slot(slot: usize) {
    if slot >= PROBE_SLOTS {
        return;
    }
    let owner = BINDINGS[slot].owner;
    if owner == 0 {
        return;
    }
    BINDINGS[slot] = ProbeBinding { owner: 0, tag: 0 };
    if PROBE_OWNER == owner {
        PROBE_OWNER = 0;
        diag_set(D_PROBE_OWNER, 0);
    }
    diag_set(D_PROBE_GENERATION, 0);
    invalidate_obj(owner);
}

/// 不依赖 lv_obj_invalidate 的失效入口：同一拍内 add→clear HIDDEN，净状态不变。
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
unsafe fn invalidate_obj(obj: u32) {
    if !is_ram(obj) {
        return;
    }
    // 已隐藏的对象不会绘制，不需要也不会被这次失效重新显示。
    if rd32(obj as usize + OBJ_FLAGS) & OBJ_FLAG_HIDDEN != 0 {
        return;
    }
    let set: unsafe extern "C" fn(u32, u32) = core::mem::transmute(FW_SET_FLAG | 1);
    let clr: unsafe extern "C" fn(u32, u32) = core::mem::transmute(FW_CLR_FLAG | 1);
    set(obj, OBJ_FLAG_HIDDEN);
    clr(obj, OBJ_FLAG_HIDDEN);
}

#[cfg(feature = "bgdrawprobe")]
pub unsafe fn probe_bind(owner: u32) {
    probe_bind_slot(0, owner);
}

/// 系统模糊页配置变更入口：只登记目标状态，绑定/摘除与采集在 poll 中完成。
/// 只有静态背景图模式（1）进入新后端；其余模式保持原生背景。
pub unsafe fn configure(mode: u32, mask: u32) {
    ZONE_MASK = mask & 0x0F;
    BLUR_ACTIVE = mode == 1;
    diag_set(D_REQUESTS, VALUES[D_REQUESTS].wrapping_add(1));
}

/// 所有区域解绑后回收共享源：先停止 DRAW 使用；渲染未静默时留到下一拍再回收。
#[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
unsafe fn retire_shared() {
    if !PROBE_READY && SOURCE_ROOT == 0 {
        return;
    }
    let disp = display();
    if disp != 0 && !display_idle(disp) {
        return;
    }
    clear_screen_bg();
    PROBE_READY = false;
    SOURCE_ROOT = 0;
    PROBE_IMAGE = [0; 5];
    diag_set(D_PROBE_READY, 0);
}

/// 系统样式入口：与 lib.rs 里设底色/宽高同一个函数。
const SET_PROP: usize = 0x0037_E409;
/// 背景图属性号（与 magic 模块在同一固件上使用的编号一致）：
/// 0x28 图片源、0x29 图片不透明度、0x2C 平铺、0x1D 背景不透明度。
#[cfg(feature = "bglaunchprobe")]
const P_BG_IMAGE_SRC: u32 = 0x28;
#[cfg(feature = "bglaunchprobe")]
const P_BG_IMAGE_OPA: u32 = 0x29;
#[cfg(feature = "bglaunchprobe")]
const P_BG_IMAGE_TILED: u32 = 0x2C;

/// 把模糊图直接设成页面对象的“背景图”，交给系统自己绘制。
/// 页面对象是整屏且不透明的，样式背景会铺满它的全部区域，
/// 不再受局部重绘裁剪区限制（DRAW 回调只能画到被失效的卡片里）。
#[cfg(feature = "bglaunchprobe")]
static mut APPLIED: [u32; PROBE_SLOTS] = [0; PROBE_SLOTS];

#[cfg(feature = "bglaunchprobe")]
unsafe fn apply_bg(obj: u32) {
    if !is_ram(obj) {
        return;
    }
    let set: unsafe extern "C" fn(u32, u32, u32, u32) -> u32 =
        core::mem::transmute(SET_PROP);
    set(obj, P_BG_IMAGE_SRC, core::ptr::addr_of!(PROBE_IMAGE) as u32, 0);
    set(obj, P_BG_IMAGE_OPA, 0xFF, 0);
    set(obj, P_BG_IMAGE_TILED, 0, 0);
    set(obj, 0x1D, 0xFF, 0);
    invalidate_obj(obj);
}

/// 关闭模糊时把页面背景图摘掉，避免留下一张过期快照。
#[cfg(feature = "bglaunchprobe")]
unsafe fn clear_screen_bg() {
    let set: unsafe extern "C" fn(u32, u32, u32, u32) -> u32 =
        core::mem::transmute(SET_PROP);
    for slot in 0..PROBE_SLOTS {
        let owner = APPLIED[slot];
        if owner != 0 {
            set(owner, P_BG_IMAGE_SRC, 0, 0);
            invalidate_obj(owner);
            APPLIED[slot] = 0;
        }
    }
}

/// 小部件卡片玻璃化：半透明白底 + 大圆角，让底层模糊透上来。
#[cfg(all(feature = "glassprobe", feature = "bglaunchprobe"))]
static mut GLASS: [u32; 8] = [0; 8];

#[cfg(all(feature = "glassprobe", feature = "bglaunchprobe"))]
unsafe fn glass_tick() {
    let inner = rd32(WIDGET_INNER_SLOT);
    if !is_ram(inner) {
        return;
    }
    let spec = rd32(inner as usize + 8);
    if !is_ram(spec) {
        return;
    }
    let arr = rd32(spec as usize);
    if !is_ram(arr) {
        return;
    }
    let set: unsafe extern "C" fn(u32, u32, u32, u32) -> u32 =
        core::mem::transmute(SET_PROP);
    let mut i = 0usize;
    while i < GLASS.len() {
        let o = rd32(arr as usize + i * 4);
        if !is_ram(o) || rd32(o as usize + 4) != inner {
            break;
        }
        let class = rd32(o as usize);
        if is_ram(class) && name_is(rd32(class as usize + 0x14), b"widgetview") {
            if GLASS[i] != o {
                set(o, 0x1C, 0xFF_FFFF, 0); // 白色底
                set(o, 0x1D, 34, 0);        // 约 13% 不透明度
                set(o, 0x00, 30, 0);        // 圆角
                invalidate_obj(o);
                GLASS[i] = o;
            }
        }
        i += 1;
    }
}

pub unsafe fn poll() {
    diag_set(D_TICK, VALUES[D_TICK].wrapping_add(1));
    maintain_free();
    #[cfg(feature = "bglaunchprobe")]
    {
        let widget = widget_xwin();
        let owners = [
            launcher_grid(),
            control_center_page(),
            notification_xwin(),
            widget,
            widget_inner(widget),
            active_screen(),
        ];
        // 槽 0..3 对应区域位 0..3；槽 4 是内层窗口，跟随小部件位；
        // 槽 5 是活动屏兜底，任一区域开启即覆盖所有透明底页面。
        for slot in 0..PROBE_SLOTS {
            let enabled = if slot + 1 < PROBE_SLOTS {
                let zone = if slot < 4 { slot } else { 3 };
                BLUR_ACTIVE && (ZONE_MASK >> zone) & 1 != 0
            } else {
                BLUR_ACTIVE && ZONE_MASK & 0x0F != 0
            };
            if enabled && owners[slot] != 0 {
                probe_bind_slot(slot, owners[slot]);
            } else {
                probe_unbind_slot(slot);
            }
        }
        #[cfg(feature = "glassprobe")]
        glass_tick();
        // 新页面打开时系统只失效其内容区，四周底色不会重画，模糊就只落在卡片里。
        // 绑定变化后延迟几拍，等页面排版完成，再把活动屏整屏失效一次。
        if PROBE_OWNER != LAST_OWNER {
            LAST_OWNER = PROBE_OWNER;
            if PROBE_OWNER != 0 {
                ROOT_KICK = 4;
            }
        }
        if ROOT_KICK != 0 {
            ROOT_KICK -= 1;
            if ROOT_KICK == 0 {
                let screen = active_screen();
                if screen != 0 {
                    invalidate_obj(screen);
                }
            }
        }
        let mut bound = false;
        for slot in 0..PROBE_SLOTS {
            bound |= BINDINGS[slot].owner != 0;
        }
        if !bound {
            // 所有区域解绑后才释放共享源；仍在采集时留到下一拍。
            retire_shared();
            CAPTURE_PENDING = false;
        } else {
            let root = watchface_root();
            if PROBE_READY && root != 0 && root != SOURCE_ROOT {
                // 表盘身份变化：旧源不再代表当前背景。转场瞬间 root 读不到时保留旧源，
                // 避免无效重采（采集→重绘→再采集自激）。
                retire_shared();
            }
            if !PROBE_READY {
                CAPTURE_PENDING = true;
            }
            if CAPTURE_PENDING && CAPTURE_TICK == 0 {
                if capture_probe(true) {
                    CAPTURE_PENDING = false;
                    APPLIED = [0; PROBE_SLOTS];
                    for slot in 0..PROBE_SLOTS {
                        let owner = BINDINGS[slot].owner;
                        if owner != 0 {
                            invalidate_obj(owner);
                        }
                    }
                } else {
                    // 渲染未静默等瞬时失败：每 10 拍重试，避免每拍重采集。
                    CAPTURE_TICK = 1;
                }
            } else if CAPTURE_TICK != 0 {
                CAPTURE_TICK = (CAPTURE_TICK + 1) % 10;
            }
            // 把模糊图设成绑定页面对象的背景图：整屏样式背景，不受重绘裁剪影响。
            if PROBE_READY {
                for slot in 0..PROBE_SLOTS {
                    let owner = BINDINGS[slot].owner;
                    if owner == 0 {
                        APPLIED[slot] = 0;
                    } else if APPLIED[slot] != owner {
                        apply_bg(owner);
                        APPLIED[slot] = owner;
                    }
                }
            }
        }
    }
    #[cfg(feature = "blurdiag")]
    {
        let fd = open_fn()(TRIGGER.as_ptr(), 1, 0);
        if fd >= 0 {
            let mut b = [0u8; 1];
            let n = read_fn()(fd, b.as_mut_ptr(), 1);
            let _ = close_fn()(fd);
            let _ = unlink_fn()(TRIGGER.as_ptr());
            if n == 1 {
                match b[0] {
                    b'S' => {
                        diag_set(D_REQUESTS, VALUES[D_REQUESTS].wrapping_add(1));
                        let _ = capture_probe(true);
                    }
                    #[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
                    b'N' => {
                        PROBE_DRAW = false;
                    }
                    #[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
                    b'U' => {
                        diag_set(D_REQUESTS, VALUES[D_REQUESTS].wrapping_add(1));
                        if capture_probe(false) {
                            PROBE_DRAW = true;
                        }
                    }
                    #[cfg(any(feature = "bgdrawprobe", feature = "bglaunchprobe"))]
                    b'B' => {
                        diag_set(D_REQUESTS, VALUES[D_REQUESTS].wrapping_add(1));
                        if capture_probe(true) {
                            PROBE_DRAW = true;
                        }
                    }
                    #[cfg(all(feature = "blurdiag", feature = "bglaunchprobe"))]
                    b'C' => {
                        // 系统注册表中 com.xiaomi.miwear.control_center 的 app_id = 79。
                        let mut req = [0u32; 14];
                        req[1] = (79 << 16) | 1;
                        req[5] = 0x1C13_75B1;
                        req[8] = 0x1C13_7641;
                        req[13] = 0x33;
                        let open: unsafe extern "C" fn(*const u32) -> u32 =
                            core::mem::transmute(OPEN_APP);
                        diag_set(D_RESULT, open(req.as_ptr()));
                    }
                    b'R' => {
                        diag_set(D_STAGE, 0);
                        diag_set(D_ERROR, 0);
                    }
                    _ => fail(13),
                }
            }
        }
        publish_diag();
    }
}
