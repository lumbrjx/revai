# Security

## Report a problem

Please do not open a public issue for a security problem.
Use GitHub's private report: open the **Security** tab of this repo and
choose **Report a vulnerability**.

Say what you did, what happened and which version you used. Only the
latest release gets fixes.

## What revai touches

revai makes no network calls and needs no API key.

- The viewer runs `git` in your repo and reads files there.
- The Neovim plugin also runs `git`. To send notes it runs `tmux`, or
  `wl-copy` when there is no tmux window. For voice notes it runs the
  recorder and transcriber programs you configure.
- Notes are data written by your agent. They are stored in `.revai/`,
  which is kept out of git.
