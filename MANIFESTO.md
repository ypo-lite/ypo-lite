# The Ypo-Lite manifesto

Why our tools are built the way they are.

## Where we come from

[GUIPro](http://glatigny.github.io/guipro/) has been around for almost 20 years. It
started as a handful of tools written mostly for their own author, with many
experiments along the way, and nobody spent time advertising them.

Over the years the code asked for a cleanup, and editing XML by hand was not the
friendliest way to set things up. Ypo-Lite is our answer to both: the same useful
ideas, rewritten in Rust, with settings apps for those who prefer not to touch a file.

We are happy that tools such as PowerToys now bring some of these features to many
people. We simply think they can be provided with far fewer resources.

## Frugality

A tool that stays open all day should be almost invisible to your computer.

Frugality covers every resource: memory, CPU, libraries and dependencies. When we
have to choose, **memory comes first**. A few milliseconds of processing are soon
over, but what sits in memory stays there for hours. Many applications seem to have
forgotten what "embedded" means. We try to remember.

- A resident tool with no window open should use **less than 4 MB** of private memory.
- A window may cost more: it depends on what it has to show and handle.
- A feature you do not use should cost you as little as possible, ideally nothing.

For example, colour emoji need DirectWrite and Direct2D, which take several
megabytes once loaded. Y-Snap can draw them in a short-lived copy of itself, so the
running tool never loads DirectX.

## One tool, one job

Our tools are for everybody, and everybody pays for every feature. Before adding one,
we ask whether most users could use it, and what it costs those who will not.

A request from a single person still deserves attention. Perhaps it can be shaped to
help more people, or perhaps it belongs in another tool. Saying "not in this one" is
often the best way to keep a tool small. The Unix philosophy helps with those choices.

GUIPro relied on plugins: you enabled what you wanted and accepted its memory cost.
Ypo-Lite has no plugin system today. We will see how this need evolves.

## Our technical choices

**Rust.** Six years of using it, years of research on these tools and a much improved
`windows` crate made this the right moment.

**Win32 and GDI.** They integrate well with Windows and need no large buffers, unlike
GPU rendering. Standard Windows controls also bring accessibility support. Where we
draw our own interface, providing it is our job.

**WinUI for the settings apps.** They are pleasant and friendly, but they use more
memory and need the Windows App Runtime. We accept that because you open them, change
what you need and close them. The tools themselves do not depend on them.

**Not a web view.** We like Tauri, and it suits some kinds of applications. It still
runs a browser engine underneath, which is too much for these.

**Few dependencies, few DLLs.** Each one can use memory we do not control, and each
one is code we have to trust.

**No dogma.** We do not reject a technology only because it costs memory. If the
benefit is real and the cost is reasonable, we use it. If something lighter does the
same job well, it wins.

## Your computer, your data

- **No telemetry.**
- **No automatic updates.** Nothing checks for new versions behind your back. If we
  ever provide a tool for that, it will run only when you start it.
- **Open source**, so you do not have to take our word for any of this.

Security and privacy are not options.