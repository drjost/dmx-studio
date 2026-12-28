//! What differs between two states as JSON, as set and remove at paths of
//! field names and list positions (ADR-0170).

use std::io::{self, Write};

use serde::Serialize;
use serde_json::Value;

/// One step of a path: a field name or a list position.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Seg {
    Key(String),
    Index(usize),
}

/// One change: `[path, value]` sets, `[path]` removes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Change {
    Set(Vec<Seg>, Value),
    Remove((Vec<Seg>,)),
}

/// The changes that make `new` of `old`, or `None` if they would not be
/// shorter than `new` itself.
// @req FR-1500
pub fn changes(old: &Value, new: &Value) -> Option<Vec<Change>> {
    let mut out = Vec::new();
    diff(old, new, &mut Vec::new(), &mut out);
    (out.is_empty() || shorter(&out, new)).then_some(out)
}

/// Counts what is written and gives up beyond a limit.
struct Count {
    length: usize,
    limit: usize,
}

impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.length += bytes.len();
        if self.length > self.limit {
            return Err(io::ErrorKind::Other.into());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The length of `value` as JSON, if it is at most `limit`.
fn length(value: &(impl Serialize + ?Sized), limit: usize) -> Option<usize> {
    let mut count = Count { length: 0, limit };
    serde_json::to_writer(&mut count, value)
        .ok()
        .map(|()| count.length)
}

/// Whether `changes` take fewer bytes than `whole`.
fn shorter(changes: &[Change], whole: &(impl Serialize + ?Sized)) -> bool {
    let size = length(changes, usize::MAX).unwrap_or(usize::MAX);
    length(whole, size).is_none()
}

fn diff(old: &Value, new: &Value, path: &mut Vec<Seg>, out: &mut Vec<Change>) {
    let start = out.len();
    match (old, new) {
        (Value::Object(old), Value::Object(new_map)) => {
            for (key, value) in new_map {
                path.push(Seg::Key(key.clone()));
                match old.get(key) {
                    Some(before) => diff(before, value, path, out),
                    None => out.push(Change::Set(path.clone(), value.clone())),
                }
                path.pop();
            }
            for key in old.keys().filter(|k| !new_map.contains_key(*k)) {
                path.push(Seg::Key(key.clone()));
                out.push(Change::Remove((path.clone(),)));
                path.pop();
            }
        }
        (Value::Array(old), Value::Array(new_list)) if old.len() == new_list.len() => {
            for (at, (before, value)) in old.iter().zip(new_list).enumerate() {
                path.push(Seg::Index(at));
                diff(before, value, path, out);
                path.pop();
            }
        }
        _ => {
            if old != new {
                out.push(Change::Set(path.clone(), new.clone()));
            }
            return;
        }
    }
    // At each level the whole value goes instead when it is shorter.
    if !path.is_empty() && out.len() > start + 1 {
        let whole = (&*path, new);
        if !shorter(&out[start..], &[whole]) {
            out.truncate(start);
            out.push(Change::Set(path.clone(), new.clone()));
        }
    }
}
