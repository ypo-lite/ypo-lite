# y-markdown

A Markdown preview that looks like GitHub's or Forgejo's and never holds its
text. It cuts the text into segments of about 16 KB, lays out only those near
the view, and paints them into a rectangle of the host's window with GDI,
DirectWrite or both. No web engine and no HTML renderer.

It is designed for **two hosts**: the preview beside an editor (`y-dit`,
built), and a **viewer on its own** (`y-md`, not built) that reads a file
without any editor. What the crate does must work with `y-textedit` absent.

Measured (spike S4, before the GitHub look): a 10 MB file cost 2.5 MB of
private memory in GDI. **Not measured since.**

## Scope

**In:**

* reading any [`y_text::TextSource`](../y-text/README.md): a file, or the text
  being edited;
* GitHub's Markdown: headings, emphasis, inline code, fenced code with colours
  (`y-text`'s line lexer), quotes, alerts (`> [!NOTE]`), lists and task lists,
  tables with alignment, rules, footnotes, links and bare addresses;
* a few HTML tags: `kbd`, `br`, `sub`, `sup`, `b`, `i`, `code`, `del`, `u`,
  `a`, `img`, `details` (always open), headings, `align`. Comments are hidden,
  other tags dropped and their text kept;
* local pictures (what Windows decodes: PNG, JPEG, GIF's first frame, BMP...),
  shrunk to fit the column and the view's height, never enlarged;
* light and dark colours, given by the host;
* the control: scrolling, scrollbar, selection, links, and the tooltip that
  says where a link goes.

**Out:**

* editing, and Markdown editing helpers (`y-textedit` or the application);
* the window, the clipboard, timers, mouse capture, opening a link: the
  host's;
* running scripts, fetching anything from the network.

## Parts

| Module | Holds |
| --- | --- |
| `view` | `View`: the control (paint, mouse, keys, wheel, links); `view/hit.rs` finds what is under a point, `view/tip.rs` the link's tooltip, `view/lightbox.rs` the enlarged picture |
| `doc` | `Doc`: the segments, a cache of 5 laid out, the view's anchor, seeking; `doc/copy.rs` the selection |
| `layout` | `pulldown-cmark` events to plain `Item`s for a width: `inline` (lines), `blocks`, `table`, `html` |
| `select` | what a selection covers, and the marks a Markdown copy takes in |
| `render` | `Surface` (measure and draw), `GdiSurface`, `AutoSurface`, `paint` |
| `dw` | the DirectWrite surface, its libraries loaded on first use and given back when idle |
| `picture` | where a picture may be read from, its size, decoding with WIC |
| `theme` | the two palettes |

A renderer is one measuring function and a few drawing calls: the layout does
not know which one paints.

| Renderer | What it does | Memory (S4b) |
| --- | --- | --- |
| `AutoSurface` (default) | GDI, and DirectWrite only for the words that hold an emoji | a page without emoji never loads DirectWrite |
| `GdiSurface` | GDI only; emoji in black and white | the lightest |
| `dw::Dw` | DirectWrite everywhere | about +3 MB for text, more with colour emoji |

## Using the control

The renderer and the text are **lent at each call** (`Ctx`), never owned: one
renderer serves every document, and an editor keeps its buffer.

```rust
use y_markdown::{AutoSurface, Ctx, Place, Theme, View};

let mut surface = AutoSurface::new();
let mut view = View::new(&mut source);        // one pass, keeps offsets
view.doc_mut().set_base(folder);              // where pictures are
view.doc_mut().set_theme(Theme::dark());

let ctx = &mut Ctx { surface: &mut surface, source: &mut source };
view.sync(ctx);                               // after the text changed
view.paint(ctx, hdc, place, scale);           // WM_PAINT
view.mouse_down(ctx, x, y, shift);            // then drag_to, mouse_up
view.hover(ctx, x, y);                        // true: repaint (tooltip)
view.leave();                                 // the pointer went elsewhere
view.link_at(ctx, x, y);                      // for "Copy link"
view.picture_at(ctx, x, y);                   // for "Copy image"
view.paint_picture(ctx, buffer_dc, window);   // the enlarged picture, if any
view.wheel(ctx, delta);
view.key(ctx, vk, ctrl);                      // scrolling, Ctrl+A, Escape
view.seek_byte(ctx, byte);                    // follow an editor
view.selected_text(ctx);                      // or selected_source
```

`mouse_up` returns the link that was clicked (`#anchors` are followed by the
view). The host decides what to open, and **must not** hand any address to the
system as it is: `y-dit` allows `http`, `https`, `mailto`, and local Markdown
files (`local_path`).

Hosts: [`y-editor`](../y-editor/src/preview.rs), behind its `preview`
feature, and the `md-view` example.

## Copying

A selection is two byte offsets of the source, so it survives a new width or
theme; a change of the text drops it.

* **Text** (`Ctrl+C` in `y-dit`): what is shown. Bullets and list numbers are
  left out, table cells are parted by tabs.
* **Markdown** (`Ctrl+Shift+C`): the source. An element's marks are taken when
  all of it is selected, or when the selection goes out of it; a heading's,
  list item's or quote's marks when its line is taken from the start.

## Links

The pointer on a link shows its address in a tooltip, at once, cut in its
middle when too long. It is the address as written: nothing is resolved or
fetched. **Copy link** (the right-click menu in `y-dit`, a right click in
`md-view`) copies the same.

## Pictures, larger

A click on a picture that is not a link shows it over the area the host gives
(`y-dit`: its window under the tabs), dimmed behind. It opens fitted; a click
switches to its own pixels, where a drag or the wheel moves it; a click beside
it or `Escape` closes it. While it is open the view takes the mouse and keys.
The host composes page and overlay in one buffer (`paint_picture` after its own
painting), or the dimming flickers.

**Copy image** (right click) puts the picture on the clipboard at its own size
(`y_core::clipboard::set_image`), in three forms: the PNG file itself when it is
one, a bitmap with its alpha channel, and a bitmap on white for programs that
know neither. Which one is pasted is the other program's choice. Above 24
million pixels the bitmaps, and the overlay, are scaled down.

## Safety

A document is not trusted. Pictures are read only from a **relative path** next
to the text: no address, no network path, no absolute path, files up to 32 MB,
sides up to 10,000 pixels, shown no higher than 4,096.

## Examples

```sh
cargo run -p y-markdown --example md-view -- file.md [--dark]
cargo run -p y-markdown --example md-shot -- file.md out.png   # offscreen
cargo run -p y-markdown --example md-spike -- window file.md
```

## Limits today

* Remote pictures (badges) and SVG show their alt text in a frame.
* Code blocks wrap long lines: there is no horizontal scroll. The lexer knows
  one C-like shape, so some languages are coloured roughly, many not at all.
* No emoji shortcodes (`:smile:`), math or diagrams.
* HTML tables and lists are shown as their text; `details` cannot be closed.
* No find. No keyboard selection except select all.
* A link or footnote defined in another segment than where it is used is not
  resolved. A selection over 2 MB cannot be copied as text.
* `Doc::new`, `sync` after a change and following an `#anchor` read the whole
  text on the caller's thread.
* A picture changed on disk is not read again.

## How it will evolve

**Decided:**

* one binary, one window: the preview sits beside the editor in `y-dit`, in
  step with it (D9);
* the three renderers, `auto` first;
* a **viewer on its own**, `y-md`, is a host to design for; when it is built
  is not decided.

**Expected, nothing of it built:**

| Change | Needed by |
| --- | --- |
| Following the file when it changes on disk, keeping the place | `y-md`, D10's preview mode |
| Find | `y-md` |
| Scroll sync both ways (the runs know their source now) | `y-dit` |
| Cutting the segments on a worker | large files |
| The renderer chosen in `y-dit.xml` | D8, D9 |

The loader of the DirectWrite libraries in `dw` is a copy of `y-core`'s private
one: it should move to `y-core` and be shared.

## Tests

```sh
cargo test -p y-markdown
```

The design and its reasons:
[`apps/y-dit/docs/design/plan.md`](../../apps/y-dit/docs/design/plan.md)
(D9, D10) and [`spikes.md`](../../apps/y-dit/docs/spikes.md) (S4).
