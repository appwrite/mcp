use super::*;
use api::json_response;
use reqwest::Method;
fn items<'a>(v: &'a V, k: &str) -> &'a [V] {
    v[k].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn compact(v: &V) -> V {
    let mut keys = v
        .as_object()
        .into_iter()
        .flat_map(|o| o.keys())
        .collect::<Vec<_>>();
    keys.sort();
    keys.sort_by_key(|k| match k.to_lowercase().trim_start_matches('$') {
        "id" | "name" | "email" | "status" | "region" | "total" => 0,
        s if s.ends_with("id") => 1,
        "createdat" | "updatedat" | "accessedat" => 2,
        "enabled" | "runtime" | "framework" | "type" => 3,
        _ => 4,
    });
    let mut out = serde_json::Map::new();
    for k in keys {
        if [
            "password", "secret", "key", "token", "otp", "cookie", "session",
        ]
        .iter()
        .any(|m| k.to_lowercase().contains(m))
        {
            continue;
        }
        let field = &v[k];
        if (field.is_string() && field != "")
            || field.is_boolean()
            || field.as_f64().is_some_and(|x| x != 0.0)
        {
            out.insert(k.clone(), field.clone());
        }
        if out.len() >= 12 {
            break;
        }
    }
    V::Object(out)
}
const PROBES: [(&str, &str, &str); 8] = [
    ("tablesdb", "/tablesdb", "databases"),
    ("users", "/users", "users"),
    ("storage", "/storage/buckets", "buckets"),
    ("functions", "/functions", "functions"),
    ("sites", "/sites", "sites"),
    ("analytics", "/analytics/properties", "properties"),
    ("messaging", "/messaging/messages", "messages"),
    ("teams", "/teams", "teams"),
];
async fn list(acc: &Account, s: &State, path: &str, limit: u64) -> Response {
    let q = json!({"method":"limit","values":[limit]});
    json_response(
        acc.request(s, Method::GET, path)
            .query(&[("queries[0]", q.to_string())]),
    )
    .await
}
impl State {
    async fn services(&self, acc: &Account, samples: bool, n: u64) -> V {
        let mut out = json!({});
        for chunk in PROBES.as_chunks::<4>().0 {
            let get = |i: usize| list(acc, self, chunk[i].1, if samples { n } else { 1 });
            let (a, b, c, d) = tokio::join!(get(0), get(1), get(2), get(3));
            for ((name, _, field), r) in chunk.iter().zip([a, b, c, d]) {
                out[*name] = match r {
                    Ok(v) => {
                        let values = items(&v, field);
                        let mut summary =
                            json!({"total":v["total"].as_u64().unwrap_or(values.len() as u64)});
                        if samples {
                            summary["items"] = json!(values.iter().map(compact).collect::<Vec<_>>())
                        }
                        summary
                    }
                    Err(e) => json!({"error":e}),
                }
            }
        }
        out
    }
    async fn discover_projects(
        &self,
        account: &Account,
        project: &str,
        org: &str,
        result: &mut V,
    ) -> Result<Vec<(V, String)>, String> {
        let mut candidates = Vec::new();
        result["account"] = match account.get(self, "/account").await {
            Ok(v) => compact(&v),
            Err(e) => json!({"error":e}),
        };
        let mut organizations = match account.get(self, "/organizations").await {
            Ok(v) => items(&v, "teams").iter().map(compact).collect::<Vec<_>>(),
            Err(_) => {
                let v = account
                    .get(self, &format!("/oauth2/{}/organizations", account.project))
                    .await
                    .unwrap_or_default();
                items(&v, "organizations")
                    .iter()
                    .map(|o| json!({"$id":o["$id"]}))
                    .collect()
            }
        };
        organizations.retain(|v| org.is_empty() || v["$id"] == org);
        result["organizations"] = json!(organizations);
        if organizations.is_empty() && !org.is_empty() {
            organizations.push(json!({"$id":org}))
        }
        for o in organizations {
            let id = string(&o["$id"]);
            if id.is_empty() {
                continue;
            }
            let acc = account.target(self, "", id, "").await?;
            if let Ok(v) = list(&acc, self, "/organization/projects", 100).await {
                for p in items(&v, "projects") {
                    if project.is_empty() || p["$id"] == project {
                        self.regions.remember(p).await;
                        candidates.push((p.clone(), id.to_owned()));
                    }
                }
            }
        }
        if candidates.is_empty() {
            let v = account
                .get(self, &format!("/oauth2/{}/projects", account.project))
                .await
                .unwrap_or_default();
            for p in items(&v, "projects") {
                let id = string(&p["$id"]);
                if id.is_empty() || (!project.is_empty() && id != project) {
                    continue;
                }
                // Keep the ID-only candidate so /project still enriches the summary.
                self.regions.remember(p).await;
                candidates.push((json!({"$id":id}), org.into()));
            }
            if candidates.is_empty() && !project.is_empty() {
                candidates.push((json!({"$id":project}), org.into()))
            }
        }
        Ok(candidates)
    }

