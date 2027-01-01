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

## Do not reinvent the wheel

Windows already provides a lot of functions and features, tested on millions of
computers and already on yours. We look there first.

We do not need an external crate to load an image when the system can do it and has
codecs for it. In the same way, leaves copying, moving and deleting files to the
Windows Shell.

## Security

**Every dependency is a risk.** A new crate brings code we did not write (or read),
often with its own dependencies, and any of them can have a security issue.\
We already have enough to check on our side. Before adding one, we ask whether
Windows can do the job.

**Speed does not justify bypassing the system.** Windows copy and move can be slow,
and it is tempting to write a "faster" one. That is a risk we do not want to take.\
The system functions tell Windows that a copy is taking place, and recent versions pass
this on to the antivirus, which can check that there is no harm. They also carry
over details that are easy to miss or forget, such as *alternate data streams*: one
of them is what marks a file as downloaded from the Internet.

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
