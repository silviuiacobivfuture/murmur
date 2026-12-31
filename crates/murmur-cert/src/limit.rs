//! Reading the limit of an authority that another machine made. Phones enforce it,
//! but only this machine can tell the Human's own names from others.

use crate::{authority::NO_NAME, check::Refused};

/// What a limit can hold, as DER tags.
const SEQUENCE: u8 = 0x30;
const PERMITTED: u8 = 0xa0;
const DNS: u8 = 0x82;
const ADDRESS: u8 = 0x87;

/// Fails unless the limit allows only single addresses, and full names in the same
/// network as `own`. `limit` is the content of the extension.
pub(crate) fn is_narrow(limit: &[u8], own: Option<&str>) -> Result<(), Refused> {
    let (permitted, rest) = take(limit, PERMITTED).ok_or("its limit cannot be read")?;
    if !rest.is_empty() {
        return Err("its limit has more than what it allows");
    }
    let (mut addresses, mut names, mut left) = (0, 0, permitted);
    while !left.is_empty() {
        let (subtree, rest) = take(left, SEQUENCE).ok_or("its limit cannot be read")?;
        left = rest;
        if let Some((address, b"")) = take(subtree, ADDRESS) {
            // The address and then its mask.
            let is_single = |mask: &[u8]| mask.iter().all(|byte| *byte == 0xff);
            if !matches!(address.len(), 8 | 32) || !is_single(&address[address.len() / 2..]) {
                return Err("it counts for a range of addresses");
            }
            addresses += 1;
        } else if let Some((name, b"")) = take(subtree, DNS) {
            let name = std::str::from_utf8(name).map_err(|_| "its limit cannot be read")?;
            if name != NO_NAME && !own.is_some_and(|own| is_near(name, own)) {
                return Err("it counts for a name outside this network");
            }
            names += 1;
        } else {
            return Err("its limit has something else than addresses and names");
        }
    }
    // Whatever is not mentioned would be allowed.
    match addresses > 0 && names > 0 {
        true => Ok(()),
        false => Err("its limit leaves out addresses or names"),
    }
}

/// Whether both end with the same two parts, such as `ts.net`, and have more before.
pub fn is_near(name: &str, own: &str) -> bool {
    fn parts(name: &str) -> Vec<String> {
        name.rsplit('.').map(str::to_ascii_lowercase).collect()
    }
    let (name, own) = (parts(name), parts(own));
    let is_full = name.len() > 2 && name.iter().all(|part| !part.is_empty());
    is_full && own.len() > 2 && name[..2] == own[..2]
}

/// The content of the first element, if it has this tag, and what follows it.
fn take(der: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (&found, rest) = der.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (length, rest) = match first {
        0..=0x7f => (usize::from(first), rest),
        0x81 | 0x82 => {
            let (bytes, rest) = rest.split_at_checked(usize::from(first & 0x7f))?;
            let length = bytes
                .iter()
                .fold(0, |sum, byte| sum << 8 | usize::from(*byte));
            (length, rest)
        }
        _ => return None,
    };
    (found == tag).then(|| rest.split_at_checked(length))?
}
