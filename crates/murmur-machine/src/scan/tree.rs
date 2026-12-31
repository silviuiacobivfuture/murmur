//! The tree of what was found. It holds the largest things only, so that a disk with
//! millions of files needs little memory.

use murmur_proto::{MAX_LEVELS, MAX_PARTS, Part};

/// Parts that one folder keeps.
pub(super) const WIDEST: usize = 200;

/// Drops what is smaller than `least`, and returns how many parts are left.
pub(super) fn prune(part: &mut Part, least: u64) -> usize {
    part.parts.retain(|part| part.size >= least);
    part.parts.shrink_to_fit();
    let inner = part.parts.iter_mut().map(|part| prune(part, least));
    1 + inner.sum::<usize>()
}

/// Keeps the largest, in order. Returns how many went, with what was in them.
pub(super) fn narrow(parts: &mut Vec<Part>, widest: usize) -> usize {
    parts.sort_by(|one, other| (other.size, &one.name).cmp(&(one.size, &other.name)));
    let gone = parts.drain(widest.min(parts.len())..);
    gone.map(|part| count(&part)).sum()
}

fn count(part: &Part) -> usize {
    1 + part.parts.iter().map(count).sum::<usize>()
}

/// The part below `root` that these names lead to.
pub(super) fn at<'a>(root: &'a Part, under: &[String]) -> Option<&'a Part> {
    under.iter().try_fold(root, |part, name| {
        part.parts.iter().find(|inner| inner.name == *name)
    })
}

/// A copy with some levels and the largest parts of them all.
pub(super) fn cut(part: &Part, levels: u8) -> Part {
    let levels = levels.clamp(1, MAX_LEVELS);
    let mut sizes = Vec::new();
    collect(part, levels, &mut sizes);
    sizes.sort_unstable_by(|one, other| other.cmp(one));
    let least = sizes.get(MAX_PARTS - 1).copied().unwrap_or(0);
    let mut left = MAX_PARTS;
    copy(part, levels, least, &mut left)
}

fn collect(part: &Part, levels: u8, sizes: &mut Vec<u64>) {
    if levels == 0 {
        return;
    }
    for inner in &part.parts {
        sizes.push(inner.size);
        collect(inner, levels - 1, sizes);
    }
}

fn copy(part: &Part, levels: u8, least: u64, left: &mut usize) -> Part {
    let mut parts = Vec::new();
    if levels > 0 {
        for inner in &part.parts {
            // Many can be exactly as large as the least.
            if inner.size < least || *left == 0 {
                break;
            }
            *left -= 1;
            parts.push(copy(inner, levels - 1, least, left));
        }
    }
    Part {
        name: part.name.clone(),
        size: part.size,
        files: part.files,
        is_file: part.is_file,
        kind: part.kind,
        unreadable: part.unreadable,
        more: part.parts.len() > parts.len(),
        parts,
    }
}
