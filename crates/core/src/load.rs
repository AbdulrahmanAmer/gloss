//! Reading and writing files in whatever encoding they arrive in. Nothing here can fail on content:
//! any byte sequence decodes to some text.
use std::io;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// Not valid UTF-8: read as Windows-1252. Saved back as UTF-8.
    Windows1252,
}

impl Encoding {
    pub fn label(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 with BOM",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
            Encoding::Windows1252 => "Windows-1252",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    /// Line ends are always "\n" here.
    pub text: String,
    pub encoding: Encoding,
    /// The file used "\r\n"; saving puts them back.
    pub crlf: bool,
}

const HIGH: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C,
    0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

fn cp1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => char::from_u32(HIGH[(b - 0x80) as usize] as u32).unwrap_or('\u{FFFD}'),
            _ => b as char,
        })
        .collect()
}

fn utf16(bytes: &[u8], little: bool) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| if little { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
    String::from_utf16_lossy(&units)
}

pub fn decode(bytes: &[u8]) -> Loaded {
    let (text, encoding) = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        match std::str::from_utf8(rest) {
            Ok(s) => (s.to_owned(), Encoding::Utf8Bom),
            Err(_) => (cp1252(rest), Encoding::Windows1252),
        }
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (utf16(rest, true), Encoding::Utf16Le)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (utf16(rest, false), Encoding::Utf16Be)
    } else {
        match std::str::from_utf8(bytes) {
            Ok(s) => (s.to_owned(), Encoding::Utf8),
            Err(_) => (cp1252(bytes), Encoding::Windows1252),
        }
    };
    let crlf = text.contains("\r\n");
    let mut text = if crlf { text.replace("\r\n", "\n") } else { text };
    if text.contains('\0') {
        text = text.replace('\0', "\u{FFFD}");
    }
    Loaded { text, encoding, crlf }
}

pub fn encode(text: &str, encoding: Encoding, crlf: bool) -> Vec<u8> {
    let text = if crlf { text.replace('\n', "\r\n") } else { text.to_owned() };
    let wide = |little: bool| {
        let mut out = if little { vec![0xFF, 0xFE] } else { vec![0xFE, 0xFF] };
        for u in text.encode_utf16() {
            out.extend(if little { u.to_le_bytes() } else { u.to_be_bytes() });
        }
        out
    };
    match encoding {
        Encoding::Utf8 | Encoding::Windows1252 => text.clone().into_bytes(),
        Encoding::Utf8Bom => [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
        Encoding::Utf16Le => wide(true),
        Encoding::Utf16Be => wide(false),
    }
}

pub fn read(path: &Path) -> io::Result<Loaded> {
    Ok(decode(&std::fs::read(path)?))
}

/// Writes through a temporary file beside the target, so a failed save never leaves half a file.
pub fn write(path: &Path, text: &str, encoding: Encoding, crlf: bool) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".gloss-tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, encode(text, encoding, crlf))?;
    std::fs::rename(&tmp, path).or_else(|_| {
        let r = std::fs::copy(&tmp, path).map(|_| ());
        let _ = std::fs::remove_file(&tmp);
        r
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_utf8_and_bom_and_crlf_round_trip() {
        let l = decode(b"a\r\nb\r\n");
        assert_eq!((l.text.as_str(), l.encoding, l.crlf), ("a\nb\n", Encoding::Utf8, true));
        assert_eq!(encode(&l.text, l.encoding, l.crlf), b"a\r\nb\r\n");
        let l = decode(&[0xEF, 0xBB, 0xBF, b'h', b'i']);
        assert_eq!((l.text.as_str(), l.encoding), ("hi", Encoding::Utf8Bom));
        assert_eq!(encode("hi", Encoding::Utf8Bom, false), [0xEF, 0xBB, 0xBF, b'h', b'i']);
    }

    #[test]
    fn utf16_with_a_bom_is_read_in_both_byte_orders() {
        let le = [0xFF, 0xFE, b'#', 0, b' ', 0, 0x33, 0x06];
        let l = decode(&le);
        assert_eq!((l.text.as_str(), l.encoding), ("# \u{633}", Encoding::Utf16Le));
        assert_eq!(encode(&l.text, l.encoding, false), le);
        let be = [0xFE, 0xFF, 0, b'#', 0x06, 0x33];
        assert_eq!(decode(&be).text, "#\u{633}");
        assert_eq!(decode(&[0xFF, 0xFE, b'a']).text, "", "an odd trailing byte is dropped, not a panic");
    }

    #[test]
    fn bytes_that_are_not_utf8_are_read_as_windows_1252() {
        let l = decode(&[b'c', b'a', b'f', 0xE9, b' ', 0x93, b'x', 0x94, b' ', 0x80]);
        assert_eq!(l.encoding, Encoding::Windows1252);
        assert_eq!(l.text, "caf\u{e9} \u{201c}x\u{201d} \u{20ac}");
        assert_eq!(decode(&[0, 0xFF, 0x81]).text.chars().count(), 3, "any bytes give text");
    }

    #[test]
    fn write_then_read_gives_the_same_text_on_a_path_with_spaces_and_arabic() {
        let dir = std::env::temp_dir().join("gloss test \u{645}\u{644}\u{641}");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("\u{642}\u{631}\u{627}\u{621}\u{629} one.md");
        write(&p, "# hi\n\u{645}\u{631}\u{62d}\u{628}\u{627}\n", Encoding::Utf8, true).unwrap();
        let l = read(&p).unwrap();
        assert_eq!((l.text.as_str(), l.crlf), ("# hi\n\u{645}\u{631}\u{62d}\u{628}\u{627}\n", true));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
