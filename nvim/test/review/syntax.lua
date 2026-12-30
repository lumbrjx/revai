local H = require("helper")
local syntax = require("revai.review.syntax")

H.check("lang_for c", syntax.lang_for("x.c") == "c", syntax.lang_for("x.c"))
H.check("lang_for lua", syntax.lang_for("x.lua") == "lua", syntax.lang_for("x.lua"))
H.check("lang_for unknown extension", syntax.lang_for("x.nosuchext") == nil)

local lines = { "int main(void) {", "  return 0;", "}", "" }
local hlr = syntax.highlighter(lines, "c")
local function joined(chunks)
  local t = {}
  for _, c in ipairs(chunks) do
    t[#t + 1] = c.text
  end
  return table.concat(t)
end
for i, l in ipairs(lines) do
  H.check("chunks of line " .. i .. " join to the line", joined(hlr(i)) == l, hlr(i))
end
local int_chunk
for _, c in ipairs(hlr(1)) do
  if c.text == "int" then
    int_chunk = c
  end
end
H.check("int is a builtin type", int_chunk and int_chunk.hl and vim.startswith(int_chunk.hl, "@type.builtin"), hlr(1))
H.check("empty line gives no chunks", H.same(hlr(4), {}), hlr(4))

local plain = syntax.highlighter(lines, nil)
H.check("no language gives one plain chunk", H.same(plain(2), { { text = "  return 0;" } }), plain(2))
local bad = syntax.highlighter(lines, "nosuchlang")
H.check("unknown language gives one plain chunk", H.same(bad(2), { { text = "  return 0;" } }), bad(2))

-- a C++ header with no C++ parser installed still gets code colours, from the C parser
local header = syntax.lang_for("include/x.h")
H.check("a .h file gets a parser (cpp, or c when there is no cpp parser)", header == "cpp" or header == "c", header)
local cpp = syntax.lang_for("src/x.cpp")
H.check("a .cpp file gets a parser (cpp, or c when there is no cpp parser)", cpp == "cpp" or cpp == "c", cpp)
H.check("a language with no parser and no fallback is still nil", syntax.lang_for("x.nosuchext") == nil)
