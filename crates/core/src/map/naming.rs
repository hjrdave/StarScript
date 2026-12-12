//! Naming and counting: the numbered and counted names the Map hands out, and their indexes.

use std::collections::{BTreeMap, HashMap};

use super::Map;
use crate::node::Node;

impl Map {
    /// The next free number for names that read `<prefix> 001`, `<prefix> 002`: one above the
    /// highest in the Map now, or 1. Groups and Objects are counted together, so a number is not
    /// reused while the Map holds it.
    pub fn next_number(&self, prefix: &str) -> u32 {
        self.numbers
            .get(prefix)
            .and_then(|numbers| numbers.last_key_value())
            .map_or(1, |(&highest, _)| highest + 1)
    }

    /// The next free count for names that read `<name>-1`, `<name>-2`, such as the Stamps and
    /// Groups named after an Asset: one above the highest count of `name` among the nodes of
    /// kind `counted` in the Map now, or 1. Groups and Objects count apart, so a Group and a
    /// Stamp can both be "Pine Tree-1".
    pub fn next_count(&self, name: &str, counted: Counted) -> u32 {
        self.counts[counted as usize]
            .get(name)
            .and_then(|numbers| numbers.last_key_value())
            .map_or(1, |(&highest, _)| highest + 1)
    }

    /// `<prefix> NNN` with the next free number, such as "Stamp 004".
    pub fn next_name(&self, prefix: &str) -> String {
        numbered_name(prefix, self.next_number(prefix))
    }

    /// Moves a node of kind `counted` in the number and count indexes from name `was` to
    /// name `now`.
    pub(crate) fn renumber(&mut self, counted: Counted, was: Option<&str>, now: Option<&str>) {
        if let Some((prefix, number)) = was.and_then(split_number) {
            unindex(&mut self.numbers, prefix, number);
        }
        if let Some((name, number)) = was.and_then(split_count) {
            unindex(&mut self.counts[counted as usize], name, number);
        }
        if let Some((prefix, number)) = now.and_then(split_number) {
            index(&mut self.numbers, prefix, number);
        }
        if let Some((name, number)) = now.and_then(split_count) {
            index(&mut self.counts[counted as usize], name, number);
        }
    }
}

/// Which nodes [`Map::next_count`] counts: Groups and Objects keep separate counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Counted {
    /// Groups.
    Groups = 0,
    /// Objects.
    Objects = 1,
}

impl Counted {
    /// The kind `node` is counted with.
    pub(crate) fn of(node: &Node) -> Self {
        if node.is_group() {
            Self::Groups
        } else {
            Self::Objects
        }
    }
}

/// `<name>-<count>`, such as "Pine Tree-3": the name a Stamp or Group gets from its Asset's
/// name and the count [`Map::next_count`] gives.
pub fn counted_name(name: &str, count: u32) -> String {
    format!("{name}-{count}")
}

/// Adds one node named `<key> <number>` (or `<key>-<number>`) to `index`.
fn index(index: &mut HashMap<String, BTreeMap<u32, usize>>, key: &str, number: u32) {
    // Looked up first, so a key already indexed costs no allocation.
    let numbers = match index.get_mut(key) {
        Some(numbers) => numbers,
        None => index.entry(key.to_owned()).or_default(),
    };
    *numbers.entry(number).or_default() += 1;
}

/// Takes one node named `<key> <number>` (or `<key>-<number>`) out of `index`.
fn unindex(index: &mut HashMap<String, BTreeMap<u32, usize>>, key: &str, number: u32) {
    if let Some(numbers) = index.get_mut(key)
        && let Some(count) = numbers.get_mut(&number)
    {
        *count -= 1;
        if *count == 0 {
            numbers.remove(&number);
            if numbers.is_empty() {
                index.remove(key);
            }
        }
    }
}

/// A name that reads `<name>-<digits>`, split at its last hyphen into the name and the count.
/// The name must not be empty, and the digits not start with 0, so "Tree-007" is not a count.
fn split_count(name: &str) -> Option<(&str, u32)> {
    let (base, digits) = name.rsplit_once('-')?;
    if base.is_empty()
        || digits.is_empty()
        || digits.starts_with('0')
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((base, digits.parse().ok()?))
}

/// `<prefix> NNN`: the prefix, a space and the number at least three digits wide.
pub(crate) fn numbered_name(prefix: &str, number: u32) -> String {
    format!("{prefix} {number:03}")
}

/// A node's name, if it has one.
pub(crate) fn node_name(node: &Node) -> Option<&str> {
    match node {
        Node::Group(group) => Some(&group.name),
        Node::Object(object) => object.name.as_deref(),
    }
}

/// A name that reads `<prefix> <digits>`, split into the prefix and the number: the one
/// prefix for which [`numbered_suffix`] gives a number.
fn split_number(name: &str) -> Option<(&str, u32)> {
    let (prefix, _) = name.rsplit_once(' ')?;
    Some((prefix, numbered_suffix(name, prefix)?))
}

/// The number in a name that reads `<prefix> <digits>`, if it does.
fn numbered_suffix(name: &str, prefix: &str) -> Option<u32> {
    let digits = name.strip_prefix(prefix)?.strip_prefix(' ')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}
