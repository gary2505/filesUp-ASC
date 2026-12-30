use std::{fs, io, path::Path};

pub(super) fn read(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    decode(&bytes)
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<String> {
    let (data, big_endian) = if let Some(data) = bytes.strip_prefix(&[0xff, 0xfe]) {
        (data, false)
    } else if let Some(data) = bytes.strip_prefix(&[0xfe, 0xff]) {
        (data, true)
    } else if bytes.starts_with(&[b'<', 0]) {
        (bytes, false)
    } else if bytes.starts_with(&[0, b'<']) {
        (bytes, true)
    } else {
        let data = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        return std::str::from_utf8(data)
            .map(str::to_owned)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error));
    };
    let units: Vec<_> = data
        .chunks_exact(2)
        .map(|pair| {
            let pair = [pair[0], pair[1]];
            if big_endian {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        })
        .collect();
    String::from_utf16(&units).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}
