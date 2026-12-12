//! Queries are grouped by shape because analytics cannot combine intervals
//! with dimensions, or session metrics with event-only filters.
use super::*;
use chrono::{SecondsFormat, TimeDelta};
const FILTERABLE: &str = "country region city browser browserVersion operatingSystem operatingSystemVersion device screenSize referrerSource channel utmSource utmMedium utmCampaign utmContent utmTerm page hostname trafficType botName botCategory userId eventName";
const DIMENSIONS: &str = "channel referrerSource utmSource utmMedium utmCampaign page entryPage exitPage hostname country region city device browser operatingSystem screenSize userId";
fn filters(input: &V) -> Result<Vec<V>, String> {
    if input.is_null() {
        return Ok(vec![]);
    }
    let list = input
        .as_array()
        .ok_or("filters must be a list of {attribute, value} objects.")?;
    if list.len() > 10 {
        return Err("Analytics takes at most 10 filters.".into());
    }
    list.iter()
        .map(|filter| {
            let key = string(&filter["attribute"]);
            if !(FILTERABLE.split_whitespace().any(|k| k == key)
                || key.strip_prefix("props.").is_some_and(|s| !s.is_empty()))
            {
                return Err(format!(
                    "Can't filter on '{key}'. Use a supported attribute or props.<key>."
                ));
            }
            let method = filter["method"].as_str().unwrap_or("equal");
            if !matches!(
                method,
                "equal" | "notEqual" | "contains" | "startsWith" | "endsWith"
            ) {
                return Err(
                    "method must be one of: equal, notEqual, contains, startsWith, endsWith."
                        .into(),
                );
            }
            let v = filter.get("values").unwrap_or(&filter["value"]);
            let values = v
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(v))
                .iter()
                .map(|x| {
                    x.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| x.to_string())
                })
                .collect::<Vec<_>>();
            Ok(json!({"attribute":key,"method":method,"values":values}))
        })
        .collect()
}
fn iso(d: DateTime<Utc>) -> String {
    d.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}
