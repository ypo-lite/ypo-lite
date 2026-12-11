//! The logo of a packaged (Store) app, read from its own files.
//!
//! The shell's way (`shell:AppsFolder\<id>` and its image factory, see
//! [`super::cache`]) loads about 45 DLLs (the app resolver, the state
//! repository, the Start tile data, the thumbnail cache, the imaging
//! codecs…) and about 6 MB that a process never gives back: seen in y-pop at
//! the first letter typed. This reads what the shell reads, and nothing else:
//!
//! 1. the package folder, from the package family of the id
//!    (`GetPackagesByPackageFamily`, `GetPackagePathByFullName`: in
//!    `kernelbase`, already loaded);
//! 2. its `AppxManifest.xml`, for the logo the app's `VisualElements` name;
//! 3. the file of that name that suits the size best (`Logo.targetsize-48.png`,
//!    `Logo.scale-200.png`…), which is decoded by [`crate::png`] and scaled.
//!
//! Anything unusual (a logo only in `resources.pri`, an unreadable folder, an
//! interlaced PNG) is `None`, and the caller falls back on the shell.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Storage::Packaging::Appx::{
    GetPackagePathByFullName, GetPackagesByPackageFamily,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::Icon;
use crate::png::{Image, decode_rgba};
use crate::xml::Document;

/// The logos of a manifest, from the one a small icon wants to the one a
/// tile wants.
const LOGO_ATTRIBUTES: [&str; 4] = [
    "Square44x44Logo",
    "Square150x150Logo",
    "Square71x71Logo",
    "Logo",
];

/// The largest logo file read: a logo is a few KB, a damaged one is not.
const MAX_FILE: u64 = 4 * 1024 * 1024;

/// The logo of the app `app_id` (`<PackageFamilyName>!<AppId>`) as an icon of
/// `size` pixels, or `None`.
pub fn logo(app_id: &str, size: i32) -> Option<Icon> {
    let (family, app) = app_id.split_once('!')?;
    let folder = install_folder(family)?;
    let manifest = std::fs::read_to_string(folder.join("AppxManifest.xml")).ok()?;
    let relative = logo_of(&manifest, app)?;
    let file = best_file(&folder, &relative, size)?;
    if std::fs::metadata(&file).ok()?.len() > MAX_FILE {
        return None;
    }
    let image = decode_rgba(&std::fs::read(file).ok()?)?;
    let side = usize::try_from(size)
        .ok()
        .filter(|side| (1..=256).contains(side))?;
    Icon::from_pixels(size, &fitted(&image, side))
}

/// Where the newest installed package of the family lives.
fn install_folder(family: &str) -> Option<PathBuf> {
    let family = HSTRING::from(family);
    let (mut count, mut length) = (0u32, 0u32);
    // SAFETY: the sizes are asked first (null buffers), then both buffers are
    // given at the size answered.
    let names = unsafe {
        let first = GetPackagesByPackageFamily(&family, &mut count, None, &mut length, None);
        if first != ERROR_INSUFFICIENT_BUFFER || count == 0 {
            return None;
        }
        let mut pointers = vec![PWSTR::null(); count as usize];
        let mut buffer = vec![0u16; length as usize];
        let second = GetPackagesByPackageFamily(
            &family,
            &mut count,
            Some(pointers.as_mut_ptr()),
            &mut length,
            Some(PWSTR(buffer.as_mut_ptr())),
        );
        if second.0 != 0 {
            return None;
        }
        pointers
            .iter()
            .take(count as usize)
            .filter_map(|name| name.to_string().ok())
            .collect::<Vec<_>>()
    };
    // Full names are `Name_Version_Architecture_ResourceId_PublisherId`: the
    // highest version is the one that runs.
    names
        .into_iter()
        .max_by_key(|name| version_of(name))
        .and_then(|name| path_of(&name))
}

/// The four numbers of the version in a package full name.
fn version_of(full_name: &str) -> [u32; 4] {
    let mut numbers = [0u32; 4];
    let version = full_name.split('_').nth(1).unwrap_or_default();
    for (slot, part) in numbers.iter_mut().zip(version.split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    numbers
}

fn path_of(full_name: &str) -> Option<PathBuf> {
    let name = HSTRING::from(full_name);
    let mut length = 0u32;
    // SAFETY: the length is asked first, then the buffer is given at it.
    unsafe {
        let first = GetPackagePathByFullName(&name, &mut length, None);
        if first != ERROR_INSUFFICIENT_BUFFER || length == 0 {
            return None;
        }
        let mut buffer = vec![0u16; length as usize];
        let second = GetPackagePathByFullName(
            PCWSTR(name.as_ptr()),
            &mut length,
            Some(PWSTR(buffer.as_mut_ptr())),
        );
        if second.0 != 0 {
            return None;
        }
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buffer[..end])))
    }
}

/// The logo (a path inside the package, `Assets\Logo.png`) that application
/// `app` of a manifest names for its tile.
fn logo_of(manifest: &str, app: &str) -> Option<String> {
    let document = Document::parse(manifest).ok()?;
    let applications = document.root().child("Applications")?;
    let application = applications
        .children_named("Application")
        .find(|application| application.attr("Id") == Some(app))?;
    // `uap:VisualElements`, `m2:VisualElements`: the prefix varies.
    let visual = application
        .children()
        .find(|element| element.name().ends_with("VisualElements"))?;
    LOGO_ATTRIBUTES
        .iter()
        .find_map(|attribute| visual.attr(attribute))
        .map(str::to_owned)
}

