//! A zlib/deflate decoder (RFC 1950, RFC 1951): stored, fixed and dynamic
//! Huffman blocks. Just enough to read a PNG without WIC (which loads a dozen
//! DLLs that a process then keeps).
//!
//! The Adler-32 is not checked: the PNG chunk CRCs are not either, a damaged
//! file shows as wrong pixels or a refusal, and nobody depends on better.

/// Longest Huffman code of deflate.
const MAX_BITS: usize = 15;

/// Base lengths of the length codes 257..=285, and their extra bits.
const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
/// Base distances of the distance codes 0..=29, and their extra bits.
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
/// The order the code lengths of a dynamic block's code lengths come in.
const CLEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// Decodes a zlib stream. `limit` is the most bytes it may produce: a stream
/// that wants more is refused (`None`), so a crafted file cannot ask for
/// gigabytes. `None` too for any malformed stream.
pub fn zlib(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    // CMF: deflate with a window of at most 32 KB; FLG: no preset dictionary,
    // and the two bytes a multiple of 31.
    let (cmf, flg) = (*data.first()?, *data.get(1)?);
    if cmf & 0x0F != 8
        || cmf >> 4 > 7
        || flg & 0x20 != 0
        || (u16::from(cmf) << 8 | u16::from(flg)) % 31 != 0
    {
        return None;
    }
    deflate(&data[2..], limit)
}

/// A canonical Huffman code, decoded a bit at a time (small and slow enough,
/// for a 64 px logo).
struct Code {
    /// How many codes there are of each length.
    count: [u16; MAX_BITS + 1],
    /// The symbols, ordered by code.
    symbols: Vec<u16>,
}

impl Code {
    /// From the length of the code of each symbol (0: none). `None` for an
    /// over-subscribed set; an incomplete one is allowed (a lone distance code).
    fn new(lengths: &[u8]) -> Option<Code> {
        let mut count = [0u16; MAX_BITS + 1];
        for &length in lengths {
            count[usize::from(length)] += 1;
        }
        count[0] = 0;
        let mut left = 1i32;
        for &n in &count[1..] {
            left = (left << 1) - i32::from(n);
            if left < 0 {
                return None;
            }
        }
        let mut offsets = [0u16; MAX_BITS + 2];
        for length in 1..=MAX_BITS {
            offsets[length + 1] = offsets[length] + count[length];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                symbols[usize::from(offsets[usize::from(length)])] = symbol as u16;
                offsets[usize::from(length)] += 1;
            }
        }
        Some(Code { count, symbols })
    }
}

/// The bits of the input, least significant first.
struct Bits<'a> {
    data: &'a [u8],
    position: usize,
    held: u32,
    held_bits: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits {
            data,
            position: 0,
            held: 0,
            held_bits: 0,
        }
    }

    fn take(&mut self, count: u32) -> Option<u32> {
        while self.held_bits < count {
            let byte = *self.data.get(self.position)?;
            self.position += 1;
            self.held |= u32::from(byte) << self.held_bits;
            self.held_bits += 8;
        }
        let value = self.held & ((1u32 << count) - 1);
        self.held >>= count;
        self.held_bits -= count;
        Some(value)
    }

    /// The next symbol of `code`.
    fn symbol(&mut self, code: &Code) -> Option<u16> {
        let (mut first, mut index, mut value) = (0i32, 0i32, 0i32);
        for length in 1..=MAX_BITS {
            value |= self.take(1)? as i32;
            let count = i32::from(code.count[length]);
            if value - count < first {
                return code
                    .symbols
                    .get((index + (value - first)) as usize)
                    .copied();
            }
            index += count;
            first = (first + count) << 1;
            value <<= 1;
        }
        None
    }

    /// Drops the bits left in the current byte.
    fn align(&mut self) {
        self.held = 0;
        self.held_bits = 0;
    }
}

/// Decodes a raw deflate stream.
fn deflate(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut bits = Bits::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => stored(&mut bits, &mut out, limit)?,
            1 => {
                let (literals, distances) = fixed_codes();
                block(&mut bits, &mut out, limit, &literals, &distances)?;
            }
            2 => {
                let (literals, distances) = dynamic_codes(&mut bits)?;
                block(&mut bits, &mut out, limit, &literals, &distances)?;
            }
            _ => return None,
        }
        if last {
            return Some(out);
        }
    }
}

fn stored(bits: &mut Bits, out: &mut Vec<u8>, limit: usize) -> Option<()> {
    bits.align();
    let head = bits.data.get(bits.position..bits.position + 4)?;
    let length = usize::from(u16::from_le_bytes([head[0], head[1]]));
    if head[0] != !head[2] || head[1] != !head[3] || out.len() + length > limit {
        return None;
    }
    let start = bits.position + 4;
    out.extend_from_slice(bits.data.get(start..start + length)?);
    bits.position = start + length;
    Some(())
}

fn fixed_codes() -> (Code, Code) {
    let mut lengths = [0u8; 288];
    for (symbol, length) in lengths.iter_mut().enumerate() {
        *length = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let literals = Code::new(&lengths).expect("the fixed code is valid");
    let distances = Code::new(&[5u8; 30]).expect("the fixed code is valid");
    (literals, distances)
}

fn dynamic_codes(bits: &mut Bits) -> Option<(Code, Code)> {
    let literal_count = bits.take(5)? as usize + 257;
    let distance_count = bits.take(5)? as usize + 1;
    let length_count = bits.take(4)? as usize + 4;
    if literal_count > 286 || distance_count > 30 {
        return None;
    }

    let mut clen = [0u8; 19];
    for &slot in &CLEN_ORDER[..length_count] {
        clen[slot] = bits.take(3)? as u8;
    }
    let clen = Code::new(&clen)?;

    let mut lengths = [0u8; 286 + 30];
    let total = literal_count + distance_count;
    let mut at = 0;
    while at < total {
        let symbol = bits.symbol(&clen)?;
        let (value, repeat) = match symbol {
            0..=15 => (symbol as u8, 1),
            16 => {
                let previous = *lengths.get(at.checked_sub(1)?)?;
                (previous, 3 + bits.take(2)? as usize)
            }
            17 => (0, 3 + bits.take(3)? as usize),
            _ => (0, 11 + bits.take(7)? as usize),
        };
        if at + repeat > total {
            return None;
        }
        lengths[at..at + repeat].fill(value);
        at += repeat;
    }
    // The end-of-block code must exist.
    if lengths[256] == 0 {
        return None;
    }
    let literals = Code::new(&lengths[..literal_count])?;
    let distances = Code::new(&lengths[literal_count..total])?;
    Some((literals, distances))
}

fn block(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    limit: usize,
    literals: &Code,
    distances: &Code,
) -> Option<()> {
    loop {
        let symbol = bits.symbol(literals)?;
        match symbol {
            0..=255 => {
                if out.len() >= limit {
                    return None;
                }
                out.push(symbol as u8);
            }
            256 => return Some(()),
            _ => {
                let slot = usize::from(symbol) - 257;
                let length = usize::from(*LENGTH_BASE.get(slot)?)
                    + bits.take(u32::from(LENGTH_EXTRA[slot]))? as usize;
                let slot = usize::from(bits.symbol(distances)?);
                let distance = usize::from(*DISTANCE_BASE.get(slot)?)
                    + bits.take(u32::from(DISTANCE_EXTRA[slot]))? as usize;
                if distance > out.len() || out.len() + length > limit {
                    return None;
                }
                // Byte by byte: the copy may overlap what it writes.
                for _ in 0..length {
                    out.push(out[out.len() - distance]);
                }
            }
        }
    }
}
