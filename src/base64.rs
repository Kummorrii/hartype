//! A small base64 decoder. Browsers use base64 to store some bodies as text.

/// Turns base64 text back into bytes, or returns `None` if it isn't valid.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let text: String = text.split_ascii_whitespace().collect();
    let text = text.trim_end_matches('=');
    if text.len() % 4 == 1 {
        return None;
    }

    // Each character holds 6 bits and each byte needs 8, so we collect bits
    // in `buffer` and take a byte out whenever there are enough.
    let mut bytes = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for character in text.bytes() {
        buffer = (buffer << 6) | u32::from(six_bits(character)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

fn six_bits(character: u8) -> Option<u8> {
    match character {
        b'A'..=b'Z' => Some(character - b'A'),
        b'a'..=b'z' => Some(character - b'a' + 26),
        b'0'..=b'9' => Some(character - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_every_padding_length() {
        assert_eq!(decode("Zm9v"), Some(b"foo".to_vec()));
        assert_eq!(decode("Zm8="), Some(b"fo".to_vec()));
        assert_eq!(decode("Zg=="), Some(b"f".to_vec()));
        assert_eq!(decode(""), Some(Vec::new()));
    }

    #[test]
    fn decodes_symbols_and_ignores_line_breaks() {
        assert_eq!(decode("+/\r\n8="), Some(vec![0xfb, 0xff]));
    }

    #[test]
    fn rejects_text_that_is_not_base64() {
        assert_eq!(decode("Zm9v!"), None);
        assert_eq!(decode("Z"), None);
        assert_eq!(decode("Zg==Zg=="), None);
    }
}