fn n(row: &V, key: &str) -> i64 {
    row[key].as_f64().unwrap_or_default() as i64
}
fn ratio(x: f64, y: f64) -> V {
    if y == 0.0 {
        return V::Null;
    }
    json!((x / y * 1000.).round_ties_even() / 10.)
}
fn rows(raw: &[V], dim: &str, whole: i64, by: &str) -> V {
    let rows=raw.iter().map(|r|json!({"value":string(&r["value"]),"visitors":n(r,"visitors"),"events":n(r,"events"),"users":r["users"],"share":ratio(n(r,"visitors") as f64,whole as f64)})).collect::<Vec<_>>();
    json!({"dimension":dim,"by":by,"rows":rows,"filterable":!matches!(dim,"entryPage"|"exitPage")})
}
fn split(rows: &[V]) -> V {
    let mut result = json!({});
    for side in ["human", "bot"] {
        let r = rows.iter().find(|r| r["value"] == side).unwrap_or(&V::Null);
        result[side] = json!({"visitors":n(r,"visitors"),"events":n(r,"events")});
    }
    result
}
fn totals(rows: &[V], sessions: bool) -> V {
    let mut t = json!({"visits":null,"bounceRate":null,"visitDuration":null,"viewsPerVisit":null,"pageviews":null});
    let r = rows.first().unwrap_or(&V::Null);
    for k in ["visitors", "events", "users"] {
        t[k] = json!(if sessions {
            n(r, k)
        } else {
            rows.iter().map(|v| n(v, k)).sum::<i64>()
        });
    }
    if sessions {
        t["pageviews"] = json!(n(r, "pageviews"));
        if n(r, "visits") > 0
            && r["bounceRate"]
                .as_f64()
                .is_some_and(|v| (0.0..=100.0).contains(&v))
            && r["visitDuration"].as_f64().is_some_and(|v| v >= 0.0)
        {
            t["visits"] = json!(n(r, "visits"));
            for key in ["bounceRate", "visitDuration", "viewsPerVisit"] {
                t[key] = r[key].clone()
            }
        }
    }
    t
}
struct Window {
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    step: i64,
    count: usize,
}
impl Window {
    fn series(&self, rows: &[V], key: &str) -> V {
        let mut points = vec![0; self.count];
        for row in rows {
            if let Ok(date) = DateTime::parse_from_rfc3339(string(&row["date"])) {
                let index = date.timestamp() / self.step - self.start.timestamp() / self.step;
                if let Some(point) = points.get_mut(index as usize) {
                    *point = n(row, key)
                }
            }
        }
        json!(points)
    }
}
impl View<'_> {
    async fn metrics(
        &self,
        window: &Window,
        filters: &[V],
        mut extra: V,
    ) -> Result<Vec<V>, String> {
        extra["property_id"] = arg(self.args, "property_id").clone();
        extra["start_at"] = json!(iso(window.start));
        extra["end_at"] = json!(iso(window.end));
        if !filters.is_empty() {
            extra["queries"] = json!(filters.iter().map(V::to_string).collect::<Vec<_>>())
        }
        let mut v = self.read("analytics_list_metrics", extra).await?;
        Ok(match v["metrics"].take() {
            V::Array(rows) => rows,
            _ => Vec::new(),
        })
    }
    pub(super) async fn analytics(&self) -> Response {
        let a = self.args;
        let property = required(a, "property_id")?;
        let range = a["range"].as_str().unwrap_or("7d");
        let (step, count, interval) = match range {
            "24h" => (3600, 24, "1h"),
            "7d" => (86400, 7, "1d"),
            "30d" => (86400, 30, "1d"),
            "90d" => (86400, 90, "1d"),
            _ => return Err("range must be one of: 24h, 7d, 30d, 90d.".into()),
        };
        let panel = a["panel"].as_str().unwrap_or("overview");
        if !matches!(panel, "overview" | "agents" | "events") {
            return Err("panel must be one of: overview, agents, events.".into());
        }
        let mut f = filters(&a["filters"])?;
        let end = Utc::now();
        let start = DateTime::from_timestamp((end.timestamp() / step - count as i64 + 1) * step, 0)
            .unwrap();
        let window = Window {
            start,
            end,
            step,
            count,
        };
        let prev = Window {
            start: start - (end - start),
            end: start,
            step,
            count,
        };
        let d = self
            .read("analytics_get_property", json!({"property_id":property}))
            .await?;
        let mut details = pick(
            &d,
            "name domain type enabled $createdAt:createdAt firstAccessedAt:firstEventAt",
        );
        for (k, v) in [("name", property), ("domain", ""), ("type", "web")] {
            if string(&details[k]).is_empty() {
                details[k] = json!(v)
            }
        }
        let mut data = json!({"propertyId":property,"property":details,"panel":panel,"range":range,"interval":interval,"start":iso(start),"end":iso(end),"filters":f,"unavailable":[],"calls":1});
        if string(&d["firstAccessedAt"]).is_empty() {
            data["property"]["firstEventAt"] = V::Null;
            data["state"] = json!("install");
            return Ok(data);
        }
        data["times"] = json!(
            (0..count)
                .map(|i| iso(start + TimeDelta::seconds(i as i64 * step)))
                .collect::<Vec<_>>()
        );
        let breakdown = |dim: &str| json!({"dimensions":[dim],"limit":10});
        let series = || json!({"interval":interval});
        let traffic = || json!({"dimensions":["trafficType"]});
        let filtered = |f: &[V], attribute: &str, value: &str| {
            let mut list = f.to_vec();
            list.push(json!({"attribute":attribute,"method":"equal","values":[value]}));
            list
        };
        match panel {
            "agents" => {
                f.retain(|v| v["attribute"] != "trafficType");
                data["filters"] = json!(f);
                let human = filtered(&f, "trafficType", "human");
                let bot = filtered(&f, "trafficType", "bot");
                let (both, h, b) = tokio::try_join!(
                    self.metrics(&window, &f, traffic()),
                    self.metrics(&window, &human, series()),
                    self.metrics(&window, &bot, series())
                )?;
                data["totals"] = totals(&both, false);
                data["split"] = split(&both);
                data["series"] = json!({"humans":window.series(&h,"visitors"),"bots":window.series(&b,"visitors")});
                let (categories, names, pages) = tokio::try_join!(
                    self.metrics(&window, &bot, breakdown("botCategory")),
                    self.metrics(&window, &bot, breakdown("botName")),
                    self.metrics(&window, &bot, breakdown("page"))
                )?;
                for (field, key, records) in [
                    ("categories", "botCategory", categories),
                    ("agents", "botName", names),
                    ("pages", "page", pages),
                ] {
                    data[field] = rows(
                        &records,
                        key,
                        n(&data["split"]["bot"], "visitors"),
                        "visitors",
                    )
                }
                data["calls"] = json!(7);
            }
            "events" => {
                let named = f
                    .iter()
                    .find(|v| v["attribute"] == "eventName")
                    .map(|v| v["values"][0].clone());
                f.retain(|v| v["attribute"] != "eventName");
                let ranked = self
                    .metrics(&window, &f, json!({"dimensions":["eventName"],"limit":25}))
                    .await?;
                let event = a["event"]
                    .as_str()
                    .or_else(|| named.as_ref()?.as_str())
                    .or_else(|| {
                        ranked
                            .iter()
                            .filter_map(|r| r["value"].as_str())
                            .find(|v| !matches!(*v, "pageview" | "screen_view"))
                    });
                data["events"] = rows(&ranked, "eventName", 0, "events");
                data["event"] = json!(event);
                data["calls"] = json!(2);
                data["totals"] = json!({"events":0,"visitors":0});
                if let Some(event) = event {
                    f = filtered(&f, "eventName", event);
                    data["filters"] = json!(f);
                    let (points, props) = tokio::try_join!(
                        self.metrics(&window, &f, series()),
                        self.metrics(&window, &f, breakdown("props"))
                    )?;
                    let key = a["prop"]
                        .as_str()
                        .or_else(|| props.first()?["value"].as_str());
                    let row = ranked
                        .iter()
                        .find(|r| r["value"] == event)
                        .unwrap_or(&V::Null);
                    let values = if let Some(key) = key {
                        self.metrics(
                            &window,
                            &f,
                            json!({"dimensions":["props"],"prop_key":key,"limit":10}),
                        )
                        .await?
                    } else {
                        vec![]
                    };
                    data["totals"] = json!({"visitors":n(row,"visitors"),"events":n(row,"events"),"users":n(row,"users")});
                    data["series"] = json!({"events":window.series(&points,"events")});
                    data["props"] = rows(&props, "props", 0, "events");
                    data["prop"] = json!(key);
                    data["values"] = rows(&values, "props", n(row, "visitors"), "visitors");
                    data["calls"] = json!(if key.is_some() { 5 } else { 4 });
                }
            }
            _ => {
                let mut dim = a["dimension"].as_str().unwrap_or("channel");
                if !DIMENSIONS.split_whitespace().any(|k| k == dim) {
                    return Err("Unknown analytics dimension.".into());
                }
                let sessions = !f.iter().any(|v| {
                    let key = string(&v["attribute"]);
                    matches!(key, "page" | "eventName" | "userId") || key.starts_with("props.")
                });
                let mut unavailable = vec![];
                if matches!(dim, "entryPage" | "exitPage")
                    && (!sessions || f.iter().any(|v| v["attribute"] == "trafficType"))
                {
                    let label = if dim == "entryPage" {
                        "Entry pages"
                    } else {
                        "Exit pages"
                    };
                    unavailable.push(format!(
                        "{label} can't be combined with the current filters; showing Pages."
                    ));
                    dim = "page";
                }
                let (both, points, earlier) = tokio::try_join!(
                    self.metrics(&window, &f, traffic()),
                    self.metrics(&window, &f, series()),
                    self.metrics(&prev, &f, series())
                )?;
                let (current, prior, records) = tokio::try_join!(
                    async {
                        if sessions {
                            self.metrics(&window, &f, json!({})).await
                        } else {
                            Ok(vec![])
                        }
                    },
                    self.metrics(&prev, &f, if sessions { json!({}) } else { traffic() }),
                    self.metrics(&window, &f, breakdown(dim))
                )?;
                let mut now = totals(if sessions { &current } else { &both }, sessions);
                let mut before = totals(&prior, sessions);
                if !sessions {
                    unavailable.push("Visits, bounce rate and visit duration aren't available with a page, event, user or prop filter.".into());
                    for (dst, src) in [(&mut now, &points), (&mut before, &earlier)] {
                        dst["pageviews"] = json!(src.iter().map(|r| n(r, "pageviews")).sum::<i64>())
                    }
                } else if now["visits"].is_null() && n(&now, "visitors") > 0 {
                    unavailable.push("Visits, bounce rate and visit duration aren't available for this range yet.".into())
                }
                data["unavailable"] = json!(unavailable);
                for (key, value) in now.as_object().unwrap() {
                    data["change"][key] = match (value.as_f64(), before[key].as_f64()) {
                        (Some(a), Some(b)) => ratio(a - b, b),
                        _ => V::Null,
                    }
                }
                data["dimension"] = json!(dim);
                data["series"] = json!({"visitors":window.series(&points,"visitors"),"pageviews":window.series(&points,"pageviews"),"previousVisitors":prev.series(&earlier,"visitors")});
                data["split"] = split(&both);
                data["breakdown"] = rows(&records, dim, n(&now, "visitors"), "visitors");
                data["totals"] = now;
                data["previous"] = before;
                data["calls"] = json!(if sessions { 7 } else { 6 });
            }
        }
        data["state"] = json!(if n(&data["totals"], "visitors") > 0
            || n(&data["totals"], "events") > 0
            || !items(&data["events"]["rows"]).is_empty()
        {
            "ready"
        } else {
            "quiet"
        });
        Ok(data)
    }
}
pub(super) fn summary(data: &V) -> String {
    let mut out = format!(
        "Analytics for {} ({}) over the last {}.",
        string(&data["property"]["name"]),
        string(&data["propertyId"]),
        string(&data["range"])
    );
    if data["state"] == "install" {
        return format!(
            "{out} No event has reached this property yet. Install the tracking snippet or send an event with analytics_create_event, then show the view again."
        );
    }
    out.push_str(&format!(
        " Visitors {}, events {}.",
        n(&data["totals"], "visitors"),
        n(&data["totals"], "events")
    ));
    if data["state"] == "quiet" {
        out.push_str(" No traffic in this range.")
    }
    for v in items(&data["unavailable"]) {
        out.push(' ');
        out.push_str(string(v))
    }
    out
}
