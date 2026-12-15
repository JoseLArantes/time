use std::path::Path;

use super::{ps_single_quote, render_windows_startup_cmd, utf16_le_base64};

#[test]
fn windows_startup_cmd_hides_the_daemon_and_quotes_paths() {
    let cmd = render_windows_startup_cmd(
        Path::new(r"C:\Program Files\Time\time.exe"),
        Path::new(r"C:\Users\Ada's PC\AppData\Local\time"),
    );
    assert!(cmd.starts_with("@echo off\r\n"));
    assert!(cmd.contains("powershell.exe -NoProfile -WindowStyle Hidden -EncodedCommand "));
    let encoded = cmd
        .lines()
        .nth(1)
        .and_then(|line| line.rsplit(' ').next())
        .expect("encoded command");
    let script = decode_utf16_le_base64(encoded.trim());
    assert!(script.contains(r"'C:\Program Files\Time\time.exe'"));
    assert!(script.contains(r"'C:\Users\Ada''s PC\AppData\Local\time'"));
    assert!(script.contains("'--data-dir'"));
    assert!(script.contains("'daemon'"));
    assert!(script.contains("-WindowStyle Hidden"));
}

#[test]
fn helper_quoting_and_base64_cover_padding_paths() {
    assert_eq!(ps_single_quote("plain"), "'plain'");
    assert_eq!(ps_single_quote("Ada's"), "'Ada''s'");
    assert_eq!(ps_single_quote("''"), "''''''");

    assert_eq!(utf16_le_base64("A"), "QQA=");
    assert_eq!(utf16_le_base64("AB"), "QQBCAA==");
    assert_eq!(utf16_le_base64("ABC"), "QQBCAEMA");
    assert_eq!(utf16_le_base64(""), "");
}

fn decode_utf16_le_base64(value: &str) -> String {
    fn val(byte: u8) -> u8 {
        match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    }
    let bytes: Vec<u8> = value.bytes().filter(|byte| *byte != b'=').collect();
    let mut raw = Vec::new();
    let mut index = 0;
    while index + 4 <= bytes.len() {
        let n = ((val(bytes[index]) as u32) << 18)
            | ((val(bytes[index + 1]) as u32) << 12)
            | ((val(bytes[index + 2]) as u32) << 6)
            | val(bytes[index + 3]) as u32;
        raw.push((n >> 16) as u8);
        raw.push((n >> 8) as u8);
        raw.push(n as u8);
        index += 4;
    }
    if bytes.len() - index == 2 {
        let n = ((val(bytes[index]) as u32) << 18) | ((val(bytes[index + 1]) as u32) << 12);
        raw.push((n >> 16) as u8);
    } else if bytes.len() - index == 3 {
        let n = ((val(bytes[index]) as u32) << 18)
            | ((val(bytes[index + 1]) as u32) << 12)
            | ((val(bytes[index + 2]) as u32) << 6);
        raw.push((n >> 16) as u8);
        raw.push((n >> 8) as u8);
    }
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(&units).expect("utf16 script")
}
