# y-git

git for the suite: where it may run, running it, and reading a repository. It
has **no window**.

The rule it is built around: **git runs nowhere by default.** A repository's own
configuration can make git run programs, so a repository is read or changed only
once it is trusted, its configuration has been analysed, and whatever that
analysis blocks has been accepted.

## Scope

**In:**

* looking at a repository's configuration, its includes and its submodules,
  before git or any library opens it;
* trust: the `<git-trust>` settings, what the trust question says, and the
  `Approved` proof that reading and writing require;
* finding `git.exe` and reading a status, on Windows paths and WSL ones;
* differences, partial patches, what a commit starts from, and the writes to
  the index;
* what a window knows of git: the session, when to read again, the watcher, the
  lines of a git panel.

**Out:**

* windows, dialogs, painting and colours: how states look is in
  [`y-explorer`](../y-explorer/README.md) (`vcs`);
* storing settings: the application reads and writes its own file;
* implementing git: git does the work.

## Where it sits

| Crate | Depends on | Used by |
| --- | --- | --- |
| `y-git` | `y-core`, `windows`, optionally `git2` | `y-explorer`, `y-plore` |

## Modules

| Module | Holds |
| --- | --- |
| `gitconfig`, `index` | our own readers of git's configuration and of the submodules an index lists |
| `analysis` | what a repository's configuration would make git do |
| `trust`, `trustfile`, `ask` | where git may run, `<git-trust>`, and the words of the trust question |
| `git`, `libgit` | running `git.exe`; the fallback that reads a status with libgit2 |
| `status` | what a status says about each path, staged and not |
| `diff`, `patch` | a file's difference; a smaller patch of chosen lines |
| `commit`, `write` | what a commit starts from; changing a repository |
| `session`, `onscreen`, `refresh`, `watch`, `panel` | what a window knows of git, one state per repository on screen |
| `wsl` | WSL distributions and paths |

## Rules

1. **Unsure means no.** What cannot be analysed blocks the repository, and what
   is wrong in `<git-trust>` never grants trust.
2. **Nobody accepts what they were not shown whole.** A value too long to show
   removes the offer to trust.
3. git reads the repository that was analysed and no other: no parent's, and no
   folder that only looks like a bare one.
4. Calls that read the disk or run git block: they belong on a worker thread.

No finding does not mean safe: the list of risky settings comes from git's
documentation and is not proved complete.

## Features

| Feature | Adds |
| --- | --- |
| `libgit2` | a status when git is not installed, under the same trust rules. Off by default: it doubles the program's size |
| `testing` | the temporary repositories of the tests, for another crate's tests |

## Tests

```sh
cargo test -p y-git
```

The design and its reasons:
[`apps/y-plore/docs/design/git.md`](../../apps/y-plore/docs/design/git.md).
