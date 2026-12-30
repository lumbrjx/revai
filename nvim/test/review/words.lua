local H = require("helper")
local words = require("revai.review.words")

local function texts(toks)
  local t = {}
  for _, k in ipairs(toks) do
    t[#t + 1] = k.text
  end
  return t
end

local t = words.tokenize("foo(bar, 1)")
H.check("tokenize splits words and punctuation", H.same(texts(t), { "foo", "(", "bar", ",", "1", ")" }), texts(t))
H.check("tokenize columns", t[3].scol == 4 and t[3].ecol == 7, t[3])

local u = words.tokenize("é = 1")
H.check("tokenize keeps multibyte letters together", u[1].text == "é" and u[1].scol == 0 and u[1].ecol == 2, u[1])

local same = words.diff({ "a", "b" }, { "a", "b" })
H.check("diff identical is all eq", H.same(same, { { op = "eq", ai = 1, bi = 1 }, { op = "eq", ai = 2, bi = 2 } }), same)

local ch = words.diff({ "a", "b", "c" }, { "a", "x", "c" })
H.check(
  "diff change is del then ins",
  H.same(ch, {
    { op = "eq", ai = 1, bi = 1 },
    { op = "del", ai = 2 },
    { op = "ins", bi = 2 },
    { op = "eq", ai = 3, bi = 3 },
  }),
  ch
)

local big_a, big_b = {}, {}
for i = 1, 501 do
  big_a[i], big_b[i] = "a" .. i, "b" .. i
end
H.check("diff too big returns nil", words.diff(big_a, big_b) == nil)

H.check("similarity half", words.similarity({ "a", "b" }, { "a", "c" }) == 0.5)
H.check("similarity both empty is 1", words.similarity({}, {}) == 1)
H.check("similarity one empty is 0", words.similarity({ "a" }, {}) == 0)
