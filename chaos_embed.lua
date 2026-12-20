-- Chaos 安装器（Redmi Watch 6）· 自解包版
-- 用途：塞进表盘容器的 lua/main.lua 槽位。模块以 hex 内嵌在脚本里，运行时
--       自己落盘到 /data/chaos 再 insmod —— 不依赖容器解包出旁边的附件文件，
--       因为这张容器只保证脚本本身被解出来。
-- 约束：不做 rmmod（会留悬空 app 注册链，切表盘必崩）；每步一个拍。

local lvgl = require("lvgl")

local DATA_DIR = "/data/chaos"
local KO_PATH  = DATA_DIR .. "/chaos_sup.bin"
local MODULE   = "chaos_p65"
local SNAP     = DATA_DIR .. "/lsmod.snap"

local V_DEEP  = 0x1C1C1E
local V_MID   = 0x2C2C2E
local V_LINE2 = 0x2A2A2C
local V_TXT   = 0xF2F2F2
local V_TXT2  = 0xB3B3B3
local V_ACC   = 0x2563EB
local V_OK    = 0x30D158
local V_ERR   = 0xFF453A
local V_WARN  = 0xFFD60A
local V_R     = 24

-- 下面这行的占位串由 scripts/patch_face_embed.py 替换成 base64，不要手改
local PAYLOAD_B64 = "@PAYLOAD@"

-- base64 字符表（hex 太占地方，一个字节写两个字符，123230 的槽位只装得下 58KB）
local B64MAP = {}
do
  local B = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  for i = 1, 64 do B64MAP[B:sub(i, i)] = i - 1 end
end

