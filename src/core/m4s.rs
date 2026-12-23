use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use tempfile::NamedTempFile;

/// Find the byte offset where actual MP4/M4S data begins.
/// Bilibili VIP M4S files sometimes have garbage padding before the ftyp/styp atom.
pub fn find_atom_offset(path: &Path) -> io::Result<usize> {
    let mut f = fs::File::open(path)?;
    let mut header = [0u8; 1024];
    let bytes_read = f.read(&mut header)?;
    let header = &header[..bytes_read];

    for marker in &[b"ftyp", b"styp"] {
        if let Some(idx) = header.windows(4).position(|w| w == marker.as_slice()) {
            if idx >= 4 {
                return Ok(idx - 4);
            }
            return Ok(idx);
        }
    }

    Ok(0)
}

/// Fix an M4S file by stripping garbage header bytes.
/// Returns the path to a temp file with the fixed data, or None if no fix was needed.
pub fn fix_m4s_to_tempfile(path: &Path) -> io::Result<Option<NamedTempFile>> {
    let offset = find_atom_offset(path)?;
    if offset == 0 {
        return Ok(None);
    }

    // Not through the memory: it can be some gigabytes.
    let mut file = fs::File::open(path)?;
    file.seek(io::SeekFrom::Start(offset as u64))?;
    let mut tmp = NamedTempFile::new()?;
    io::copy(&mut file, &mut tmp)?;
    tmp.flush()?;
    Ok(Some(tmp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_find_atom_offset_no_padding() {
        let mut f = NamedTempFile::new().unwrap();
        // Valid MP4: 4-byte size + "ftyp"
        f.write_all(&[0x00, 0x00, 0x00, 0x1C]).unwrap();
        f.write_all(b"ftyp").unwrap();
        f.write_all(&[0u8; 20]).unwrap();
        f.flush().unwrap();

        let offset = find_atom_offset(f.path()).unwrap();
        assert_eq!(offset, 0);
    }

    #[test]
    fn test_find_atom_offset_with_padding() {
        let mut f = NamedTempFile::new().unwrap();
        // 16 bytes of garbage, then size + "ftyp"
        f.write_all(&[0xFFu8; 16]).unwrap();
        f.write_all(&[0x00, 0x00, 0x00, 0x1C]).unwrap();
        f.write_all(b"ftyp").unwrap();
        f.write_all(&[0u8; 20]).unwrap();
        f.flush().unwrap();

        let offset = find_atom_offset(f.path()).unwrap();
        assert_eq!(offset, 16);
    }

    #[test]
    fn test_fix_m4s_no_fix_needed() {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(&[0x00, 0x00, 0x00, 0x1C]).unwrap();
        f.write_all(b"ftyp").unwrap();
        f.write_all(&[0u8; 20]).unwrap();
        f.flush().unwrap();

        let result = fix_m4s_to_tempfile(f.path()).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_fix_m4s_strips_padding() {
        let mut f = NamedTempFile::new().unwrap();
        let garbage = [0xFFu8; 16];
        let real_data = [0x00, 0x00, 0x00, 0x1C, b'f', b't', b'y', b'p', 0, 0, 0, 0];
        f.write_all(&garbage).unwrap();
        f.write_all(&real_data).unwrap();
        f.flush().unwrap();

        let result = fix_m4s_to_tempfile(f.path()).unwrap();
        assert!(result.is_some());

        let fixed = fs::read(result.unwrap().path()).unwrap();
        assert_eq!(fixed, real_data);
    }
}
