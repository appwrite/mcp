//! MCP Apps only use registered reads and an explicit allowlist of confirmed writes.
mod analytics;
use super::*;
use chrono::{DateTime, Utc};
// Count metrics arrive as integers or floating-point values in older responses.
fn count_value(value: &V) -> i64 {
    value.as_i64().unwrap_or_else(|| {
        #[allow(clippy::cast_possible_truncation)] // Fractional counts truncate toward zero.
        let count = value.as_f64().unwrap_or_default() as i64;
        count
    })
}
fn items(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn required<'a>(a: &'a V, k: &str) -> Result<&'a str, String> {
    let id = string(arg(a, k));
    if id.is_empty() {
        Err(format!("{k} is required for view={}.", string(&a["view"])))
    } else {
        Ok(id)
    }
}
fn pick(doc: &V, keys: &str) -> V {
    let mut v = json!({});
    for key in keys.split_whitespace() {
        let (from, to) = key.split_once(':').unwrap_or((key, key));
        v[to] = doc[from].clone();
    }
    v
}
fn project_row(kind: &str, v: &V) -> V {
    match kind {
        "users" => pick(
            v,
            "$id:id name email phone status emailVerification phoneVerification mfa labels $createdAt:createdAt accessedAt",
        ),
        "files" => {
            let mut f = pick(
                v,
                "$id:id name mimeType sizeOriginal:size $createdAt:createdAt $updatedAt:updatedAt folder encryption compression chunksTotal chunksUploaded $permissions:permissions",
            );
            f["preview"] = V::Null;
            f["thumbnail"] = V::Null;
            f
        }
        "executions" => pick(
            v,
            "$id:id status trigger requestMethod:method requestPath:path responseStatusCode:statusCode duration $createdAt:createdAt scheduledAt",
        ),
        _ => {
            let mut row = v.clone();
            if let Some(obj) = row.as_object_mut()
                && obj.get("data").is_some_and(V::is_object)
                && let Some(V::Object(data)) = obj.remove("data")
            {
                obj.extend(data);
            }
            row
        }
    }
}
fn logs(v: &V) -> (V, V) {
    let lines = string(v).lines().collect::<Vec<_>>();
    (
        json!(&lines[lines.len().saturating_sub(200)..]),
        json!(lines.len() > 200),
    )
}
struct View<'a> {
    state: &'a State,
    account: &'a Account,
    args: &'a V,
    ctx: &'a Ctx,
}
impl View<'_> {
    async fn read(&self, tool: &str, arguments: V) -> Result<V, api::OperatorError> {
        let args = json!({"tool_name":tool,"project_id":arg(self.args,"project_id"),"environment_id":arg(self.args,"environment_id"),"arguments":arguments});
        self.state
            .execute(
                Some(self.account),
                api::Call::ViewRead,
                &args,
                &V::Null,
                self.ctx,
            )
            .await
            .map(api::Execution::value)
    }
    async fn previews(&self, data: &mut V) -> Result<(), String> {
        use futures_util::{StreamExt, stream};
        if data["thumbnails"] != true || data["bucket"]["transformations"] == false {
            return Ok(());
        }
        let bucket = string(&data["bucketId"]).to_owned();
        let wanted = items(&data["files"])
            .iter()
            .enumerate()
            .map(|(i, f)| (Some(i), f))
            .chain(std::iter::once((None, &data["file"])))
            .filter(|(_, f)| {
                matches!(
                    string(&f["mimeType"]),
                    "image/jpeg"
                        | "image/png"
                        | "image/gif"
                        | "image/webp"
                        | "image/avif"
                        | "image/heic"
                        | "image/bmp"
                )
            })
            .map(|(i, f)| (i, f["id"].clone()))
            .collect::<Vec<_>>();
        let mut previews=stream::iter(wanted).map(|(index,id)|{
            let mut args=json!({"bucket_id":bucket,"file_id":id,"output":"webp","width":960,"quality":80});
            if index.is_some(){
                args["width"]=json!(240);
                args["height"]=json!(240);
                args["quality"]=json!(70);
            }
            async move{(index,self.read("storage_get_file_preview",args).await)}
        }).buffer_unordered(8);
        while let Some((index, result)) = previews.next().await {
            let response = match result {
                Ok(response) => response,
                Err(api::OperatorError::ZeroRecovery(message)) => return Err(message),
                Err(_) => continue,
            };
            let image = &response["content"][0];
            if image["type"] != "image" {
                continue;
            }
            let uri = json!(format!(
                "data:{};base64,{}",
                string(&image["mimeType"]),
                string(&image["data"])
            ));
            if let Some(i) = index {
                data["files"][i]["thumbnail"] = uri
            } else {
                data["file"]["preview"] = uri
            }
        }
        Ok(())
    }
    async fn deployment(&self) -> Response {
        let a = self.args;
        let (kind, key, id) = match (arg(a, "function_id").as_str(), arg(a, "site_id").as_str()) {
            (Some(id), None) => ("function", "function_id", id),
            (None, Some(id)) => ("site", "site_id", id),
            _ => return Err("Pass exactly one of function_id or site_id.".into()),
        };
        let deployment = if let Some(d) = arg(a, "deployment_id").as_str() {
            self.read(
                &format!("{kind}s_get_deployment"),
                json!({(key):id,"deployment_id":d}),
            )
            .await?
        } else {
            let page = self
                .read(
                    &format!("{kind}s_list_deployments"),
                    json!({(key):id,"queries":[order(),limit(1)]}),
                )
                .await?;
            page["deployments"]
                .get(0)
                .cloned()
                .ok_or_else(|| format!("The {kind} {id} has no deployments."))?
        };
        let mut d = pick(
            &deployment,
            "$id:id status $createdAt:createdAt $updatedAt:updatedAt buildDuration sourceSize buildSize activate providerBranch:branch providerCommitHash:commit providerCommitMessage:commitMessage",
        );
        let (lines, truncated) = logs(&deployment["buildLogs"]);
        d["logs"] = lines;
        d["truncated"] = truncated;
        Ok(
            json!({"kind":kind,"resourceId":id,"done":matches!(string(&d["status"]),"ready"|"failed"|"canceled"),"deployment":d}),
        )
    }
    async fn page(&self, view: &str) -> Response {
        let a = self.args;
        let mut data = json!({"cursor":a["cursor"]});
        let (tool, field, target) = match view {
            "table" => {
                let db = required(a, "database_id")?;
                let table = required(a, "table_id")?;
                let target = json!({"database_id":db,"table_id":table});
                let doc = self.read("tables_db_get_table", target.clone()).await?;
                data["databaseId"] = json!(db);
                data["tableId"] = json!(table);
                data["name"] = doc["name"].clone();
                data["columns"] = json!(
                    items(&doc["columns"])
                        .iter()
                        .filter(|v| v["status"].is_null() || v["status"] == "available")
                        .map(|v| pick(v, "key type"))
                        .collect::<Vec<_>>()
                );
                ("tables_db_list_rows", "rows", target)
            }
            "files" => {
                let bucket = required(a, "bucket_id")?;
                let target = json!({"bucket_id":bucket});
                let doc = self.read("storage_get_bucket", target.clone()).await?;
                data["bucketId"] = json!(bucket);
                data["bucket"] = pick(
                    &doc,
                    "name maximumFileSize allowedFileExtensions enabled encryption antivirus compression fileSecurity transformations",
                );
                data["thumbnails"] = json!(a["thumbnails"] == true);
                data["file"] = V::Null;
                if let Some(file) = arg(a, "file_id").as_str() {
                    data["file"] = project_row(
                        view,
                        &self
                            .read(
                                "storage_get_file",
                                json!({"bucket_id":bucket,"file_id":file}),
                            )
                            .await?,
                    );
                }
                ("storage_list_files", "files", target)
            }
            "users" => {
                data["user"] = V::Null;
                if let Some(id) = arg(a, "user_id").as_str() {
                    let user = json!({"user_id":id});
                    let doc = self.read("users_get", user.clone()).await?;
                    let sessions = self.read("users_list_sessions", user).await?;
                    let mut opened = project_row(view, &doc);
                    opened["sessionsTotal"] = sessions["total"].clone();
                    opened["sessions"]=json!(items(&sessions["sessions"]).iter().rev().take(10).map(|s|{
                        let mut v=pick(s,"$id:id provider deviceName:device countryName:country ip $createdAt:createdAt expire");
                        for (key,n,version) in [("client","clientName","clientVersion"),("os","osName","osVersion")]{
                            v[key]=json!(format!("{} {}",string(&s[n]),string(&s[version])).trim());
                        } v
                    }).collect::<Vec<_>>());
                    data["user"] = opened;
                }
                ("users_list", "users", json!({}))
            }
            "executions" => {
                let id = required(a, "function_id")?;
                let target = json!({"function_id":id});
                let function = self.read("functions_get", target.clone()).await?;
                data["functionId"] = json!(id);
                data["name"] = function["name"].clone();
                data["runtime"] = function["runtime"].clone();
                data["status"] = a["status"].clone();
                data["execution"] = V::Null;
                if let Some(exec) = arg(a, "execution_id").as_str() {
                    let doc = self
                        .read(
                            "functions_get_execution",
                            json!({"function_id":id,"execution_id":exec}),
                        )
                        .await?;
                    let mut detail = project_row(view, &doc);
                    for key in ["logs", "errors"] {
                        let (tail, truncated) = logs(&doc[key]);
                        detail[key] = tail;
                        detail[format!("{key}Truncated")] = truncated;
                    }
                    let body = string(&doc["responseBody"]);
                    detail["responseBody"] = json!(body.chars().take(8192).collect::<String>());
                    detail["bodyTruncated"] = json!(body.chars().count() > 8192);
                    for key in ["deploymentId", "requestHeaders", "responseHeaders"] {
                        detail[key] = doc[key].clone();
                    }
                    data["execution"] = detail;
                }
                ("functions_list_executions", "executions", target)
            }
            _ => return Err("Unknown Appwrite view.".into()),
        };
        let size = if view == "files" { 24 } else { 25 };
        let mut args = target;
        let mut queries = vec![order(), limit(size + 1)];
        if view == "executions"
            && let Some(status) = a["status"].as_str()
        {
            queries
                .push(json!({"method":"equal","attribute":"status","values":[status]}).to_string());
        }
        if let Some(cursor) = a["cursor"].as_str() {
            queries.push(json!({"method":"cursorAfter","values":[cursor]}).to_string());
        }
        args["queries"] = json!(queries);
        if matches!(view, "files" | "users") {
            data["search"] = a["search"].clone();
            if a["search"].is_string() {
                args["search"] = a["search"].clone();
            }
        }
        let page = self.read(tool, args).await?;
        let rows = items(&page[field]);
        data["next"] = if rows.len() > size {
            rows[size - 1]["$id"].clone()
        } else {
            V::Null
        };
        data["total"] = page["total"].clone();
        data[field] = json!(
            rows.iter()
                .take(size)
                .map(|v| project_row(view, v))
                .collect::<Vec<_>>()
        );
        if view == "files" {
            self.previews(&mut data).await?;
        }
        if view == "executions" {
            data["running"] = json!(
                rows.iter()
                    .take(size)
                    .chain(std::iter::once(&data["execution"]))
                    .any(|e| matches!(string(&e["status"]), "waiting" | "processing"))
            );
        }
        Ok(data)
    }
    async fn usage(&self) -> Response {
        let range = self.args["range"].as_str().unwrap_or("7d");
        let (step, count, interval) = match range {
            "24h" => (3600, 24, "1h"),
            "7d" => (86400, 7, "1d"),
            "30d" => (86400, 30, "1d"),
            _ => return Err("range must be one of: 24h, 7d, 30d.".into()),
        };
        let start = (Utc::now().timestamp() / step - count + 1) * step;
        let times = (0..count)
            .map(|i| {
                DateTime::from_timestamp(start + i * step, 0)
                    .map(|time| time.to_rfc3339())
                    .ok_or("Invalid usage window")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut data = json!({"range":range,"interval":interval,"times":times,"series":{},"totals":{},"resources":{}});
        let events = [
            ("requests", "network.requests"),
            ("inbound", "network.inbound"),
            ("outbound", "network.outbound"),
            ("executions", "executions"),
            ("compute", "executions.compute"),
        ];
        let gauges = [
            ("users", "users"),
            ("functions", "functions"),
            ("sites", "sites"),
            ("databases", "databases"),
            ("buckets", "buckets"),
            ("filesStorage", "files.storage"),
            ("deploymentsStorage", "deployments.storage"),
            ("buildsStorage", "builds.storage"),
        ];
        for (tool, metrics) in [
            ("usage_list_events", &events[..]),
            ("usage_list_gauges", &gauges[..]),
        ] {
            let result=self.read(tool,json!({"metrics":metrics.iter().map(|m|m.1).collect::<Vec<_>>(),"interval":interval,"start_at":times[0],"order_by":"time","order_dir":"asc"})).await?;
            for &(key, metric) in metrics {
                let mut values = vec![0i64; times.len()];
                let mut latest = None;
                for p in items(&result["metrics"])
                    .iter()
                    .filter(|m| m["metric"] == metric)
                    .flat_map(|m| items(&m["points"]))
                {
                    let Ok(t) = DateTime::parse_from_rfc3339(string(&p["time"])) else {
                        continue;
                    };
                    let value = count_value(&p["value"]);
                    if latest.is_none_or(|(time, _)| time < t) {
                        latest = Some((t, value));
                    }
                    let elapsed = t.timestamp() - start;
                    if elapsed >= 0
                        && elapsed % step == 0
                        && let Ok(index) = usize::try_from(elapsed / step)
                        && let Some(n) = values.get_mut(index)
                    {
                        *n += value;
                    }
                }
                if tool == "usage_list_events" {
                    data["totals"][key] = json!(values.iter().sum::<i64>());
                    data["series"][key] = json!(values);
                } else {
                    data["resources"][key] = json!(latest.map(|x| x.1));
                }
            }
        }
        Ok(data)
    }
}
pub const VIEWS: [&str; 7] = [
    "table",
    "files",
    "users",
    "executions",
    "usage",
    "analytics",
    "deployment",
];
pub const WRITES: [&str; 6] = [
    "tables_db_update_row",
    "functions_update_deployment_status",
    "sites_update_deployment_status",
    "users_update_status",
    "users_update_labels",
    "users_update_email_verification",
];
fn order() -> String {
    json!({"method":"orderDesc","attribute":"$createdAt"}).to_string()
}
fn limit(n: usize) -> String {
    json!({"method":"limit","values":[n]}).to_string()
}
pub async fn call(
    state: &State,
    account: &Account,
    name: &str,
    a: &V,
    params: &V,
    ctx: &Ctx,
) -> Result<V, api::OperatorError> {
    let view = View {
        state,
        account,
        args: a,
        ctx,
    };
    let (data, message) = if name == "appwrite_view_write" {
        let tool = string(&a["tool_name"]);
        if !WRITES.contains(&tool) {
            return Err("This write is not available in the Appwrite view.".into());
        }
        if a["confirm_write"] != true {
            return Err(api::OperatorError::Confirmation(format!(
                "appwrite_view_write runs {tool} only with confirm_write=true."
            )));
        }
        let doc = match state
            .execute(Some(account), api::Call::ViewWrite, a, params, ctx)
            .await?
        {
            api::Execution::Protocol(result) => return Ok(result),
            api::Execution::Document(document) => document,
        };
        let data = if tool.starts_with("users_") {
            project_row("users", &doc)
        } else if tool == "tables_db_update_row" {
            project_row("table", &doc)
        } else {
            doc
        };
        (data, format!("{tool} succeeded."))
    } else {
        let kind = string(&a["view"]);
        let mut data = match kind {
            "usage" => view.usage().await?,
            "analytics" => view.analytics().await?,
            "deployment" => view.deployment().await?,
            _ => view.page(kind).await?,
        };
        data["view"] = json!(kind);
        data["projectId"] = arg(a, "project_id").clone();
        if let Some(id) = arg(a, "environment_id").as_str() {
            data["environmentId"] = json!(id);
        }
        let heading = match data["total"].as_f64() {
            Some(total) => format!("Showing {kind} ({total} total)."),
            None => format!("Showing {kind}."),
        };
        // The text is all the model reads, and all a host without MCP Apps has.
        // Thumbnails are only ever asked for by the view, which reads the data.
        let summary = if kind == "analytics" {
            analytics::summary(&data)
        } else if a["thumbnails"] == true {
            heading
        } else {
            format!("{heading}\n{data}")
        };
        (data, summary)
    };
    let mut result = ok(message);
    if data.is_object() {
        result["structuredContent"] = data;
    }
    Ok(result)
}
