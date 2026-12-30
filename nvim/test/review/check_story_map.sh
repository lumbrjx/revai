#!/usr/bin/env bash
# Look at the story map in a real Neovim, with your own config, in a private tmux server.
# It builds a small repo in a temp folder, so none of your repos is touched.
# Usage: nvim/test/review/check_story_map.sh
set -u
work=$(mktemp -d)
repo="$work/repo"
sock=revai-map-check
T() { tmux -L "$sock" -f /dev/null "$@"; }
trap 'T kill-server 2>/dev/null; rm -rf "$work"' EXIT
key() { T send-keys -t t:nvim "$1"; sleep 0.4; }
shot() { echo "===== $1"; T capture-pane -p -t t:nvim; }

mkdir -p "$repo/src"
cd "$repo" && git init -q
mkdir -p src/handlers/auth
for f in src/util.rs src/main.rs README.md src/handlers/auth/session_token_refresh_handler.rs; do
  seq 1 40 | sed "s|^|line |" > "$f"
done
git add . && git -c user.name=t -c user.email=t@t commit -q -m init
sed -i '7s/.*/changed line 7/' src/util.rs
sed -i '4s/.*/changed line 4/' src/main.rs
mkdir -p .revai/notes
cat > .revai/notes/zz02.json <<JSON
{ "id": "zz02", "created": "2026-12-31T00:00:00Z", "title": "clamp", "why": "add clamp",
  "story": [
    { "file": "src/util.rs", "lines": [6, 9], "why": "adds clamp, limits x to lo..hi" },
    { "file": "src/main.rs", "lines": [4, 4], "why": "uses clamp on the printed value" },
    { "file": "README.md", "lines": [1, 2], "why": "mentions clamp" },
    { "file": "src/handlers/auth/session_token_refresh_handler.rs", "lines": [3, 5], "why": "a long file name must show in full" }
  ],
  "links": [
    { "from": 1, "to": 2, "why": "main calls clamp" },
    { "from": 1, "to": 3, "why": "the docs describe clamp" },
    { "from": 2, "to": 4, "why": "the handler calls it" }
  ] }
JSON

T new-session -d -x 170 -y 45 -s t -n nvim "cd '$repo' && COLORTERM=truecolor nvim -n src/util.rs +6"
sleep 9
T send-keys -t t:nvim Enter # dismiss the plugin update notice, if there is one
sleep 1
key Space; key g; key m   # review mode: opens the changed-files list on the left
sleep 2
key Space; key v; key w    # the walk: the map panel opens under it
sleep 1.5
shot "walk started: panel under the file browser, step 1"
key Space; key v; key j
sleep 1
shot "next step: the arrow moves"
key Space; key v; key M    # the graph float
sleep 1
shot "graph float"
key Enter                  # go to the step the cursor is on
sleep 1
shot "after Enter in the float"
key Space; key v; key t    # the tree in a float
sleep 1
shot "tree float"
key t                      # t switches to the graph
sleep 1
shot "t: back to the graph"
