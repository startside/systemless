//! MacBinary II (1987): one Mac file, both forks and its Finder information, in one stream of bytes: a 128-byte
//! header, the data fork, then the resource fork, each padded to 128 bytes. What the page keeps of a file the
//! application saved (lay it back on the disk at the next start) and what it hands out as a download (any Mac
//! emulator or StuffIt Expander reads it).

use systemless::systems::macintosh::runner::VfsFileSnapshot;

fn crc16_ccitt(bytes: &[u8]) -> u16 {
    // MacBinary II's header CRC: CCITT (XMODEM), polynomial $1021, seed 0.
    let mut crc: u16 = 0;
    for &byte in bytes {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

fn padded(len: usize) -> usize {
    len.div_ceil(128) * 128
}

/// The file as MacBinary II, named `name` (Mac Roman bytes, at most 63).
pub fn encode(file: &VfsFileSnapshot, name: &[u8]) -> Vec<u8> {
    let name = &name[..name.len().min(63)];
    let mut header = [0u8; 128];
    header[1] = name.len() as u8;
    header[2..2 + name.len()].copy_from_slice(name);
    header[65..69].copy_from_slice(&file.file_type.to_be_bytes());
    header[69..73].copy_from_slice(&file.creator.to_be_bytes());
    header[73] = (file.finder_flags >> 8) as u8;
    header[83..87].copy_from_slice(&(file.data_fork.len() as u32).to_be_bytes());
    header[87..91].copy_from_slice(&(file.resource_fork.len() as u32).to_be_bytes());
    header[91..95].copy_from_slice(&file.created_date.to_be_bytes());
    header[95..99].copy_from_slice(&file.modified_date.to_be_bytes());
    header[101] = file.finder_flags as u8;
    header[122] = 129; // written by MacBinary II
    header[123] = 129; // readable by MacBinary II
    let crc = crc16_ccitt(&header[..124]);
    header[124..126].copy_from_slice(&crc.to_be_bytes());

    let mut out = Vec::with_capacity(128 + padded(file.data_fork.len()) + padded(file.resource_fork.len()));
    out.extend_from_slice(&header);
    out.extend_from_slice(&file.data_fork);
    out.resize(128 + padded(file.data_fork.len()), 0);
    out.extend_from_slice(&file.resource_fork);
    let end = out.len() - file.resource_fork.len() + padded(file.resource_fork.len());
    out.resize(end, 0);
    out
}

/// A MacBinary (I or II) stream back to a file at `path`; None when it isn't one.
pub fn decode(bytes: &[u8], path: &str) -> Option<VfsFileSnapshot> {
    if bytes.len() < 128 || bytes[0] != 0 || bytes[74] != 0 || bytes[1] == 0 || bytes[1] > 63 {
        return None;
    }
    let be32 = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    let data_len = be32(83) as usize;
    let rsrc_len = be32(87) as usize;
    let data_start = 128;
    let rsrc_start = data_start + padded(data_len);
    if rsrc_start + rsrc_len > bytes.len() || data_start + data_len > bytes.len() {
        return None;
    }
    Some(VfsFileSnapshot {
        path: path.to_string(),
        data_fork: bytes[data_start..data_start + data_len].to_vec(),
        resource_fork: bytes[rsrc_start..rsrc_start + rsrc_len].to_vec(),
        file_type: be32(65),
        creator: be32(69),
        finder_flags: ((bytes[73] as u16) << 8) | bytes[101] as u16,
        created_date: be32(91),
        modified_date: be32(95),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_both_forks_and_finder_info() {
        let file = VfsFileSnapshot {
            path: "Paint/Test".into(),
            data_fork: (0..300u32).map(|i| i as u8).collect(),
            resource_fork: vec![7; 5],
            file_type: u32::from_be_bytes(*b"PNTG"),
            creator: u32::from_be_bytes(*b"MPNT"),
            finder_flags: 0x0100,
            created_date: 3_850_000_000,
            modified_date: 3_850_000_123,
        };
        let bin = encode(&file, b"Test");
        assert_eq!(bin.len(), 128 + 384 + 128);
        assert_eq!(crc16_ccitt(&bin[..124]), u16::from_be_bytes([bin[124], bin[125]]));
        assert_eq!(decode(&bin, "Paint/Test"), Some(file));
    }

    #[test]
    fn crc_matches_the_xmodem_check_value() {
        assert_eq!(crc16_ccitt(b"123456789"), 0x31C3);
    }
}