-- 解一段 base64（长度必须是 4 的倍数，尾部的 = 直接跳过）
local function b64_decode(s)
  local out, n, acc = {}, 0, 0
  for i = 1, #s do
    local c = B64MAP[s:sub(i, i)]
    if c ~= nil then
      acc = acc * 64 + c
      n = n + 1
      if n == 4 then
        out[#out + 1] = string.char(math.floor(acc / 65536) % 256,
                                    math.floor(acc / 256) % 256,
                                    acc % 256)
        acc, n = 0, 0
      end
    end
  end
  if n == 2 then
    out[#out + 1] = string.char(math.floor(acc / 16) % 256)
  elseif n == 3 then
    out[#out + 1] = string.char(math.floor(acc / 1024) % 256,
                                math.floor(acc / 4) % 256)
  end
  return table.concat(out)
end

local function run(cmd)
  local ok, _, code = os.execute(cmd)
  if ok == nil then ok = false end
  return ok and (code == nil or code == 0), code
end

local function read_file(path)
  local f = io.open(path, "rb")
  if not f then return nil end
  local s = f:read("*a")
  f:close()
  return s
end

local function module_loaded()
  run("lsmod > " .. SNAP)
  local s = read_file(SNAP)
  if not s then return false end
  os.remove(SNAP)
  return string.find(s, MODULE, 1, true) ~= nil
end

-- base64 -> 二进制，分块写，避免一次性构造 60KB 字符串把 Lua 堆打穿
local function write_payload()
  run("mkdir " .. DATA_DIR)
  local f = io.open(KO_PATH, "wb")
  if not f then return false, "目标不可写" end
  local n = #PAYLOAD_B64
  local i = 1
  while i <= n do
    local chunk = PAYLOAD_B64:sub(i, i + 8191)
    local ok, bin = pcall(b64_decode, chunk)
    if not ok or not bin then
      f:close()
      return false, "解码失败"
    end
    f:write(bin)
    i = i + 8192
  end
  f:close()
  return true
end

local pipeline = {
  { name = "1 解包模块", body = write_payload },
  {
    name = "2 加载模块",
    body = function()
      if module_loaded() then return false, "旧模块还在，请重启后再装" end
      if not run("insmod " .. KO_PATH .. " " .. MODULE) then return false, "insmod 失败" end
      return true
    end,
  },
  {
    name = "3 核对",
    body = function()
      if not module_loaded() then return false, "模块没起来" end
      return true
    end,
  },
}

local status_label
local runner
local step_index = 1
local started_once = false

local function fit(text)
  local s = tostring(text)
  local units, i = 0, 1
  while i <= #s do
    local b = s:byte(i)
    local len = (b >= 0xF0 and 4) or (b >= 0xE0 and 3) or (b >= 0xC0 and 2) or 1
    local w = (len >= 3) and 2 or 1
    if units + w > 26 then return s:sub(1, i - 1) .. "…" end
    units = units + w
    i = i + len
  end
  return s
end

local function set_status(text, color)
  if status_label then
    status_label:set { text = fit(text), text_color = color or V_TXT2 }
  end
end

local function face(size)
  for _, name in ipairs({ "MiSans-Regular", "montserrat" }) do
    local ok, f = pcall(function() return lvgl.Font(name, size) end)
    if ok and f then return f end
  end
  return nil
end

local function with_font(spec, size)
  local f = face(size)
  if f then spec.text_font = f end
  return spec
end

local function label(parent, text, y, color, size)
  return lvgl.Label(parent, with_font({
    text = text,
    text_color = color,
    align = { type = lvgl.ALIGN.CENTER, x_ofs = 0, y_ofs = y },
  }, size))
end

local function stop_runner(ok, msg)
  if runner then runner:delete() runner = nil end
  set_status(msg, ok and V_OK or V_ERR)
end

local function run_next()
  local item = pipeline[step_index]
  if not item then
    stop_runner(true, "运行完成，重启生效")
    return
  end
  set_status("RUN " .. item.name, V_TXT2)
  local called, ret, err = pcall(item.body)
  if not called then
    stop_runner(false, "异常: " .. tostring(ret))
  elseif ret then
    step_index = step_index + 1
  else
    stop_runner(false, err or (item.name .. " 失败"))
  end
end

local function start()
  if runner then return end
  if started_once then
    set_status("装过一次了，重启后才能再装", V_WARN)
    return
  end
  started_once = true
  step_index = 1
  runner = lvgl.Timer {
    period = 1000,
    repeat_count = -1,
    paused = true,
    cb = function() run_next() end,
  }
  if not runner then
    set_status("建定时器失败", V_ERR)
    return
  end
  runner:resume()
  runner:ready()
end

local function wipe()
  if runner then return end
  run("rmmod " .. MODULE)
  run("rm -r " .. DATA_DIR)
  set_status("已清除，重启后生效", V_WARN)
end

local SCR_W = lvgl.HOR_RES()
local SCR_H = lvgl.VER_RES()

local root = lvgl.Object(nil, {
  w = SCR_W, h = SCR_H,
  outline_width = 0, border_width = 0, pad_all = 0,
  bg_opa = lvgl.OPA(100), bg_color = V_DEEP,
})
root:clear_flag(lvgl.FLAG.SCROLLABLE)
root:add_flag(lvgl.FLAG.EVENT_BUBBLE)
root:add_flag(lvgl.FLAG.CLICKABLE)

label(root, "Chaos 安装器", -170, V_TXT, 32)

local card = lvgl.Object(root, {
  w = SCR_W - 32, h = 68,
  bg_opa = lvgl.OPA(100), bg_color = V_MID,
  border_width = 1, border_color = V_LINE2,
  radius = V_R, pad_all = 0,
  align = { type = lvgl.ALIGN.CENTER, x_ofs = 0, y_ofs = -100 },
})
card:clear_flag(lvgl.FLAG.SCROLLABLE)
card:add_flag(lvgl.FLAG.EVENT_BUBBLE)
status_label = label(card, "准备就绪", 0, V_TXT2, 22)

local function button(text, y, bg, fg, opa, on_click)
  local b = lvgl.Object(root, {
    w = SCR_W - 32, h = 64,
    bg_opa = lvgl.OPA(opa), bg_color = bg,
    border_width = 0, border_color = bg,
    radius = V_R, pad_all = 0,
    align = { type = lvgl.ALIGN.CENTER, x_ofs = 0, y_ofs = y },
  })
  b:clear_flag(lvgl.FLAG.SCROLLABLE)
  b:add_flag(lvgl.FLAG.CLICKABLE)
  b:add_flag(lvgl.FLAG.EVENT_BUBBLE)
  label(b, text, 0, fg, 24)
  b:onClicked(function()
    local called, err = pcall(on_click)
    if not called then set_status("错误: " .. tostring(err), V_ERR) end
  end)
  return b
end

button("运行", 0, V_ACC, V_TXT, 100, start)
button("清除 Chaos", 90, V_ERR, V_ERR, 15, wipe)

function pageOnPause() end
function pageOnResume() end