    pub async fn context(&self, account: &Account, a: &V) -> Response {
        let project = string(arg(a, "project_id"));
        let org = string(arg(a, "organization_id"));
        let env = string(arg(a, "environment_id"));
        if self.http && !env.is_empty() && project.is_empty() {
            return Err("environment_id requires project_id: pass the ID of the project the environment belongs to as project_id.".into());
        }
        let include = arg(a, "include_services").as_bool().unwrap_or(true);
        let samples = arg(a, "service_detail") == "samples";
        let n = arg(a, "sample_limit").as_u64().unwrap_or(5).clamp(1, 25);
        let detail = if samples { "samples" } else { "totals" };
        let mut result = json!({});
        if let Some(notice) = &self.notice {
            result["notice"] = json!(notice)
        }
        result["connection"] = json!({"mode":if self.http{"oauth_console"}else{"api_key_project"},"endpoint":account.endpoint});
        let candidates = if self.http {
            self.discover_projects(account, project, org, &mut result)
                .await?
        } else {
            result["connection"]["projectId"] = json!(account.project);
            vec![(json!({"$id": account.project}), String::new())]
        };
        let mut summaries = Vec::new();
        let count = candidates.len();
        let enabled = include && (!project.is_empty() || count <= 5);
        for (p, id) in candidates {
            let project_id = string(&p["$id"]);
            let needs_metadata =
                !env.is_empty() || p.as_object().is_some_and(|fields| fields.len() == 1);
            let mut scoped = if enabled || !self.http || !project.is_empty() || needs_metadata {
                Some(account.target(self, project_id, &id, env).await?)
            } else {
                None
            };
            let mut summary = if needs_metadata && let Some(acc) = &mut scoped {
                match acc.get(self, "/project").await {
                    Ok(doc) => {
                        if self.http
                            && doc["$id"] == project_id
                            && let Some(region) = self.regions.remember(&doc).await
                        {
                            acc.route(&account.endpoint, region)?;
                        }
                        compact(&api::decode_model("project_get", &doc).unwrap_or(doc))
                    }
                    Err(error) => json!({"$id":project_id,"error":error}),
                }
            } else {
                compact(&api::decode_model("project_get", &p).unwrap_or(p))
            };
            if !id.is_empty() {
                summary["organizationId"] = json!(id);
            }
            if let Some(acc) = scoped {
                if enabled {
                    summary["services"] = self.services(&acc, samples, n).await;
                }
                if !acc.environment.is_empty() {
                    summary["environmentId"] = json!(acc.environment);
                }
                if (!self.http && acc.environment.is_empty()) || (self.http && !project.is_empty())
                {
                    let parent = Account {
                        environment: String::new(),
                        ..acc
                    };
                    if let Ok(v) = parent.get(self, "/project/environments").await
                        && v["environments"].is_array()
                    {
                        summary["environments"] = json!(
                            items(&v, "environments")
                                .iter()
                                .filter(|e| e["$id"].is_string())
                                .map(|e| {
                                    let mut entry = json!({"$id":e["$id"]});
                                    if e["name"].is_string() {
                                        entry["name"] = e["name"].clone()
                                    }
                                    entry
                                })
                                .collect::<Vec<_>>()
                        )
                    }
                }
            }
            summaries.push(summary);
        }
        result["projects"] = V::Array(summaries);
        result["serviceSummary"] = if enabled {
            json!({"included":true,"detail":detail,"projectCount":count})
        } else if !include {
            json!({"included":false,"reason":"disabled","projectCount":count})
        } else {
            json!({"included":false,"reason":"project_count_exceeds_limit","projectCount":count,"maxProjects":5,"detail":detail,"hint":"Pass project_id to inspect services for a specific project."})
        };
        Ok(result)
    }

    pub async fn feedback(&self, acc: &Account, a: &V, ctx: &Ctx) -> Response {
        let scrub = |v: &V, n| -> Result<String, String> {
            let value = string(v).trim();
            if value.is_empty() {
                return Err("Feedback text is required.".into());
            }
            let re=regex::Regex::new(r"(?i)\b(?:standard|secret|key)_[A-Za-z0-9]{20,}\b|\beyJ[\w-]+\.[\w-]+\.[\w-]+\b|\bbearer\s+[A-Za-z0-9._~+/=-]{16,}|\b[\w.+-]+@[\w-]+\.[\w.-]+\b").unwrap();
            Ok(re
                .replace_all(value, "[redacted]")
                .chars()
                .take(n)
                .collect())
        };
        if !matches!(
            string(&a["kind"]),
            "missing" | "broken" | "confusing" | "docs" | "idea"
        ) || !matches!(
            string(&a["impact"]),
            "blocked" | "worked_around" | "friction"
        ) {
            return Err("Invalid feedback kind or impact.".into());
        }
        let mut attributes = json!({"kind":a["kind"],"impact":a["impact"],"task":scrub(&a["task"],200)?,"client":ctx.client_info().map(|c|c.name),"version":self.info.server_info.version});
        if a["tool_name"].is_string() {
            attributes["tool"] = json!(scrub(&a["tool_name"], 128)?);
        }
        let description = scrub(&a["description"], 2000)?;
        if description.chars().count() < 15 || description.chars().collect::<HashSet<_>>().len() < 5
        {
            return Err(
                "description must say what you tried, what happened and what you expected.".into(),
            );
        }
        let report = json!({"type":"mcp","message":description,"attributes":attributes});
        let v = json_response(
            acc.request(self, Method::POST, "/growth/conversations")
                .json(&report),
        )
        .await?;
        let sender = v["email"]
            .as_str()
            .map(|s| format!(" as {s}"))
            .unwrap_or_default();
        Ok(ok(format!(
            "Sent to the Appwrite team{sender}. Carry on with the task."
        )))
    }
}