/// The file of the package that best serves a logo named `relative` at `size`
/// pixels: its directory is read for the variants (`Logo.scale-200.png`).
fn best_file(folder: &Path, relative: &str, size: i32) -> Option<PathBuf> {
    let relative = relative.replace('/', "\\");
    let (directory, file) = match relative.rsplit_once('\\') {
        Some((directory, file)) => (folder.join(directory), file.to_owned()),
        None => (folder.to_path_buf(), relative),
    };
    let (stem, extension) = file.rsplit_once('.')?;
    let mut best: Option<(Rank, PathBuf)> = None;
    for entry in std::fs::read_dir(directory).ok()?.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rank) = rank(name, stem, extension, size) else {
            continue;
        };
        if best.as_ref().is_none_or(|(held, _)| rank < *held) {
            best = Some((rank, entry.path()));
        }
    }
    best.map(|(_, path)| path)
}

/// How well a file suits: lower is better. Compared field by field.
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Debug)]
struct Rank {
    /// 0 for a file big enough for the size, 1 for one that is too small.
    too_small: u8,
    /// How far it is from the size: the excess of one big enough, the
    /// shortfall of one too small.
    distance: u32,
    /// 0 for a logo with no background plate (`altform-unplated`).
    plated: u8,
}

/// `name` as a variant of `stem.extension`, ranked for `size`; `None` if it is
/// not one (another logo, another extension, a high-contrast or a language
/// variant that would not look like the others).
fn rank(name: &str, stem: &str, extension: &str, size: i32) -> Option<Rank> {
    let name = name.to_ascii_lowercase();
    let rest = name.strip_prefix(&stem.to_ascii_lowercase())?;
    let rest = rest.strip_suffix(&format!(".{}", extension.to_ascii_lowercase()))?;
    // `` (the file itself) or `.qualifier[_qualifier…]`.
    let qualifiers = match rest {
        "" => "",
        _ => rest.strip_prefix('.')?,
    };
    let (mut pixels, mut unplated, mut scale_less) = (None, false, true);
    for qualifier in qualifiers.split('_').filter(|q| !q.is_empty()) {
        let (key, value) = qualifier.split_once('-').unwrap_or((qualifier, ""));
        match (key, value) {
            ("targetsize", n) => {
                pixels = Some(n.parse::<u32>().ok()?);
                scale_less = false;
            }
            ("scale", n) => {
                // The scales are percentages of a 44 px tile: a logo of
                // `Square44x44Logo` is 44 px at 100.
                pixels = Some(n.parse::<u32>().ok()? * 44 / 100);
                scale_less = false;
            }
            ("altform", "unplated") => unplated = true,
            // Contrast, theme, language, layout direction, plates, lightunplated…
            _ => return None,
        }
    }
    let have = pixels.unwrap_or(if scale_less { 44 } else { 0 });
    let wanted = size.max(1) as u32;
    let (too_small, distance) = if have >= wanted {
        (0, have - wanted)
    } else {
        (1, wanted - have)
    };
    Some(Rank {
        too_small,
        distance,
        plated: u8::from(!unplated),
    })
}

/// `image` in a `side`×`side` square as `0xAARRGGBB` straight-alpha words:
/// shrunk to fit by averaging (a logo is most often bigger than the icon),
/// centred, never enlarged.
fn fitted(image: &Image, side: usize) -> Vec<u32> {
    let (width, height) = (image.width as usize, image.height as usize);
    let longest = width.max(height);
    // The size the image has once fitted.
    let (target_width, target_height) = if longest <= side {
        (width, height)
    } else {
        (
            (width * side / longest).max(1),
            (height * side / longest).max(1),
        )
    };
    let (left, top) = ((side - target_width) / 2, (side - target_height) / 2);
    let mut out = vec![0u32; side * side];
    for ty in 0..target_height {
        // The source rows and columns that fall in this pixel.
        let (y0, y1) = (
            ty * height / target_height,
            ((ty + 1) * height).div_ceil(target_height),
        );
        for tx in 0..target_width {
            let (x0, x1) = (
                tx * width / target_width,
                ((tx + 1) * width).div_ceil(target_width),
            );
            // Averaged with the alpha as weight, so a transparent pixel's
            // colour does not bleed into its neighbours.
            let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for y in y0..y1.min(height) {
                for x in x0..x1.min(width) {
                    let at = (y * width + x) * 4;
                    let alpha = u64::from(image.rgba[at + 3]);
                    r += u64::from(image.rgba[at]) * alpha;
                    g += u64::from(image.rgba[at + 1]) * alpha;
                    b += u64::from(image.rgba[at + 2]) * alpha;
                    a += alpha;
                    n += 1;
                }
            }
            if n == 0 || a == 0 {
                continue;
            }
            let (alpha, red, green, blue) = (
                (a / n) as u32,
                (r / a) as u32,
                (g / a) as u32,
                (b / a) as u32,
            );
            out[(top + ty) * side + left + tx] = alpha << 24 | red << 16 | green << 8 | blue;
        }
    }
    out
}

#[cfg(test)]
mod tests;
