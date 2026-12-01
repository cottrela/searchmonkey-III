use std::fs::File;
use std::io::Read;
use std::path::Path;

const SAMPLE_BYTES: u64 = 64 * 1024;

pub(super) fn looks_like_windows_1250(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut sample = Vec::new();
    if file.take(SAMPLE_BYTES).read_to_end(&mut sample).is_err() {
        return false;
    }
    detect_windows_1250(&sample)
}

fn detect_windows_1250(sample: &[u8]) -> bool {
    if encoding_rs::Encoding::for_bom(sample).is_some()
        || sample
            .iter()
            .any(|&byte| byte < b' ' && !matches!(byte, b'\n' | b'\r' | b'\t'))
    {
        return false;
    }

    // An incomplete UTF-8 character at the sample boundary is inconclusive.
    if !matches!(std::str::from_utf8(sample), Err(error) if error.error_len().is_some()) {
        return false;
    }

    // Require a letter on a byte undefined in Windows-1252 and independent
    // evidence from a Central European accented letter next to an ASCII letter.
    let adjacent_to_letter = |index: usize| {
        index
            .checked_sub(1)
            .is_some_and(|previous| sample[previous].is_ascii_alphabetic())
            || sample.get(index + 1).is_some_and(u8::is_ascii_alphabetic)
    };
    let mut distinctive = false;
    let mut supporting = false;
    for (index, byte) in sample.iter().copied().enumerate() {
        match byte {
            0x8d | 0x8f | 0x9d if adjacent_to_letter(index) => distinctive = true,
            0xa3 | 0xb3 | 0xbc | 0xbe | 0xc8 | 0xcf | 0xd8 | 0xe8 | 0xef | 0xf8
                if adjacent_to_letter(index) =>
            {
                supporting = true
            }
            _ => {}
        }
    }
    distinctive && supporting
}

#[cfg(test)]
mod tests {
    use super::detect_windows_1250;

    #[test]
    fn requires_evidence_for_windows_1250() {
        assert!(detect_windows_1250(
            b"Probl\xe9my naj\xe8astej\x9aie ur\xe8i\x9d k\xf3dovanie"
        ));
        assert!(!detect_windows_1250(
            "Problémy najčastejšie určiť kódovanie".as_bytes()
        ));
        assert!(!detect_windows_1250(b"caf\xe9"));
        assert!(!detect_windows_1250(b"caf\xc3"));
        assert!(!detect_windows_1250(b"\0ur\xe8i\x9d"));
        assert!(!detect_windows_1250(b"\xff\xfeur\xe8i\x9d"));
    }
}
