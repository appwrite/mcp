use super::*;
use crate::ranking::{Catalog, Entry, Query};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
pub enum Transport {
    Call,
    CallText,
    CallLocation,
    CallBytes,
    Upload { upload_field: String },
    SingleUpload { upload_field: String },
}

#[derive(Deserialize)]
pub struct Route {
    pub name: String,
    pub service: String,
    pub verb: String,
    pub mutating: bool,
    pub required: Vec<String>,
    pub classification: String,
    pub scope: String,
    pub approval: bool,
    pub schema: V,
    pub method: String,
    pub path: String,
    pub paths: HashMap<String, String>,
    pub params: HashMap<String, String>,
    #[serde(flatten)]
    pub transport: Transport,
    pub multipart: bool,
    header: String,
    body: Vec<String>,
    tokens: Vec<String>,
}

impl Route {
    /// These management routes act on console records. Other console-scoped
    /// tools, such as Apps, can also act within a project.
    pub fn requires_console_project(&self) -> bool {
        match self.scope.as_str() {
            "organization" => true,
            "console" => {
                matches!(
                    self.path.split('/').nth(1),
                    Some("organizations" | "projects")
                ) || matches!(
                    self.name.as_str(),
                    "oauth2_list_projects" | "oauth2_list_organizations"
                )
            }
            _ => false,
        }
    }
}

pub struct Index {
    pub catalog: String,
    routes: Vec<Route>,
    ids: HashMap<String, usize>,
    index: Catalog,
    hints: Vec<HashSet<String>>,
}
fn normalize(word: &str) -> String {
    word.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}
fn tokenize(s: &str) -> Vec<String> {
    let mut spaced = String::new();
    let mut split = false;
    for c in s.chars() {
        if split && c.is_ascii_uppercase() {
            spaced.push(' ');
        }
        split = c.is_ascii_lowercase() || c.is_ascii_digit();
        spaced.push(c);
    }
    let mut seen = HashSet::new();
    normalize(&spaced)
        .split('_')
        .filter(|w| w.len() >= 2 && seen.insert(*w))
        .map(String::from)
        .collect()
}
pub fn limit(a: &V, default: usize, max: usize) -> Result<usize, String> {
    if a.is_null() {
        return Ok(default.min(max));
    }
    let n = a
        .as_u64()
        .and_then(|i| usize::try_from(i).ok())
        .or_else(|| string(a).parse().ok())
        .unwrap_or_default();
    if n == 0 {
        Err("limit must be at least 1.".into())
    } else {
        Ok(n.min(max))
    }
}
impl Index {
    pub fn load(data: &mut V, mode: &str) -> Result<Self, serde_json::Error> {
        let mut routes: Vec<Route> = serde_json::from_value(data[mode]["routes"].take())?;
        let mut index = Catalog::default();
        let mut ids = HashMap::new();
        for (i, r) in routes.iter_mut().enumerate() {
            ids.insert(r.name.clone(), i);
            index.push(
                Entry {
                    name: r.name.to_lowercase(),
                    service: r.service.clone(),
                    verb: r.verb.clone(),
                    mutating: r.mutating,
                    required: r.required.clone(),
                },
                std::mem::take(&mut r.tokens),
            );
        }
        Ok(Self {
            index,
            routes,
            ids,
            catalog: serde_json::to_string_pretty(&data[mode]["catalog"].take())?,
            hints: serde_json::from_value(data["hints"].take())?,
        })
    }
    pub fn route(&self, name: &str) -> Result<&Route, String> {
        self.ids
            .get(name)
            .map(|id| &self.routes[*id])
            .ok_or_else(|| {
                let mut close = self
                    .ids
                    .keys()
                    // A name far longer than any tool is not a typo of one.
                    .filter(|known| name.len() <= 2 * known.len())
                    .map(|known| (strsim::normalized_levenshtein(name, known), known.as_str()))
                    .filter(|(score, _)| *score >= 0.6)
                    .collect::<Vec<_>>();
                close.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
                let hint = if close.is_empty() {
                    "Use appwrite_search_tools to find the right tool.".to_owned()
                } else {
                    let names = close.iter().take(5).map(|c| c.1).collect::<Vec<_>>();
                    format!("Closest matches: {}.", names.join(", "))
                };
                format!("Tool {name} was not found. {hint}")
            })
    }
    pub fn search(&self, a: &V) -> Result<String, String> {
        let query = string(&a["query"]).trim();
        if query.chars().count() < 3 {
            return Err("query must be at least 3 characters long.".into());
        }
        let tokens = tokenize(query);
        let intent = self
            .hints
            .iter()
            .position(|set| tokens.iter().any(|t| set.contains(t)))
            .map(|i| ["create", "update", "delete", "list", "get", "read"][i])
            .unwrap_or("");
        let services = match arg(a, "service_hints") {
            V::Null => HashSet::new(),
            V::String(s) => HashSet::from([normalize(s)]),
            V::Array(values) => values.iter().map(|v| normalize(string(v))).collect(),
            _ => return Err("Expected a string or list of strings.".into()),
        };
        let arguments = match arg(a, "argument_hints") {
            V::Null => HashSet::new(),
            V::Object(o) => o.keys().cloned().collect(),
            _ => return Err("Expected an object.".into()),
        };
        let q = Query {
            lower: query.to_lowercase(),
            tokens,
            intent: intent.to_string(),
            services,
            arguments,
            writes: arg(a, "include_mutating")
                .as_bool()
                .unwrap_or(matches!(intent, "create" | "update" | "delete")),
            limit: limit(&a["limit"], 8, 20)?,
        };
        let found = self.index.search(&q);
        if found.is_empty() {
            return Ok("No Appwrite tools matched. Try broader terms.".into());
        }
        let mut lines = vec![];
        for (i, (id, score)) in found.into_iter().enumerate() {
            let r = &self.routes[id];
            let missing = r
                .required
                .iter()
                .filter(|k| !q.arguments.is_empty() && !q.arguments.contains(*k))
                .cloned()
                .collect::<Vec<_>>();
            let suffix = if missing.is_empty() {
                String::new()
            } else {
                format!(" missing={}", missing.join(", "))
            };
            lines.push(format!(
                "{}. {}{suffix} score={score}\n   {}",
                i + 1,
                r.header,
                r.body.join("\n   ")
            ));
        }
        lines.push("\nRun each match through its call_tool with tool_name and arguments: reads through appwrite_call_tool, everything else through appwrite_call_write_tool with confirm_write=true and a reason. Full catalog resource: appwrite://operator/catalog".into());
        Ok(lines.join("\n"))
    }
}
