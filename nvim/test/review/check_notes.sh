#!/usr/bin/env bash
# Try notes and the story walk in a real Neovim, with your own config, in a private tmux server.
# It works on a COPY of the repo you give (made in a temp folder), so your repo is never touched.
# Usage: nvim/test/review/check_notes.sh <repo> <file in the repo> <line>
# It needs the file to have at least a few lines after <line>. Voice is not tried (no microphone).
set -u
repo=$1
file=$2
line=${3:-1}
work=$(mktemp -d)
copy="$work/repo"
sock=revai-notes-check
T() { tmux -L "$sock" -f /dev/null "$@"; }
trap 'T kill-server 2>/dev/null; rm -rf "$work"' EXIT
key() { T send-keys -t "$1" "$2"; sleep 0.3; }

cp -r "$repo" "$copy"
mkdir -p "$copy/.revai/notes"
cat > "$copy/.revai/notes/zz01.json" <<JSON
{ "id": "zz01", "created": "2026-12-31T00:00:00Z", "title": "check", "why": "check",
  "story": [
    { "file": "$file", "lines": [$line, $((line + 1))], "why": "First reason: this is why the first step exists.", "what": "what the first step does" },
    { "file": "$file", "lines": [$((line + 2)), $((line + 2))], "why": "Second reason." }
  ] }
JSON

T new-session -d -x 170 -y 50 -s t -n claude "cat"
T new-window -t t -n nvim "cd '$copy' && COLORTERM=truecolor nvim -n '$file' +$line"
sleep 9
T send-keys -t t:nvim Enter # dismiss the plugin update notice, if there is one
sleep 1

echo "===== note: add, then check the sign"
key t:nvim Space; key t:nvim v; key t:nvim n
sleep 0.5
T send-keys -t t:nvim -l "check this note"
sleep 0.3
key t:nvim Escape
key t:nvim Enter
sleep 1
T capture-pane -t t:nvim -p | grep -n '✎' | head -3

echo "===== send, then look at the claude window"
key t:nvim Space; key t:nvim v; key t:nvim s
sleep 2
T capture-pane -t t:claude -p | grep -v '^$' | head -5
echo "--- review.md in the copy:"
sed -n 1,12p "$copy/.revai/review.md" 2>/dev/null
echo "--- notes.json says sent:"
grep -o '"sent_at":"[^"]*"' "$copy/.revai/review/notes.json" | head -1

echo "===== story walk"
key t:nvim Space; key t:nvim v; key t:nvim w
sleep 2
T capture-pane -t t:nvim -p | grep -n 'Step 1 of 2\|First reason\|what: what the first' | head -4
key t:nvim Space; key t:nvim v; key t:nvim j
sleep 1.5
T capture-pane -t t:nvim -p | grep -n 'Step 2 of 2\|Second reason' | head -3
echo "--- status line:"
T capture-pane -t t:nvim -p | tail -3 | cut -c1-170
