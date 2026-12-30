local H = require("helper")
local blocks = require("revai.review.blocks")

-- compute
local b = blocks.compute({ "a", "b", "c" }, { "a", "b", "X", "c" })
H.check("add: one block", #b == 1, b)
H.check(
  "add: fields",
  b[1].kind == "added" and b[1].id == 1 and b[1].old_start == 3 and b[1].new_start == 3 and b[1].new_end == 3
    and H.same(b[1].old, {}) and H.same(b[1].new, { "X" }),
  b[1]
)

b = blocks.compute({ "a", "b", "c" }, { "a", "c" })
H.check(
  "delete in the middle",
  #b == 1 and b[1].kind == "removed" and b[1].old_start == 2 and H.same(b[1].old, { "b" }) and b[1].new_start == 2
    and b[1].new_end == 1,
  b
)

b = blocks.compute({ "a", "b" }, { "b" })
H.check("delete the first line", #b == 1 and b[1].kind == "removed" and b[1].new_start == 1 and b[1].new_end == 0, b)

b = blocks.compute({}, { "x", "y" })
H.check("new file is one added block", #b == 1 and b[1].kind == "added" and b[1].new_start == 1 and b[1].new_end == 2, b)
H.check("both empty gives no blocks", H.same(blocks.compute({}, {}), {}))

b = blocks.compute({ "a", "b", "c", "d", "e" }, { "a", "B", "c", "d", "E" })
H.check("two blocks keep file order and ids", #b == 2 and b[1].id == 1 and b[2].id == 2 and b[1].new_start == 2 and b[2].new_start == 5, b)

-- classify
local descriptor_old = { "descriptor =", '    open("/proc/self/oom_score_adj", O_WRONLY | O_CLOEXEC | O_NOFOLLOW);' }
local descriptor_new = { "descriptor = open(file, O_WRONLY | O_CLOEXEC | O_NOFOLLOW);" }
H.check("classify edit", blocks.classify(descriptor_old, descriptor_new) == "edit")
H.check("classify format", blocks.classify({ "enum error_code f(int a,", "          bool *b);" }, { "enum error_code", "f(int a,", "      bool *b);" }) == "format")
H.check("classify replace", blocks.classify({ "alpha beta" }, { "gamma delta epsilon" }) == "replace")
H.check("threshold decides edit or replace", blocks.classify(descriptor_old, descriptor_new, 0.95) == "replace")

-- word marks
local m = blocks.word_marks({ old = { '  open("/proc/x", F);' }, new = { "  open(file, F);" } })
H.check("word marks: inserted word", H.same(m.ins, { { row = 1, scol = 7, ecol = 11 } }), m.ins)
H.check("word marks: deleted words", H.same(m.del, { { row = 1, col = 7, text = '"/proc/x"' } }), m.del)

m = blocks.word_marks({ old = { "f(a, b);" }, new = { "f(a);" } })
H.check("word marks: deletion with no following word", #m.ins == 0 and H.same(m.del, { { row = 1, col = 3, text = ", b" } }), m)

m = blocks.word_marks({ old = { "x = f(a, b);" }, new = { "x = f(a, c, b);" } })
H.check("word marks: inserted run is one mark", #m.del == 0 and H.same(m.ins, { { row = 1, scol = 9, ecol = 11 } }), m)

-- current
local list = {
  { id = 1, kind = "replace", new_start = 3, new_end = 4, old = {}, new = {} },
  { id = 2, kind = "removed", new_start = 8, new_end = 7, old = {}, new = {} },
}
H.check("current: inside a block", blocks.current(list, 3) == list[1] and blocks.current(list, 4) == list[1])
H.check("current: outside", blocks.current(list, 2) == nil and blocks.current(list, 5) == nil)
H.check("current: removed block is current on the row below its old rows", blocks.current(list, 8) == list[2] and blocks.current(list, 7) == nil)
