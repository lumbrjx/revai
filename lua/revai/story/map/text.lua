-- Text helpers by display width. Pure. Ported from src/storymap/text.rs.
local M = {}

local function chars(s)
  return vim.fn.split(s, "\\zs")
end
M.chars = chars

function M.dw(s)
  return vim.fn.strdisplaywidth(s)
end
local dw = M.dw

--- Control characters become spaces.
function M.clean(s)
  s = s:gsub("%c", " ")
  s = s:gsub("\xC2[\x80-\x9F]", " ")
  return s
end

--- Cut on the right, ending in "..." when something was cut.
function M.fit(s, width)
  if dw(s) <= width then
    return s
  end
  if width <= 3 then
    return string.rep(".", width)
  end
  local out, used = {}, 0
  for _, ch in ipairs(chars(s)) do
    local cw = dw(ch)
    if used + cw > width - 3 then
      break
    end
    out[#out + 1] = ch
    used = used + cw
  end
  return table.concat(out) .. "..."
end

--- Cut on the left, starting with "..." when something was cut (for paths).
function M.fit_left(s, width)
  if dw(s) <= width then
    return s
  end
  if width <= 3 then
    return string.rep(".", width)
  end
  local kept, used = {}, 0
  local cs = chars(s)
  for i = #cs, 1, -1 do
    local cw = dw(cs[i])
    if used + cw > width - 3 then
      break
    end
    table.insert(kept, 1, cs[i])
    used = used + cw
  end
  return "..." .. table.concat(kept)
end

--- Wrap at words by display width. Never empty. A word wider than the width is split.
function M.wrap(s, width)
  width = math.max(width, 1)
  local lines, cur = {}, ""
  for word in s:gmatch("%S+") do
    while dw(word) > width do
      if cur ~= "" then
        lines[#lines + 1] = cur
        cur = ""
      end
      local cs = chars(word)
      local used, taken = 0, 0
      for _, ch in ipairs(cs) do
        local cw = dw(ch)
        if taken > 0 and used + cw > width then
          break
        end
        used = used + cw
        taken = taken + 1
      end
      lines[#lines + 1] = table.concat(cs, "", 1, taken)
      word = table.concat(cs, "", taken + 1)
    end
    if word ~= "" then
      if cur == "" then
        cur = word
      elseif dw(cur) + 1 + dw(word) <= width then
        cur = cur .. " " .. word
      else
        lines[#lines + 1] = cur
        cur = word
      end
    end
  end
  if cur ~= "" or #lines == 0 then
    lines[#lines + 1] = cur
  end
  return lines
end

--- Break a file path into pieces of at most `room` columns, after a slash where it can.
--- Nothing is cut: the pieces joined give the path back. A piece with no slash that is too
--- wide is split by width.
function M.wrap_path(path, room)
  room = math.max(room, 1)
  local out, cur = {}, ""
  for seg in path:gmatch("[^/]*/?") do
    while dw(seg) > room do
      if cur ~= "" then
        out[#out + 1] = cur
        cur = ""
      end
      local cs = chars(seg)
      local used, taken = 0, 0
      for _, ch in ipairs(cs) do
        local cw = dw(ch)
        if taken > 0 and used + cw > room then
          break
        end
        used = used + cw
        taken = taken + 1
      end
      out[#out + 1] = table.concat(cs, "", 1, taken)
      seg = table.concat(cs, "", taken + 1)
    end
    if seg ~= "" then
      if dw(cur) + dw(seg) <= room then
        cur = cur .. seg
      else
        out[#out + 1] = cur
        cur = seg
      end
    end
  end
  if cur ~= "" or #out == 0 then
    out[#out + 1] = cur
  end
  return out
end

--- Wrap with the first line led by `lead` and the others indented by as much.
function M.hang(lead, s, width)
  local room = math.max(width - dw(lead), 1)
  local pad = string.rep(" ", dw(lead))
  local out = {}
  for i, l in ipairs(M.wrap(s, room)) do
    out[i] = (i == 1 and lead or pad) .. l
  end
  return out
end

return M
