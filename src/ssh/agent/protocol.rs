//! The ssh-agent wire format: message numbers and length-prefixed strings.

pub(super) const SSH_AGENT_FAILURE: u8 = 5;
pub(super) const SSH_AGENT_SUCCESS: u8 = 6;
pub(super) const SSH_AGENTC_REQUEST_IDENTITIES: u8 = 11;
pub(super) const SSH_AGENT_IDENTITIES_ANSWER: u8 = 12;
pub(super) const SSH_AGENTC_SIGN_REQUEST: u8 = 13;
pub(super) const SSH_AGENT_SIGN_RESPONSE: u8 = 14;
pub(super) const SSH_AGENTC_EXTENSION: u8 = 27;

pub(super) struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> Reader<'a> {
    pub(super) fn new(b: &'a [u8]) -> Self {
        Reader { b, p: 0 }
    }
    pub(super) fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.p)?;
        self.p += 1;
        Some(v)
    }
    pub(super) fn u32(&mut self) -> Option<u32> {
        let s = self.b.get(self.p..self.p + 4)?;
        self.p += 4;
        Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    /// Everything has been read.
    pub(super) fn is_empty(&self) -> bool {
        self.p >= self.b.len()
    }
    pub(super) fn string(&mut self) -> Option<Vec<u8>> {
        let n = self.u32()? as usize;
        // checked: on a 32-bit target a hostile length could wrap the end index around
        let end = self.p.checked_add(n)?;
        let s = self.b.get(self.p..end)?.to_vec();
        self.p = end;
        Some(s)
    }
}

pub(super) fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u32).to_be_bytes());
    out.extend_from_slice(s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_length_prefix_longer_than_the_message_is_refused() {
        assert_eq!(Reader::new(&[0xff, 0xff, 0xff, 0xff, 1, 2]).string(), None);
        assert_eq!(Reader::new(&[0, 0, 0, 3, 1, 2]).string(), None);
        assert_eq!(Reader::new(&[0, 0, 0, 2, 1, 2]).string(), Some(vec![1, 2]));
    }

    proptest! {
        #[test]
        fn the_reader_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..64), ops in prop::collection::vec(0u8..3, 0..16)) {
            let mut r = Reader::new(&bytes);
            for op in ops {
                match op {
                    0 => { r.u8(); }
                    1 => { r.u32(); }
                    _ => { r.string(); }
                }
            }
        }

        #[test]
        fn strings_roundtrip(a in prop::collection::vec(any::<u8>(), 0..300), b in prop::collection::vec(any::<u8>(), 0..300)) {
            let mut out = Vec::new();
            put_string(&mut out, &a);
            put_string(&mut out, &b);
            let mut r = Reader::new(&out);
            prop_assert_eq!(r.string(), Some(a));
            prop_assert_eq!(r.string(), Some(b));
            prop_assert_eq!(r.u8(), None);
        }
    }
}
