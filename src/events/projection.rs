//! Build each outbound payload from a fixed allowlist. A webhook can be edited
//! after subscription, so check the sealed resource and event patterns again.
use super::*;
use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};

fn timestamp(v: &V) -> Option<String> {
    let s = v.as_str()?.trim();
    let utc = DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .or_else(|_| {
            NaiveDateTime::parse_from_str(&s.replace('T', " "), "%Y-%m-%d %H:%M:%S%.f")
                .map(|d| d.and_utc())
        })
        .ok()?;
    Some(utc.to_rfc3339_opts(SecondsFormat::Millis, true))
}

pub fn project(
    name: &str,
    a: &V,
    b: &V,
    fired: &[&str],
) -> Result<(V, Option<String>), &'static str> {
    let spec = CATALOG.get(name).ok_or("unknown_event")?;
    let patterns = patterns(spec, a).ok_or("malformed")?;
    if !patterns.iter().any(|p| fired.contains(&p.as_str())) {
        return Err("event_mismatch");
    }
    let id = b["$id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("malformed")?;
    let created = timestamp(&b["$createdAt"]);
    let updated = timestamp(&b["$updatedAt"]);
    let pinned = |key: &str, arg: &str| b.get(key).is_none_or(|value| value == &a[arg]);
    let text = |key: &str| b[key].as_str().filter(|s| !s.is_empty());
    if let Some(allowed) = spec["status"].as_array()
        && (!allowed.contains(&b["status"]) || a.get("status").is_some_and(|s| s != &b["status"]))
    {
        return Err("status");
    }
    let data = match name {
        "functions.execution.failed"
            if b["resourceType"] == "functions" && b["resourceId"] == a["function_id"] =>
        {
            return Ok((
                json!({"function_id":a["function_id"],"execution_id":id,"status":b["status"],"trigger":text("trigger"),"response_status_code":b["responseStatusCode"].as_i64(),"created_at":created}),
                updated.or(created),
            ));
        }
        "functions.deployment.completed" | "sites.deployment.completed" => {
            let (kind, key) = if name.starts_with("sites.") {
                ("sites", "site_id")
            } else {
                ("functions", "function_id")
            };
            if b["resourceType"] != kind || b["resourceId"] != a[key] {
                return Err("resource_mismatch");
            }
            return Ok((
                json!({(key):a[key],"deployment_id":id,"status":b["status"],"updated_at":updated}),
                updated,
            ));
        }
        "tablesdb.row.created"
            if pinned("$databaseId", "database_id") && pinned("$tableId", "table_id") =>
        {
            json!({"database_id":a["database_id"],"table_id":a["table_id"],"row_id":id,"created_at":created})
        }
        "storage.file.created" if pinned("bucketId", "bucket_id") => {
            json!({"bucket_id":a["bucket_id"],"file_id":id,"mime_type":text("mimeType"),"size":b["sizeOriginal"].as_i64(),"created_at":created})
        }
        "users.user.created" => json!({"user_id":id,"created_at":created}),
        _ => return Err("resource_mismatch"),
    };
    Ok((data, created))
}

#[test]
fn filter_mismatches_and_private_fields() {
    let a = json!({"project_id":"p","bucket_id":"b"});
    let fired = ["buckets.b.files.*.create"];
    let mut b = json!({"$id":"f","bucketId":"other","secret":"ignored","$createdAt":"2026-01-02 00:01:02.345"});
    let extract = |body: &V| project("storage.file.created", &a, body, &fired);
    assert_eq!(extract(&b), Err("resource_mismatch"));
    b["bucketId"] = json!("b");
    assert_eq!(
        extract(&b).unwrap().0,
        json!({"bucket_id":"b","file_id":"f","size":null,"mime_type":null,"created_at":"2026-01-02T00:01:02.345Z"})
    );
}
