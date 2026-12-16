//! The submodules a repository's index lists. `git status` looks into every
//! one that is there, with **its** configuration, so the analysis must find
//! them all. `.gitmodules` will not do: git does not need a submodule to be
//! in it. So the index itself is read, before anything else opens the
//! repository (`gitformat-index` describes the format).

/// The mode of a submodule's entry.
const GITLINK: u32 = 0o160_000;

/// Why the submodules cannot be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// Not an index this reader knows, or a damaged one.
    Format,
    /// A split index keeps entries in another file.
    Split,
}

/// The bytes of an index, read from `at` on.
struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Unreadable> {
        let end = self.at.checked_add(count).ok_or(Unreadable::Format)?;
        let taken = self.data.get(self.at..end).ok_or(Unreadable::Format)?;
        self.at = end;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, Unreadable> {
        Ok(self.take(1)?[0])
    }

    fn number(&mut self) -> Result<u32, Unreadable> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn short(&mut self) -> Result<u16, Unreadable> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    /// Up to the next NUL, which is taken too.
    fn text(&mut self) -> Result<&'a [u8], Unreadable> {
        let rest = self.data.get(self.at..).ok_or(Unreadable::Format)?;
        let length = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(Unreadable::Format)?;
        let text = self.take(length)?;
        self.byte()?;
        Ok(text)
    }

    /// git's variable-length number, in version 4's paths.
    fn offset(&mut self) -> Result<usize, Unreadable> {
        let mut byte = self.byte()?;
        let mut value = usize::from(byte & 0x7f);
        while byte & 0x80 != 0 {
            byte = self.byte()?;
            value = value
                .checked_add(1)
                .and_then(|v| v.checked_mul(128))
                .ok_or(Unreadable::Format)?
                | usize::from(byte & 0x7f);
        }
        Ok(value)
    }
}

/// The paths of the submodules (from the root, with `/`). `id_length` is the
/// length of an object id: 20, or 32 in a SHA-256 repository.
pub fn submodules(data: &[u8], id_length: usize) -> Result<Vec<String>, Unreadable> {
    let mut bytes = Bytes { data, at: 0 };
    if bytes.take(4)? != b"DIRC" {
        return Err(Unreadable::Format);
    }
    let version = bytes.number()?;
    if !(2..=4).contains(&version) {
        return Err(Unreadable::Format);
    }
    let count = bytes.number()?;
    let mut found = Vec::new();
    // Version 4 writes a path as a change of the one before.
    let mut previous: Vec<u8> = Vec::new();
    for _ in 0..count {
        let start = bytes.at;
        // Two times, device and file id come before the mode.
        bytes.take(24)?;
        let mode = bytes.number()?;
        // User, group, size, then the object id.
        bytes.take(12 + id_length)?;
        let flags = bytes.short()?;
        if version >= 3 && flags & 0x4000 != 0 {
            bytes.short()?;
        }
        let path: &[u8] = if version == 4 {
            let strip = bytes.offset()?;
            let keep = previous
                .len()
                .checked_sub(strip)
                .ok_or(Unreadable::Format)?;
            previous.truncate(keep);
            previous.extend_from_slice(bytes.text()?);
            &previous
        } else {
            let length = usize::from(flags & 0x0fff);
            let path = if length < 0x0fff {
                bytes.take(length)?
            } else {
                let path = bytes.text()?;
                bytes.at -= 1;
                path
            };
            // One to eight NULs make the entry a multiple of eight long.
            let size = (bytes.at - start + 8) & !7;
            bytes.take(size - (bytes.at - start))?;
            path
        };
        if mode == GITLINK {
            let path = std::str::from_utf8(path).map_err(|_| Unreadable::Format)?;
            // A conflict lists a path several times, together.
            if found.last().is_none_or(|last| last != path) {
                found.push(path.to_string());
            }
        }
    }
    // The extensions, then the file's own id.
    let end = data
        .len()
        .checked_sub(id_length)
        .ok_or(Unreadable::Format)?;
    while bytes.at < end {
        let name = bytes.take(4)?;
        let length = bytes.number()? as usize;
        if name == b"link" {
            return Err(Unreadable::Split);
        }
        bytes.take(length)?;
    }
    if bytes.at == end {
        Ok(found)
    } else {
        Err(Unreadable::Format)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_an_index_or_is_cut_short_is_not_read() {
        assert_eq!(submodules(b"", 20), Err(Unreadable::Format));
        assert_eq!(submodules(b"nonsense here", 20), Err(Unreadable::Format));
        let mut empty = b"DIRC\0\0\0\x02\0\0\0\0".to_vec();
        empty.extend([0; 20]);
        assert_eq!(submodules(&empty, 20), Ok(Vec::new()));
        // It says there is an entry, and there is none.
        let mut short = b"DIRC\0\0\0\x02\0\0\0\x01".to_vec();
        short.extend([0; 20]);
        assert_eq!(submodules(&short, 20), Err(Unreadable::Format));
        let mut split = b"DIRC\0\0\0\x02\0\0\0\0link\0\0\0\0".to_vec();
        split.extend([0; 20]);
        assert_eq!(submodules(&split, 20), Err(Unreadable::Split));
    }
    // Real indexes, versions 2 and 4, are read in `analysis`'s tests.
}
