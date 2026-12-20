local uv = vim.uv or vim.loop
local bit = require("bit")

local M = {}

M.is_windows = package.config:sub(1, 1) == "\\"

--- Minimal pure-Lua SHA-1 implementation. Neovim ships `sha256()` but not
--- `sha1()`, and workspace IDs must match the Rust `stable_workspace_id`.
local function sha1_hex(message)
  local h0, h1, h2, h3, h4 = 0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0
  local length = #message
  local bit_length = length * 8
  local high = math.floor(bit_length / 4294967296)
  local low = bit_length % 4294967296
  local padding_length = (55 - length) % 64
  local data = message
    .. "\128"
    .. string.rep("\0", padding_length)
    .. string.char(
      bit.band(math.floor(high / 16777216), 255),
      bit.band(math.floor(high / 65536), 255),
      bit.band(math.floor(high / 256), 255),
      bit.band(high, 255),
      bit.band(math.floor(low / 16777216), 255),
      bit.band(math.floor(low / 65536), 255),
      bit.band(math.floor(low / 256), 255),
      bit.band(low, 255)
    )

  for offset = 1, #data, 64 do
    local w = {}
    for index = 0, 15 do
      local b1, b2, b3, b4 = string.byte(data, offset + index * 4, offset + index * 4 + 3)
      w[index] = bit.bor(
        bit.lshift(b1, 24),
        bit.lshift(b2, 16),
        bit.lshift(b3, 8),
        b4
      )
    end
    for index = 16, 79 do
      w[index] = bit.rol(bit.bxor(w[index - 3], w[index - 8], w[index - 14], w[index - 16]), 1)
    end

    local a, b, c, d, e = h0, h1, h2, h3, h4
    for index = 0, 79 do
      local f, k
      if index < 20 then
        f = bit.bor(bit.band(b, c), bit.band(bit.bnot(b), d))
        k = 0x5A827999
      elseif index < 40 then
        f = bit.bxor(b, c, d)
        k = 0x6ED9EBA1
      elseif index < 60 then
        f = bit.bor(bit.band(b, c), bit.band(b, d), bit.band(c, d))
        k = 0x8F1BBCDC
      else
        f = bit.bxor(b, c, d)
        k = 0xCA62C1D6
      end
      local temp = bit.tobit(bit.rol(a, 5) + f + e + k + w[index])
      e = d
      d = c
      c = bit.rol(b, 30)
      b = a
      a = temp
    end
    h0 = bit.tobit(h0 + a)
    h1 = bit.tobit(h1 + b)
    h2 = bit.tobit(h2 + c)
    h3 = bit.tobit(h3 + d)
    h4 = bit.tobit(h4 + e)
  end

  local out = {}
  for _, value in ipairs({ h0, h1, h2, h3, h4 }) do
    local unsigned = value < 0 and value + 4294967296 or value
    local hex = string.format("%08x", unsigned)
    table.insert(out, hex)
  end
  return table.concat(out)
end

M.sha1_hex = sha1_hex

function M.now_iso()
  return os.date("!%Y-%m-%dT%H:%M:%SZ")
end

function M.clamp_string(value, limit)
  if type(value) ~= "string" then
    return nil
  end
  if #value <= limit then
    return value
  end
  -- Truncate on a UTF-8 boundary so encoded JSON frames stay valid.
  local cut = limit
  while cut > 0 do
    local next_byte = string.byte(value, cut + 1)
    if not next_byte or next_byte < 0x80 or next_byte >= 0xC0 then
      break
    end
    cut = cut - 1
  end
  return string.sub(value, 1, cut)
end

function M.error_message(err)
  if type(err) == "table" and err.message ~= nil then
    return tostring(err.message)
  end
  return tostring(err)
end

function M.display_path(path)
  if type(path) ~= "string" then
    return ""
  end
  local value = path
  if M.is_windows then
    local unc = value:match("^\\\\%?\\UNC\\(.*)$")
    if unc then
      value = "\\\\" .. unc
    else
      local plain = value:match("^\\\\%?\\\\(.*)$")
      if plain then
        value = plain
      end
    end
    value = value:gsub("/", "\\")
    while #value > 3 and value:sub(-1) == "\\" do
      value = value:sub(1, -2)
    end
  else
    while #value > 1 and value:sub(-1) == "/" do
      value = value:sub(1, -2)
    end
  end
  return value
end

function M.path_key(path)
  local value = M.display_path(path)
  if M.is_windows then
    return string.lower(value)
  end
  return value
end

function M.workspace_id_for(path)
  local digest = M.sha1_hex(M.path_key(path))
  return "ws-" .. string.sub(digest, 1, 20)
end

function M.to_forward_slashes(path)
  return (path or ""):gsub("\\", "/")
end

--- Resolve symlinks when possible so platform aliases such as macOS /var and
--- /private/var compare consistently; fall back to the normalized logical path.
local function canonical_path(path)
  local normalized = M.display_path(path)
  local real = uv.fs_realpath(normalized)
  if type(real) == "string" and #real > 0 then
    return M.display_path(real)
  end
  return normalized
end

--- Return a workspace-relative path using forward slashes, or nil when the
--- candidate is outside the workspace root or is the root itself.
function M.relative_path(root, file)
  if type(root) ~= "string" or type(file) ~= "string" or #root == 0 or #file == 0 then
    return nil
  end
  local root_norm = M.to_forward_slashes(canonical_path(root))
  local file_norm = M.to_forward_slashes(canonical_path(file))
  local root_cmp = M.is_windows and string.lower(root_norm) or root_norm
  local file_cmp = M.is_windows and string.lower(file_norm) or file_norm
  local prefix = root_cmp:sub(-1) == "/" and root_cmp or (root_cmp .. "/")
  if #file_cmp <= #prefix or file_cmp:sub(1, #prefix) ~= prefix then
    return nil
  end
  return file_norm:sub(#prefix + 1)
end

function M.is_inside(root, file)
  return M.relative_path(root, file) ~= nil
end

function M.close_timer(timer)
  if not timer then
    return
  end
  pcall(function()
    timer:stop()
  end)
  local ok, closing = pcall(function()
    return timer:is_closing()
  end)
  if ok and not closing then
    pcall(function()
      timer:close()
    end)
  end
end

function M.trim(value)
  if type(value) ~= "string" then
    return ""
  end
  return (value:match("^%s*(.-)%s*$")) or ""
end

function M.file_exists(path)
  local stat = uv.fs_stat(path)
  return stat ~= nil and stat.type == "file"
end

function M.directory_exists(path)
  local stat = uv.fs_stat(path)
  return stat ~= nil and stat.type == "directory"
end

return M
