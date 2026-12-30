#!/usr/bin/env bash
# Look at the review mode in a real Neovim, with your own config, in a private tmux server.
# It opens the file read only, so nothing in the repo changes.
# Usage: nvim/test/review/visual.sh <repo> <file in the repo> [line]
set -u
repo=$1
file=$2
line=${3:-1}
sock=revai-review-check
T() { tmux -L "$sock" -f /dev/null "$@"; }
trap 'T kill-server 2>/dev/null' EXIT

key() { T send-keys -t t "$1"; sleep 0.3; }

T new-session -d -x 170 -y 50 -s t "cd '$repo' && COLORTERM=truecolor nvim -n -R +$line '$file'"
sleep 9
T send-keys -t t Enter # dismiss the plugin update notice, if there is one
sleep 1
key Space; key g; key m
sleep 5
echo "===== diff view"
T capture-pane -t t -p
T capture-pane -t t -e -p > "${TMPDIR:-/tmp}/revai-review-diff.ansi"
key Space; key g; key b
sleep 2
echo "===== after view"
T capture-pane -t t -p
key Space; key g; key b
sleep 2
echo "===== before view"
T capture-pane -t t -p
