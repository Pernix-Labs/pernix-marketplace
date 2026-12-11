//! Pairing QR matrix (listen-addresses C10, DR1): a thin wrapper over `qrcodegen`.

use qrcodegen::{QrCode, QrCodeEcc};

/// Rows top to bottom, `'1'` = dark, no quiet zone. `None` if the text does not fit.
pub fn encode(text: &str) -> Option<Vec<Box<str>>> {
    // The crate picks the smallest version and raises ECC while it still fits.
    let q = QrCode::encode_text(text, QrCodeEcc::Low).ok()?;
    let n = q.size();
    Some(
        (0..n)
            .map(|y| {
                (0..n)
                    .map(|x| if q.get_module(x, y) { '1' } else { '0' })
                    .collect::<String>()
                    .into_boxed_str()
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::encode;

    /// The longest pairing URL (IPv6, port 65535, 64 hex token) fits and is square.
    #[test]
    fn longest_pairing_url() {
        let url = format!(
            "http://[{}]:65535/open#t={}",
            "ffff:ffff:ffff:ffff:ffff:ffff:ffff:fffe",
            "a".repeat(64)
        );
        assert_eq!(url.len(), 126);
        let rows = encode(&url).expect("fits");
        let n = rows.len();
        assert!(
            n >= 21 && (n - 17).is_multiple_of(4),
            "{n} rows is no QR version"
        );
        assert!(rows.iter().all(|r| r.len() == n), "not square");
        assert!(
            rows.iter()
                .all(|r| r.bytes().all(|b| b == b'0' || b == b'1'))
        );
        // Finder pattern: top-left 7 modules dark.
        assert_eq!(&rows[0][..7], "1111111");
    }
}
