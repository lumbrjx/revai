local H = require("helper")
local data = require("revai.story.data")
local store = require("revai.notes.store")

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q")
local root = store.root(repo)
local notes_dir = root .. "/.revai/notes"
vim.fn.mkdir(notes_dir, "p")
local example = vim.fn.getcwd() .. "/agent/skills/revai/example.json"
vim.fn.writefile(vim.fn.readfile(example), notes_dir .. "/a3f9.json")

-- load the example
local story = data.load(notes_dir .. "/a3f9.json")
H.check("load: the example has 2 steps and its id", story and #story.steps == 2 and story.id == "a3f9" and story.skipped == 0, story)
H.check(
  "load: the first step",
  story and H.same(story.steps[1], {
    file = "src/buf.c",
    first = 40,
    last = 40,
    why = "Big chunks could overflow the buffer, so the copy first learns to refuse a chunk that does not fit.",
    what = "buf_copy returns -1 when the chunk is bigger than the buffer.",
  }),
  story and story.steps[1]
)
H.check("load: a step without what has none", story and story.steps[2].what == nil)

-- find
local function note(name, created)
  vim.fn.writefile({ vim.json.encode({ id = name, created = created, story = {} }) }, notes_dir .. "/" .. name .. ".json")
end
note("older", "2026-01-01T00:00:00Z")
note("newer", "2026-12-30T00:00:00Z")
H.check("find: the newest by created", data.find(root) == notes_dir .. "/newer.json", data.find(root))
H.check("find: by id", data.find(root, "older") == notes_dir .. "/older.json")
local p, err = data.find(root, "../x")
H.check("find: an id that escapes the folder is refused", p == nil and err == "bad id", { p, err })
p, err = data.find(root, "nope")
H.check("find: an unknown id", p == nil and err == "no notes found", { p, err })
local empty = vim.fn.tempname()
vim.fn.mkdir(empty, "p")
p, err = data.find(empty)
H.check("find: no folder", p == nil and err == "no notes found", { p, err })

-- bad input
vim.fn.writefile({ "{ not json" }, notes_dir .. "/broken.json")
local ok, s2, e2 = pcall(data.load, notes_dir .. "/broken.json")
H.check("load: broken JSON gives nil and an error, no throw", ok and s2 == nil and type(e2) == "string" and e2:find("cannot read notes", 1, true) ~= nil, { ok, s2, e2 })

vim.fn.writefile({ vim.json.encode({ id = "x", story = { a = 1 } }) }, notes_dir .. "/notlist.json")
local nl = data.load(notes_dir .. "/notlist.json")
H.check("load: a story that is not a list has no steps", nl and #nl.steps == 0, nl)

vim.fn.writefile({
  vim.json.encode({
    id = "bad",
    story = {
      { file = "a.c", lines = { 1, 2 } }, -- no why
      { file = "a.c", lines = { 0, 3 }, why = "zero" },
      { file = 5, lines = { 1, 2 }, why = "file is a number" },
      { file = "a.c", lines = { 9, 4 }, why = "reversed" },
      { file = "a.c", lines = { 1.5, 2 }, why = "fraction" },
    },
  }),
}, notes_dir .. "/bad.json")
local bad = data.load(notes_dir .. "/bad.json")
H.check("load: bad steps are skipped and counted", bad and #bad.steps == 1 and bad.skipped == 4, bad)
H.check("load: reversed lines are swapped", bad and bad.steps[1].first == 4 and bad.steps[1].last == 9, bad and bad.steps[1])

-- reviewed state
H.check("reviewed: nothing at first", H.same(data.reviewed(root, "a3f9"), {}))
H.check("set_reviewed works", data.set_reviewed(root, "a3f9", 2, true) == true)
data.set_reviewed(root, "a3f9", 1, true)
H.check("reviewed: roundtrip from a fresh call", H.same(data.reviewed(root, "a3f9"), { [1] = true, [2] = true }), data.reviewed(root, "a3f9"))
data.set_reviewed(root, "a3f9", 1, false)
H.check("reviewed: unsetting", H.same(data.reviewed(root, "a3f9"), { [2] = true }), data.reviewed(root, "a3f9"))
H.check("reviewed: no tmp file is left", #vim.fn.glob(root .. "/.revai/review/*.tmp", false, true) == 0)
H.check("reviewed: an unsafe id is refused", data.set_reviewed(root, "../x", 1, true) == false)

-- the position of the walk is saved with the reviewed steps
H.check("state: nothing saved yet gives no position and no steps", data.state(root, "b7c1").at == nil and H.same(data.state(root, "b7c1").reviewed, {}))
H.check("set_position works", data.set_position(root, "b7c1", 3) == true)
H.check("state: the position comes back", data.state(root, "b7c1").at == 3, data.state(root, "b7c1"))
data.set_reviewed(root, "b7c1", 2, true)
H.check("set_reviewed keeps the position", data.state(root, "b7c1").at == 3 and data.state(root, "b7c1").reviewed[2] == true, data.state(root, "b7c1"))
data.set_position(root, "b7c1", 4)
H.check("set_position keeps the reviewed steps", data.state(root, "b7c1").at == 4 and data.state(root, "b7c1").reviewed[2] == true, data.state(root, "b7c1"))
H.check("reviewed() still gives just the set", H.same(data.reviewed(root, "b7c1"), { [2] = true }), data.reviewed(root, "b7c1"))
for _, bad in ipairs({ '"x"', "0", "1.5", "-2", "null" }) do
  vim.fn.writefile({ '{"reviewed":[1],"at":' .. bad .. "}" }, root .. "/.revai/review/story-b7c1.json")
  H.check("state: a bad position (" .. bad .. ") is ignored, the steps stay", data.state(root, "b7c1").at == nil and data.state(root, "b7c1").reviewed[1] == true, data.state(root, "b7c1"))
end
H.check("set_position: an unsafe id is refused", data.set_position(root, "../x", 1) == false)
