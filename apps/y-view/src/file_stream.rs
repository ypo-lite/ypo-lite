//! Gives WIC a file we opened ourselves, as a stream. WIC cannot be given the
//! path of a pasted picture: it does not let others delete a file it opens,
//! and that file must stay deletable, being removed on closing
//! (`crate::pasted`).

use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

use windows::Win32::Foundation::{E_NOTIMPL, E_POINTER, S_OK};
use windows::Win32::System::Com::{
    ISequentialStream_Impl, IStream, IStream_Impl, LOCKTYPE, STATFLAG, STATSTG, STGC, STGTY_STREAM,
    STREAM_SEEK, STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::core::{Error, HRESULT, Ref, Result, implement};

#[implement(IStream)]
struct FileStream(File);

/// `file` as a stream that reads, writes and seeks in it.
pub(crate) fn of(file: File) -> IStream {
    FileStream(file).into()
}

impl ISequentialStream_Impl for FileStream_Impl {
    fn Read(&self, pv: *mut c_void, cb: u32, pcbread: *mut u32) -> HRESULT {
        if pv.is_null() {
            return E_POINTER;
        }
        // SAFETY: the caller's buffer of `cb` bytes.
        let buffer = unsafe { std::slice::from_raw_parts_mut(pv.cast::<u8>(), cb as usize) };
        let mut done = 0;
        while done < buffer.len() {
            match (&self.0).read(&mut buffer[done..]) {
                Ok(0) => break,
                Ok(read) => done += read,
                Err(error) => return Error::from(error).code(),
            }
        }
        if !pcbread.is_null() {
            // SAFETY: the caller's count, asked for.
            unsafe { *pcbread = done as u32 };
        }
        S_OK
    }

    fn Write(&self, pv: *const c_void, cb: u32, pcbwritten: *mut u32) -> HRESULT {
        if pv.is_null() {
            return E_POINTER;
        }
        // SAFETY: the caller's buffer of `cb` bytes.
        let buffer = unsafe { std::slice::from_raw_parts(pv.cast::<u8>(), cb as usize) };
        if let Err(error) = (&self.0).write_all(buffer) {
            return Error::from(error).code();
        }
        if !pcbwritten.is_null() {
            // SAFETY: the caller's count, asked for.
            unsafe { *pcbwritten = cb };
        }
        S_OK
    }
}

impl IStream_Impl for FileStream_Impl {
    fn Seek(&self, by: i64, origin: STREAM_SEEK, position: *mut u64) -> Result<()> {
        let to = match origin {
            STREAM_SEEK_SET => SeekFrom::Start(by as u64),
            STREAM_SEEK_CUR => SeekFrom::Current(by),
            STREAM_SEEK_END => SeekFrom::End(by),
            _ => return Err(E_NOTIMPL.into()),
        };
        let at = (&self.0).seek(to)?;
        if !position.is_null() {
            // SAFETY: the caller's position, asked for.
            unsafe { *position = at };
        }
        Ok(())
    }

    fn SetSize(&self, size: u64) -> Result<()> {
        Ok(self.0.set_len(size)?)
    }

    fn Stat(&self, found: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if found.is_null() {
            return Err(E_POINTER.into());
        }
        let size = self.0.metadata()?.len();
        // SAFETY: the caller's structure. No name is given, whatever asked.
        unsafe {
            *found = STATSTG {
                r#type: STGTY_STREAM.0 as u32,
                cbSize: size,
                ..Default::default()
            };
        }
        Ok(())
    }

    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }

    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Clone(&self) -> Result<IStream> {
        Err(E_NOTIMPL.into())
    }
}
