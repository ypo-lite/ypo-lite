//! Compiles `rsc/y-pop-config.rc` into the executable (icon + version info).

fn main() {
    y_build::embed_resources("rsc/y-pop-config.rc");
}
