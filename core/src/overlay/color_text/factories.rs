//! The Direct2D and DirectWrite factories, and the two libraries they come
//! from, loaded by hand.
//!
//! Importing `D2D1CreateFactory` the usual way makes the loader map both
//! libraries (and what they pull in) when the process starts, whether or not a
//! single emoji is ever drawn, and keeps them for the life of the process.
//! Here [`Factories::load`] maps them for the first paint that needs them, and
//! dropping the factories unmaps them: a process that draws no colour text
//! pays nothing, and one that did gives everything back once it is done.

use std::ffi::c_void;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE, D2D1_FACTORY_TYPE_SINGLE_THREADED, ID2D1Factory,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE, DWRITE_FACTORY_TYPE_SHARED, IDWriteFactory,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{Error, GUID, HRESULT, Interface, PCSTR, Result, w};

type CreateD2d = unsafe extern "system" fn(
    D2D1_FACTORY_TYPE,
    *const GUID,
    *const c_void,
    *mut *mut c_void,
) -> HRESULT;
type CreateDwrite =
    unsafe extern "system" fn(DWRITE_FACTORY_TYPE, *const GUID, *mut *mut c_void) -> HRESULT;

/// A Direct2D factory (single-threaded, so one per thread) and a shared
/// DirectWrite one.
pub struct Factories {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    /// Declared last: fields drop in order, and the interfaces above must be
    /// released while their libraries are still mapped.
    _mapped: MappedLibraries,
}

/// The two libraries, unmapped when dropped.
struct MappedLibraries {
    d2d1: HMODULE,
    dwrite: HMODULE,
}

impl Drop for MappedLibraries {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.dwrite);
            let _ = FreeLibrary(self.d2d1);
        }
    }
}

impl MappedLibraries {
    fn load() -> Result<Self> {
        unsafe {
            let d2d1 = LoadLibraryW(w!("d2d1.dll"))?;
            match LoadLibraryW(w!("dwrite.dll")) {
                Ok(dwrite) => Ok(Self { d2d1, dwrite }),
                Err(error) => {
                    let _ = FreeLibrary(d2d1);
                    Err(error)
                }
            }
        }
    }
}

impl Factories {
    /// Maps the libraries and makes the factories. Nothing stays mapped on
    /// failure.
    pub fn load() -> Result<Self> {
        let mapped = MappedLibraries::load()?;
        // SAFETY: both functions are looked up by their documented names and
        // have the signatures declared above; the libraries stay mapped for
        // as long as `mapped` lives, which is past every use of the pointers.
        unsafe {
            let create_d2d: CreateD2d = std::mem::transmute(
                GetProcAddress(mapped.d2d1, PCSTR(c"D2D1CreateFactory".as_ptr().cast()))
                    .ok_or_else(Error::from_thread)?,
            );
            let create_dwrite: CreateDwrite = std::mem::transmute(
                GetProcAddress(mapped.dwrite, PCSTR(c"DWriteCreateFactory".as_ptr().cast()))
                    .ok_or_else(Error::from_thread)?,
            );

            let mut raw = std::ptr::null_mut();
            create_d2d(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                &ID2D1Factory::IID,
                std::ptr::null(),
                &mut raw,
            )
            .ok()?;
            let d2d = ID2D1Factory::from_raw(raw);

            let mut raw = std::ptr::null_mut();
            create_dwrite(DWRITE_FACTORY_TYPE_SHARED, &IDWriteFactory::IID, &mut raw).ok()?;
            let dwrite = IDWriteFactory::from_raw(raw);

            Ok(Self {
                d2d,
                dwrite,
                _mapped: mapped,
            })
        }
    }
}
