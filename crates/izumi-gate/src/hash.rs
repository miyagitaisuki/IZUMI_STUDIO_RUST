use sha2::{Digest, Sha256};

pub fn strip_bom(input: &str) -> &str {
    input.strip_prefix('\u{FEFF}').unwrap_or(input)
}

pub fn normalize_lf(input: &str) -> String {
    strip_bom(input).replace("\r\n", "\n")
}

pub fn sha256_normalized(input: &str) -> String {
    let normalized = normalize_lf(input);
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_and_crlf_produce_identical_sha256() {
        let lf = "line1\nline2\n";
        let crlf_with_bom = "\u{FEFF}line1\r\nline2\r\n";
        assert_eq!(sha256_normalized(lf), sha256_normalized(crlf_with_bom));
    }
}
