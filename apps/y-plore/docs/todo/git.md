# git: later work

Not planned in detail; each needs a plan of its own. The git support that exists is [`../design/git.md`](../design/git.md).


Not planned here. Each needs a plan of its own; their order is not decided.

### Advanced integration (user, 2026-11-28)

Something closer to what an IDE such as VS Code does. **Stage, unstage and
restore** come with it, not before: to offer them, y-plore must first be able
to **show the user the content** they act on, deleted files included.

What the work on this plan found, to start from:

* Content and differences: what shows them (a view of ours, or a tool the
  user configures) is the first question.
* *Restore* of a modified file loses the changes for good: ask first, naming
  the files. Bringing a deleted file back loses nothing.
* **Write with the git command line.** It runs filters (Git LFS) as the
  user's git does; libgit2 does not, and would stage a LFS file's full
  content. The fallback therefore stays read only, or refuses such paths.
* More of git runs then (hooks, other filters): G18 and G19 must be reviewed,
  hook scripts included. A lock held by another git is to report, not force.
* These would be y-plore's first writes into a repository.

### Last-commit columns (user, 2026-11-28: later)

Date, author, message, hash. Git keeps no "last commit of this file": the
history has to be walked, which costs much more than a status. The way to
try: for the folder shown, **one** `git log --name-only` read as a stream,
ended once every committed child (`git ls-tree`) is dated; never one command
per file. One file untouched for years makes it walk the whole history. To
measure first.

### WSL

Git inside the distribution (`wsl.exe -d … git`, S6), with the same parser.
Trust and analysis for repositories there need their own look.
