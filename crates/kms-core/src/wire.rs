//! Bounds-checked little-endian reading, and the UTF-16 text KMS embeds.

use uuid::Uuid;

use crate::error::{Error, Result};

/// KMS stores text in 64 UTF-16 units, one of which is the terminator.
const MAX_TEXT_UNITS: usize = 63;

/// Reads fields in order from a structure named `what` in error messages.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    what: &'static str,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(what: &'static str, data: &'a [u8]) -> Self {
        Self {
            data,
            offset: 0,
            what,
        }
    }

    pub(crate) fn bytes(&mut self, length: usize) -> Result<&'a [u8]> {
        let end = self.offset.saturating_add(length);
        let bytes = self.data.get(self.offset..end).ok_or(Error::Truncated {
            what: self.what,
            needed: end,
            available: self.data.len(),
        })?;

        self.offset = end;
        Ok(bytes)
    }

    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut array = [0; N];
        array.copy_from_slice(self.bytes(N)?);
        Ok(array)
    }

    pub(crate) fn u16(&mut self) -> Result<u16> {
        self.array().map(u16::from_le_bytes)
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub(crate) fn u64(&mut self) -> Result<u64> {
        self.array().map(u64::from_le_bytes)
    }

    pub(crate) fn uuid(&mut self) -> Result<Uuid> {
        self.array().map(Uuid::from_bytes_le)
    }

    /// Everything not yet read.
    pub(crate) fn rest(&mut self) -> &'a [u8] {
        let rest = &self.data[self.offset..];
        self.offset = self.data.len();
        rest
    }

    /// Checks that the whole structure was consumed.
    pub(crate) fn finish(self) -> Result<()> {
        if self.offset == self.data.len() {
            return Ok(());
        }

        Err(Error::InvalidLength {
            what: self.what,
            expected: self.offset,
            actual: self.data.len(),
        })
    }
}

/// Encodes `text` as UTF-16LE with its terminator.
pub(crate) fn encode_text(field: &'static str, text: &str) -> Result<Vec<u8>> {
    let units: Vec<u16> = text.encode_utf16().collect();

    if units.contains(&0) {
        return Err(Error::InvalidValue {
            field,
            detail: "NUL characters are not allowed".to_owned(),
        });
    }

    if units.is_empty() || units.len() > MAX_TEXT_UNITS {
        return Err(Error::InvalidValue {
            field,
            detail: format!("must be 1 to {MAX_TEXT_UNITS} UTF-16 units long"),
        });
    }

    Ok(units
        .into_iter()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect())
}

/// Decodes UTF-16LE up to its terminator, ignoring whatever follows.
pub(crate) fn decode_text(field: &'static str, bytes: &[u8]) -> Result<String> {
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();

    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .ok_or_else(|| Error::InvalidValue {
            field,
            detail: "missing UTF-16 terminator".to_owned(),
        })?;

    String::from_utf16(&units[..end]).map_err(|_| Error::InvalidValue {
        field,
        detail: "invalid UTF-16".to_owned(),
    })
}

/// The length of `data` as a wire field.
///
/// Lengths past `u32` saturate, and RPC framing then refuses the message.
pub(crate) fn length_field(data: &[u8]) -> [u8; 4] {
    u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes()
}
