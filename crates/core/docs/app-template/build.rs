//! Compiles `rsc/app.rc` into the executable (icon, manifest, version info).

fn main() {
    y_build::embed_resources("rsc/app.rc");
}
