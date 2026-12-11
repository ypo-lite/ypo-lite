# y-build

The `build.rs` helper of the applications: compiles an app's `.rc` (icon,
manifest, version info) into the executable, filling the `@VERSION@` and
`@VERSION_COMMAS@` tokens from the crate's version. See `src/lib.rs`.

It is its own crate, with no `windows` dependency, so a build script does not
drag `y-core` (and the `windows` crate) into the host build.

```toml
[build-dependencies]
y-build.workspace = true
```

```rust
// build.rs
fn main() {
    y_build::embed_resources("rsc/<app>.rc");
}
```
