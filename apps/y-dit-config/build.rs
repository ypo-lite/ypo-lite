//! Compiles `rsc/y-dit-config.rc` into the executable (icon, version info).

fn main() {
    y_build::embed_resources("rsc/y-dit-config.rc");
}
