# Y-View — spikes

Status (2026-12-18): **run** (see [Results](#results)); S4 and S5 are incomplete. They are throwaway code in
[`scripts/y-view-spike`](../../../../scripts/y-view-spike), outside the
workspace.

## Running them

```powershell
scripts\y-view-spike\Run-Spikes.ps1 -Photos <folder of real JPEG photos> `
    -Extra <animated.gif>, <animated.webp>, <photo.heic>, <photo.avif>, <photo.raw>
```

Both parameters are optional; without `-Photos`, S5 is skipped. It writes
`results.txt` beside the script and about 1 GB of test pictures in `work\`
(ignored by git). S1 opens a window that closes by itself.

One measurement is one process. A line gives `private_ws` (Task Manager's
"Memory" column), `commit` (what the process really costs), `peak_commit` and
`dlls`, in MB.

**`y-core` trims the working set once after start-up**, so the figure seen in
Task Manager for an idle app is the trimmed one. S1 reports both (`shown`,
`trimmed`): the 2 MB target is read on `trimmed`, and `commit` says what it
hides.

## The spikes

| Spike | Question | How | Decides |
| --- | --- | --- | --- |
| S1 | What does a window cost, empty and with a fitted picture, by GDI and by Direct2D? Time to first paint? | `window none\|gdi\|d2d` | the painter |
| S2 | WIC against crates for JPEG and PNG: time, peak, memory kept, binary size | `decode <how> <file> [WxH]` | the decoder |
| S3 | Can a part of a large picture be read without paying for the whole? | `region` | how 100 % zoom works |
| S4 | Which codecs answer here; several frames | `codecs`, `frames` | the format list, animation |
| S5 | Thumbnails: ours (EXIF, WIC reduced, zune reduced) against the shell's | `thumbs <how> <folder>` | the strip |

## Rules to decide with (proposed)

- **S1:** GDI, unless Direct2D is within 1 MB of it, or GDI cannot zoom and pan
  smoothly (not measured here: to judge in step 4 of the plan).
- **S2:** WIC, unless a crate is **at least 30 % faster** on the fitted decode
  of the real photos, or **halves the peak**, for no more than about 300 KB of
  binary. `exe_bytes` compares the whole spike with and without the three
  crates; a chosen crate is weighed alone before it is adopted.
- **S3:** if reading the bottom of a JPEG or PNG costs about a full decode, the
  100 % view decodes the whole picture once and holds it while zoomed (100 MP:
  400 MB, over the budget) or decodes bands into tiles: decided on the figures.
- **S5:** ours, unless the shell is much faster and adds less than 2 MB.

## What these spikes do not tell

- The test pictures are synthetic: they compress unlike photos, and have no
  EXIF thumbnail, orientation or colour profile. Times that matter are those
  of the real photos.
- The window of S1 is a bare Win32 window, a floor: `y-core`'s frame, menus
  and settings come on top, and are measured at step 1 of the plan.
- `wic-reduced` copies the reduced picture once more than the app would, so its
  peak is a little high.
- `png` handles neither interlaced files nor transparency.
- Times include the first load of the codec, and the file cache is warm after
  the first run.
- Lossless JPEG rotation is a v2 feature: left out, to be tried then.

## Results

First run, 2026-12-18, Windows 11 (10.0.26300). Memory is commit in MB, the
figure a trim does not change.

### S1: the window

| Window | Commit | Private WS, shown | DLLs | First paint |
| --- | --- | --- | --- | --- |
| Empty | 1.75 | 1.3 (0.14 trimmed) | 30 | 20 ms |
| Fitted picture, GDI | 8 – 9 | 7.5 – 8.2 | 32 | 60 – 290 ms |
| Fitted picture, Direct2D | 54 | 40 | 53 | 115 – 310 ms |

**GDI.** Direct2D costs 46 MB more. After a trim Task Manager shows 0.14 MB
whatever is held, so the budget is read on commit.

### S2: the decoder

Second run (`-DecodeOnly`), the crates built for speed (`opt-level = 3`). One
run each, so differences under about 25 % mean nothing.

Fitted in 1920×1080, time in ms / peak commit:

| Picture | WIC | jpeg-decoder or png | zune-jpeg |
| --- | --- | --- | --- |
| JPEG 8 MP | 36 / 8 | 55 / 13 | 53 / 26 |
| JPEG 24 MP | 96 / 9 | 138 / 37 | 144 / 65 |
| JPEG 100 MP | 283 / 9 | 468 / 38 | 343 / 85 |
| Progressive 24 MP | 262 / 146 | 187 / 174 | 223 / 203 |
| Progressive 100 MP | 1037 / 582 | 600 / 611 | 677 / 660 |
| PNG 24 MP | 183 / 9 | 193 / 8 | — |
| Real JPEG, 2 to 3 MP (three) | 16 – 26 / 7 – 8 | 20 – 36 / 14 – 17 | 17 – 24 / 14 – 16 |

**WIC alone.** By the rule above no crate earns its place: on the real photos
`zune-jpeg` is as fast as WIC, not 30 % faster, at twice the peak, and the
three crates add 634 KB.

- Where crates do win: progressive JPEG (up to 40 % faster, peaks no lower),
  and `zune-jpeg` on thumbnails of the small real photos (5 to 10 ms against
  11 to 15), which a strip on a worker does not feel.
- WIC's plain scaler over the frame is the way: `wic-reduced` is no faster and
  peaks higher (47 against 9 at 24 MP).
- A full decode costs 4 bytes a pixel with all of them: 384 MB at 100 MP.
- The real photos were small: no camera JPEG of 12 MP or more was tried.

### S3: a region of a 100 MP picture, 1920×1080

| File | Top | Middle / bottom | Commit |
| --- | --- | --- | --- |
| JPEG | 46 ms | 107 ms | 10 |
| PNG | 83 ms | 270 ms | 10 |
| TIFF | 146 ms | 147 ms | 10 |
| Progressive JPEG | 935 ms | 22 ms (487 back to top) | 583, held |

A region is cheap except in a progressive JPEG. It is too slow to read at each
step of a drag, so more than the window has to be held.

### S4: codecs

HEIF (and AVIF), WebP, camera RAW and JPEG XL decoders are present on this
machine, beside the built-in ones. **Animation was not tried** (no `-Extra`).

### S5: thumbnails

**Only 4 pictures**, three without an EXIF thumbnail: no conclusion on times.
The shell's adds 1.2 MB and 25 DLLs; ours with WIC adds 0.3 MB. Both took about
10 ms a picture.

### S6: the file dialog

2026-12-18, `Run-Dialogs.ps1`: a bare process (commit 1.4 MB, 23 DLLs), each
dialog opened once and cancelled. Commit two seconds after closing.

| Variant | Open | Left after | DLLs left |
| --- | --- | --- | --- |
| `IFileOpenDialog` (what `y-core` shows) | 13.6 | 12.1 | 123 |
| `GetOpenFileName`, no hook | 13.2 | 15.5 (peak 45) | 124 |
| `GetOpenFileName`, hooked | 8.7 | 27.6 | 107 |
| `GetOpenFileName`, hooked, without `OFN_EXPLORER` | 2.7 | 2.7 | 45 |

Only the oldest form is light (+1.3 MB). The others load the shell and its
add-ons (OneDrive, Tortoise), which stay. It was tried without
`OFN_LONGNAMES`.

### S7: a dialog of our own

2026-12-18, `scripts/y-filedialog-spike`: a window, five seconds after it
opened on a folder.

| Window | Commit | Private WS | DLLs added |
| --- | --- | --- | --- |
| Empty | 1.76 | 1.3 | 3 |
| `y-explorer`'s list | 4.88 | 2.6 | 17 |
| List and sidebar | 5.03 | 2.8 | 17 |

Under the 6 MB proposed: a dialog of our own,
[`crates/y-filedialog`](../../../../crates/y-filedialog/docs/plan.md), for
`y-dit`; `y-view` is to have an integrated browser instead (decided). What
stays after it is closed is not measured yet.
