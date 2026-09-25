//! Streaming redaction of secret values in process output.
//!
//! Output arrives in arbitrary chunks, so a secret can be split across two reads. The
//! masker only holds back bytes when they could be the start of a secret, so normal
//! output (progress bars, prompts without a newline) is never delayed.

/// Values shorter than this are not masked: they would garble ordinary output
/// ("true", ports, short ids) without protecting anything meaningful.
pub const MIN_MASK_LEN: usize = 6;

pub struct Masker {
    /// (secret bytes, replacement), longest secret first.
    rules: Vec<(Vec<u8>, Vec<u8>)>,
    carry: Vec<u8>,
}

impl Masker {
    pub fn new<'a>(secrets: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut rules: Vec<(Vec<u8>, Vec<u8>)> = secrets
            .into_iter()
            .filter(|(_, value)| value.len() >= MIN_MASK_LEN)
            .map(|(name, value)| (value.as_bytes().to_vec(), format!("[wallenv:{name}]").into_bytes()))
            .collect();
        rules.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        rules.dedup_by(|a, b| a.0 == b.0);
        Self { rules, carry: Vec::new() }
    }

    /// Masks a chunk; may keep a few trailing bytes until the next call.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<u8> {
        let mut buf = std::mem::take(&mut self.carry);
        buf.extend_from_slice(chunk);
        let mut out = Vec::with_capacity(buf.len());
        let mut i = 0;
        'scan: while i < buf.len() {
            let rest = &buf[i..];
            for (secret, replacement) in &self.rules {
                if rest.starts_with(secret) {
                    out.extend_from_slice(replacement);
                    i += secret.len();
                    continue 'scan;
                }
            }
            if self.rules.iter().any(|(secret, _)| rest.len() < secret.len() && secret.starts_with(rest)) {
                self.carry = rest.to_vec();
                break;
            }
            out.push(buf[i]);
            i += 1;
        }
        out
    }

    /// Flushes whatever was held back (it turned out not to be a secret).
    pub fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.carry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Masker, chunks: &[&str]) -> String {
        let mut out = Vec::new();
        for c in chunks {
            out.extend(m.push(c.as_bytes()));
        }
        out.extend(m.finish());
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn masks_whole_values() {
        let mut m = Masker::new([("KEY", "sk-abcdef123")]);
        assert_eq!(run(&mut m, &["token=sk-abcdef123 ok\n"]), "token=[wallenv:KEY] ok\n");
    }

    #[test]
    fn masks_values_split_across_chunks() {
        let mut m = Masker::new([("KEY", "sk-abcdef123")]);
        assert_eq!(run(&mut m, &["a sk-ab", "cdef", "123 b"]), "a [wallenv:KEY] b");
    }

    #[test]
    fn does_not_hold_unrelated_output() {
        let mut m = Masker::new([("KEY", "sk-abcdef123")]);
        assert_eq!(String::from_utf8(m.push(b"Loading... 45%")).unwrap(), "Loading... 45%");
    }

    #[test]
    fn false_prefix_is_released() {
        let mut m = Masker::new([("KEY", "sk-abcdef123")]);
        assert_eq!(run(&mut m, &["x sk-ab", "zz"]), "x sk-abzz");
        assert_eq!(run(&mut m, &["end sk-a"]), "end sk-a");
    }

    #[test]
    fn short_values_are_ignored_and_longest_wins() {
        let mut m = Masker::new([("PORT", "3000"), ("A", "secret"), ("B", "secret-long")]);
        assert_eq!(run(&mut m, &["3000 secret secret-long"]), "3000 [wallenv:A] [wallenv:B]");
    }
}
