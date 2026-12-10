use super::*;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         IgnorableNamespaces="uap">
  <Identity Name="Some.App" Version="1.2.3.4"/>
  <Applications>
    <Application Id="Other">
      <uap:VisualElements Square44x44Logo="Assets\Other44.png"/>
    </Application>
    <Application Id="App" Executable="app.exe">
      <uap:VisualElements DisplayName="x" Square150x150Logo="Assets\Tile.png"
                          Square44x44Logo="Assets\Small.png" BackgroundColor="transparent"/>
    </Application>
  </Applications>
</Package>"#;

#[test]
fn the_logo_is_the_small_one_of_the_right_application() {
    assert_eq!(
        logo_of(MANIFEST, "App").as_deref(),
        Some(r"Assets\Small.png")
    );
    assert_eq!(
        logo_of(MANIFEST, "Other").as_deref(),
        Some(r"Assets\Other44.png")
    );
    assert_eq!(logo_of(MANIFEST, "Missing"), None);
    assert_eq!(logo_of("<not xml", "App"), None);
}

#[test]
fn the_version_of_a_full_name_orders_numerically() {
    let old = version_of("Some.App_1.9.0.0_x64__8wekyb3d8bbwe");
    let new = version_of("Some.App_1.10.0.0_x64__8wekyb3d8bbwe");
    assert!(old < new);
    assert_eq!(version_of("nonsense"), [0; 4]);
}

fn best<'a>(names: &[&'a str], size: i32) -> Option<&'a str> {
    names
        .iter()
        .filter_map(|name| rank(name, "Logo", "png", size).map(|rank| (rank, *name)))
        .min()
        .map(|(_, name)| name)
}

#[test]
fn the_variant_nearest_the_size_wins_and_a_small_one_loses_to_a_big_one() {
    let names = [
        "Logo.scale-100.png",
        "Logo.scale-200.png",
        "Logo.targetsize-32.png",
        "Logo.targetsize-48.png",
        "Logo.targetsize-48_altform-unplated.png",
        "Logo.targetsize-256.png",
    ];
    // Unplated beats plated at the same size.
    assert_eq!(
        best(&names, 48),
        Some("Logo.targetsize-48_altform-unplated.png")
    );
    assert_eq!(best(&names, 20), Some("Logo.targetsize-32.png"));
    // 64 wanted: scale-200 is 88, the closest above.
    assert_eq!(best(&names, 64), Some("Logo.scale-200.png"));
    // Nothing big enough: the biggest.
    assert_eq!(best(&names[..2], 300), Some("Logo.scale-200.png"));
}

#[test]
fn other_logos_and_special_variants_are_not_candidates() {
    for name in [
        "Other.png",
        "Logo2.png",
        "Logo.scale-200.jpg",
        "Logo.targetsize-48_contrast-white.png",
        "Logo.scale-200_theme-dark.png",
        "Logo.language-fr.png",
    ] {
        assert!(rank(name, "Logo", "png", 48).is_none(), "{name}");
    }
    assert!(rank("LOGO.PNG", "Logo", "png", 48).is_some());
    assert!(rank("Logo.png", "Logo", "png", 48).is_some());
}

fn image(width: u32, height: u32, pixel: [u8; 4]) -> Image {
    Image {
        width,
        height,
        rgba: pixel.repeat((width * height) as usize),
    }
}

#[test]
fn a_big_logo_is_averaged_down_and_a_small_one_centred_unscaled() {
    let big = fitted(&image(64, 64, [200, 100, 50, 255]), 16);
    assert!(big.iter().all(|&p| p == 0xFFC8_6432), "{:08X}", big[0]);

    let small = fitted(&image(4, 4, [255, 0, 0, 255]), 16);
    assert_eq!(small.iter().filter(|&&p| p != 0).count(), 16);
    assert_eq!(small[6 * 16 + 6], 0xFFFF_0000);
    assert_eq!(small[0], 0);

    // A wide one keeps its proportions.
    let wide = fitted(&image(32, 16, [0, 255, 0, 255]), 16);
    assert_eq!(wide.iter().filter(|&&p| p != 0).count(), 16 * 8);
}

#[test]
fn a_transparent_pixel_does_not_bleed_its_colour() {
    let mut half = image(2, 1, [255, 0, 0, 255]);
    half.rgba[4..8].copy_from_slice(&[0, 0, 255, 0]); // blue, invisible
    let one = fitted(&half, 1);
    assert_eq!(one[0], 0x7FFF_0000, "{:08X}", one[0]);
}

/// On this machine, if the Calculator is installed: its logo comes from the
/// package, with no shell involved.
#[test]
fn an_installed_apps_logo_is_read_from_its_package() {
    let id = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
    if install_folder("Microsoft.WindowsCalculator_8wekyb3d8bbwe").is_none() {
        eprintln!("skipped: not installed");
        return; // not installed here
    }
    let icon = logo(id, 32).expect("a logo");
    let pixels = icon.to_pixels(32).expect("it draws");
    assert!(pixels.iter().any(|p| p >> 24 != 0), "something is opaque");
}
