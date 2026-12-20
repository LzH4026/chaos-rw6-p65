# Chaos for Redmi Watch 6 (p65)

把 [Chaos-Module](https://github.com/WenHuaYiYang/Chaos-Module) 移植到 **Redmi Watch 6**（代号 `p65`，固件 `3.100.043`，屏幕 432×514）的加载器内核模块。

本仓库是上游的衍生物，按 **AGPL-3.0** 发布，许可证全文见 [LICENSE](LICENSE)。

---

## 和其它移植分支的区别

上游 10P（`p67`）那条线靠固件导出符号 `FW_REGISTER_DRIVER` 注册 `/dev/chaos` 设备节点。RW6 的固件里没有这个符号，所以这里换了另一条宿主路径：

- 走 **app 框架**注册：用 `APP_LOOKUP` 找一个空 app_id，克隆一份原生应用的描述符，再 `APP_INSTALL` 挂上自己的页面表（`PAGE_DESC`，每页 29 word）。
- 页面用 `FW_PAGE_GOTO` 以「`app_id << 16 | page_index`」为页键跳转，转场由固件给。
- 所有固件地址都是对 RW6 `3.100.043` 的 `vela_ap.bin` 逐个核对出来的（换算关系 `VA = 文件偏移 + 0x0C0C0000`）。

因此本模块**不能**加载到 10P 上，也不能和 10P 版的 chaos 同时装。

---

## 已实现

**应用页面**（16 页，`PAGE_N = 16`）

| 页 | 内容 |
|---|---|
| 主页 | 常用 / 工具 / 信息 三段导航 |
| 应用管理 | 桌面应用记录链扫描，图标与列表两种视图 |
| 表盘管理 | 扫 `/data/app/watchface/builtin/`，`watchface_config_set_use_watchface` 切换 |
| 系统美化 | 模糊模式与区域开关 |
| 文件管理器 | 目录浏览 |
| 亮度 / 震动 / 存储 / 日志 | 参数读写与 `/proc` 文本接口 |
| 设置 | 1.2.7 的三段 17 行版式 |
| 灵动点 | 启用、圆点大小、透明度（参数页，圆点未上系统层） |
| 触控点 | 陀螺仪状态（未适配，见下） |
| 关于 | 版本 / 编译时间 / 编译者 / 运行固件 / 署名 / 许可证 |

**全局模糊**

- 桌面（watchface root）、启动器网格与 pageview、控制中心页、通知中心的越界窗口，各有一个挂载槽位；对父对象的 `DRAW` 事件挂观察者，抓帧 → 降采样 → IIR 低通 → 上屏。
- 采集链：`LV_SNAPSHOT_TAKE_TO_BUF` 抓 `LV_DRAW_BUF`，`LV_DRAW_IMAGE` 回画。帧常量 `432×514`、`PX=3`、`STRIDE=1296`。
- 滤波核是纯 Rust 定点实现（`src/blur_kernel.rs`，12 位定点 IIR），不依赖 C 侧的内核源码。

---

## 未实现 / 已知问题

- **触控点**：陀螺仪那批符号在 10P 固件里是 veneer，指向 `0x1C000000` 段 RAM 代码，而这段在 RW6 的 `vela_ap.bin` 里根本不存在，没有字节可比对，地址无法还原。页面保留「未适配」状态。
- **去黑底**：控制中心顶部蓝牙方块、电量药丸、通知中心的「暂无消息」方块是系统原生对象，还没找到能在不重启的前提下改它们背景的入口。
- **同步上游 v1.2.7 的 supervisor 全量代码**：不可行。supervisor 有 199 个固件地址，其中约 60 个落在上面说的 `0x1C000000` 段，只译出 124 个，起不来。
- 灵动点的圆点本体还没挂到 `lv_layer_sys`，现在只有参数页。

---

## 构建

需要 Rust nightly 和 `thumbv8m.main-none-eabi` target：

```
rustup toolchain install nightly
rustup target add thumbv8m.main-none-eabi --toolchain nightly
```

```powershell
powershell -ExecutionPolicy Bypass -File build_crate.ps1 -Crate . -Tag mybuild -Features "bglaunchprobe"
```

脚本做的事：`cargo build --release`（`panic=abort`、`opt-level=z`、`lto`）→ `rust-lld -r --gc-sections` 合并成单个可重定位目标 → `fix_ko_layout.py` 修节区偏移 → `ko_entry_patch.py` 把 `e_entry` 指到 `module_main` → `ko_undef.py` 核对未定义符号必须为 0。

产物在 `dist\`。

## 打包成 .face 表盘容器

安装器把 ko 以 base64 内嵌在 `chaos_embed.lua` 里，运行时落盘到 `/data/chaos/chaos_sup.bin` 再 `insmod`，不依赖容器解包出附件文件。

```powershell
python patch_face_embed.py <壳.face> chaos_embed.lua dist\<tag>.ko <输出.face>
python verify_b64.py <输出.face> dist\<tag>.ko
```

约束：脚本槽位固定 123,230 字节，base64 膨胀 4/3 ⇒ **ko 上限约 92 KB**。超了用 `strip_exidx.py` 删 `.ARM.exidx` 省约 2 KB，或者砍功能。

## 安装

1. 把 `.face` 装进手表（当作表盘容器）；
2. 打开它，安装器四步：解包模块 → `insmod` → 核对 `lsmod` → 打开 Chaos；
3. 首次装完重启一次更稳。

**不要 `rmmod`**：会留下悬空 app 注册链，切表盘必崩。换版本前先重启。

---

## 目录

```
lib.rs           页面表、点击分发、app 注册、页面构建
blur.rs          模糊挂载、抓帧与上屏
blur_kernel.rs   定点 IIR 滤波核（Rust 重写）
theme.rs         配色与间距 token
icons.rs         图标视图
shots.rs         抓帧落 BMP（调试）
hc.rs            蜂窝视图注入器对接（/dev/yzhcrw6）
chaos_embed.lua  自解包安装器模板（@PAYLOAD@ 由打包脚本替换）
build_crate.ps1  构建入口
merge_sections.ld            链接脚本
fix_ko_layout.py             修节区偏移
ko_entry_patch.py            e_entry 指向 module_main
ko_undef.py                  未定义符号核对
strip_exidx.py               裁 .ARM.exidx 省体积
patch_face_embed.py          把 ko 塞进 .face 槽位
verify_face_embed.py         .face 往返校验
verify_b64.py                base64 payload 还原校验
```

（文件平铺在仓库根：`Cargo.toml` 里用 `[lib] path = "lib.rs"` 指定根文件，模块解析相对根目录，不需要 `src/` 子目录。）

---

## 致谢与来源

- 上游框架、页面骨架与 UI 设计：[WenHuaYiYang/Chaos-Module](https://github.com/WenHuaYiYang/Chaos-Module)，AGPL-3.0。
- 本仓库的 RW6 适配、地址核对、模糊链路与全部 Rust 实现：h3R3。

上游原作者与贡献者的署名保留在应用的「关于」页。

## 许可证

AGPL-3.0。分发本模块的二进制（含刷进手表、随表盘容器发布、随整机出售）时，必须同时提供本仓库对应版本的完整源码；通过网络提供服务时同理。商用本身是允许的。

