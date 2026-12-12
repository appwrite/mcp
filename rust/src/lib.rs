//! Shared operator catalog. SDK introspection supplies the entries in catalog order.
#[cfg(feature = "python")]
use pyo3::prelude::*;
use std::collections::{HashMap, HashSet};

pub struct Entry {
    pub name: String,
    pub service: String,
    pub verb: String,
    pub mutating: bool,
    pub required: Vec<String>,
}

type Postings = HashMap<String, Vec<usize>>;
#[cfg_attr(feature = "python", pyclass(frozen))]
#[derive(Default)]
pub struct Catalog {
    entries: Vec<Entry>,
    groups: HashMap<[u8; 3], Postings>,
}

// Inputs are already tokenized by the SDK adapter. Short words only match exactly.
fn prefix(word: &str) -> [u8; 3] {
    let mut key = [0; 3];
    let len = word.len().min(3);
    key[..len].copy_from_slice(&word.as_bytes()[..len]);
    key
}

fn inflection(a: &str, b: &str) -> bool {
    let shorter = a.len().min(b.len());
    shorter >= 3
        && a.len().abs_diff(b.len()) <= 2
        && a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count() >= 3.max(shorter - 2)
}

pub struct Query {
    pub lower: String,
    pub tokens: Vec<String>,
    pub intent: String,
    pub services: HashSet<String>,
    pub arguments: HashSet<String>,
    pub writes: bool,
    pub limit: usize,
}

impl Catalog {
    pub fn push(&mut self, entry: Entry, tokens: Vec<String>) {
        let id = self.entries.len();
        self.entries.push(entry);
        for word in tokens {
            self.groups
                .entry(prefix(&word))
                .or_default()
                .entry(word)
                .or_default()
                .push(id);
        }
    }

    pub fn search(&self, q: &Query) -> Vec<(usize, i64)> {
        let mut scores = vec![0i64; self.entries.len()];
        // Each token earns the strongest match only. An exact match upgrades
        // the inflection credit already awarded to the same entry.
        let mut seen = vec![0; scores.len()];
        for (i, t) in q.tokens.iter().enumerate() {
            let Some(group) = self.groups.get(&prefix(t)) else {
                continue;
            };
            for (word, ids) in group {
                if word == t || !inflection(t, word) {
                    continue;
                }
                for &id in ids {
                    if seen[id] != i + 1 {
                        scores[id] += 3;
                        seen[id] = i + 1;
                    }
                }
            }
            if let Some(ids) = group.get(t) {
                for &id in ids {
                    scores[id] += if seen[id] == i + 1 { 2 } else { 5 };
                }
            }
        }
        let hinted = !q.services.is_empty();
        let mut ranked = Vec::new();
        for (id, (e, mut s)) in self.entries.iter().zip(scores).enumerate() {
            if (!q.writes && e.mutating) || (hinted && !q.services.contains(&e.service)) {
                continue;
            }
            let named = q.lower.contains(&e.name);
            if s == 0 && !hinted && !named {
                continue;
            }
            if hinted {
                s += 8;
            }
            if named {
                s += 10;
            }
            s += match q.intent.as_str() {
                "read" => {
                    if e.mutating {
                        -5
                    } else {
                        6
                    }
                }
                "" => {
                    if e.mutating {
                        0
                    } else {
                        2
                    }
                }
                v if v == e.verb => 12,
                v if matches!(v, "get" | "list") == e.mutating => -5,
                _ => 0,
            };
            if !e.required.is_empty() {
                let missing = if q.arguments.is_empty() {
                    0
                } else {
                    e.required
                        .iter()
                        .filter(|k| !q.arguments.contains(*k))
                        .count()
                };
                s += if missing == 0 { 3 } else { -2 * missing as i64 };
            }
            if s > 0 {
                ranked.push((id, s));
            }
        }
        let key = |&(id, s): &(usize, i64)| (-s, &self.entries[id].name, id);
        if ranked.len() > q.limit {
            ranked.select_nth_unstable_by_key(q.limit, key);
            ranked.truncate(q.limit);
        }
        ranked.sort_unstable_by_key(key);
        ranked
    }
}

#[cfg(feature = "python")]
mod bridge;
#[cfg(feature = "python")]
#[pymodule]
fn appwrite_mcp_core(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Catalog>()?;
    module.add_function(wrap_pyfunction!(bridge::serve_stdio, module)?)?;
    Ok(())
}

#[cfg(feature = "python")]
type Row = (String, String, String, bool, Vec<String>, Vec<String>);
#[cfg(feature = "python")]
#[pymethods]
impl Catalog {
    #[new]
    fn new(rows: Vec<Row>) -> Self {
        let mut index = Self::default();
        for (name, service, verb, mutating, required, tokens) in rows {
            index.push(
                Entry {
                    name,
                    service,
                    verb,
                    mutating,
                    required,
                },
                tokens,
            );
        }
        index
    }

    #[allow(clippy::too_many_arguments)]
    fn rank(
        &self,
        py: Python<'_>,
        lower: String,
        tokens: Vec<String>,
        intent: String,
        services: HashSet<String>,
        arguments: HashSet<String>,
        writes: bool,
        limit: usize,
    ) -> Vec<(usize, i64)> {
        let query = Query {
            lower,
            tokens,
            intent,
            services,
            arguments,
            writes,
            limit,
        };
        py.detach(|| self.search(&query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_overrides_inflection_once_and_top_k_breaks_ties_by_name() {
        let mut catalog = Catalog::default();
        for name in ["z_list", "a_list"] {
            catalog.push(
                Entry {
                    name: name.into(),
                    service: "tables".into(),
                    verb: "list".into(),
                    mutating: false,
                    required: vec!["id".into()],
                },
                vec!["policies".into(), "policy".into()],
            );
        }
        let mut q = Query {
            lower: "policies".into(),
            tokens: vec!["policies".into()],
            intent: "read".into(),
            services: HashSet::new(),
            arguments: HashSet::new(),
            writes: false,
            limit: 1,
        };
        assert_eq!(catalog.search(&q), [(1, 14)]);
        q.arguments.insert("other".into());
        assert_eq!(catalog.search(&q), [(1, 9)]);
        q.services.insert("users".into());
        assert!(catalog.search(&q).is_empty());
    }
}
