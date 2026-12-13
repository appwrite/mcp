//! Offline documentation publisher. Retains the NumPy archive and hash contract.
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::{Arc, LazyLock},
    time::Duration,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
type Error = Box<dyn std::error::Error + Send + Sync>;
type Result<T> = std::result::Result<T, Error>;
const MODEL: &str = "text-embedding-3-small";
const DIM: usize = 1536;
#[derive(Default, Serialize, Deserialize)]
struct Page {
    path: String,
    title: String,
    description: String,
    content: String,
    hash: String,
}
#[derive(Default)]
struct Cache {
    pages: BTreeMap<String, Page>,
    vectors: HashMap<String, Vec<u8>>,
}
fn digest(data: &str) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn chunks(text: &str) -> Vec<String> {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#{1,6}\s").unwrap());
    let mut parts = vec![];
    let mut buf = String::new();
    for line in text.trim().lines() {
        if HEADING.is_match(line) && !buf.is_empty() {
            parts.push(std::mem::take(&mut buf));
        }
        buf.push_str(line);
        buf.push('\n');
    }
    parts.push(buf);
    let mut out = vec![];
    for section in parts {
        let chars = section.trim().chars().collect::<Vec<_>>();
        let mut start = 0;
        while start < chars.len() {
            let end = (start + 1500).min(chars.len());
            let chunk = chars[start..end]
                .iter()
                .collect::<String>()
                .trim()
                .to_owned();
            if !chunk.is_empty() {
                out.push(chunk);
            }
            if end == chars.len() {
                break;
            }
            start = end - 200;
        }
    }
    out
}
fn update(mut entry: Page, source: &str) -> Page {
    let mut content = source.trim();
    if let Some(front) = content.strip_prefix("---\n")
        && let Some((fields, body)) = front.split_once("\n---\n")
    {
        content = body.trim();
        for line in fields.lines() {
            let Some((k, val)) = line.split_once(':') else {
                continue;
            };
            let mut value = val.trim();
            for c in ['\'', '"'] {
                if let Some(unquoted) = value.strip_prefix(c).and_then(|s| s.strip_suffix(c)) {
                    value = unquoted;
                    break;
                }
            }
            if value.is_empty() {
                continue;
            }
            match k {
                "title" => entry.title = value.into(),
                "description" => entry.description = value.into(),
                _ => (),
            }
        }
    }
    entry.content = content.to_string();
    entry.hash = digest(&format!(
        "{}\0{}\0{}\0",
        entry.title, entry.description, entry.content
    ));
    entry
}
async fn get(client: &reqwest::Client, url: &str) -> Result<reqwest::Response> {
    for n in 0..4 {
        let response = client.get(url).send().await;
        if n == 3
            || response
                .as_ref()
                .is_ok_and(|r| !matches!(r.status().as_u16(), 429 | 500 | 502 | 503 | 504))
        {
            return Ok(response?);
        }
        let retry = response.ok().and_then(|r| {
            r.headers()
                .get("retry-after")?
                .to_str()
                .ok()?
                .parse::<u64>()
                .ok()
        });
        tokio::time::sleep(retry.map_or(Duration::from_millis(500 << n), |s| {
            Duration::from_secs(s.min(30))
        }))
        .await;
    }
    unreachable!()
}
async fn pages(client: &reqwest::Client, origin: &str) -> Result<BTreeMap<String, Page>> {
    let manifest = get(client, &format!("{origin}/docs/llms.txt"))
        .await?
        .error_for_status()?
        .text()
        .await?;
    let links = Regex::new(
        r"(?m)\[([^\]]*)\]\(https?://[^/\s)]+/(docs(?:/[^\s)]*)?)\.md\)(?::[ \t]*(.*))?$",
    )?;
    let sem = Arc::new(tokio::sync::Semaphore::new(16));
    let mut tasks = tokio::task::JoinSet::new();
    let mut seen = HashSet::new();
    for fields in links.captures_iter(&manifest) {
        let path = fields[2].trim_end_matches('/').to_owned();
        if !seen.insert(path.clone()) {
            continue;
        }
        let url = format!("{origin}/{path}.md");
        let entry = Page {
            path,
            title: fields[1].trim().into(),
            description: fields.get(3).map_or("", |s| s.as_str()).trim().into(),
            ..Default::default()
        };
        let client = client.clone();
        let sem = sem.clone();
        tasks.spawn(async move {
            let _slot = sem.acquire().await?;
            let reply = get(&client, &url).await?;
            if reply.status() == 404 {
                return Ok::<_, Error>(None);
            }
            let reply = reply.error_for_status()?;
            if reply
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                != Some("text/markdown")
            {
                return Ok(None);
            }
            let page = update(entry, &reply.text().await?.replace("\r\n", "\n"));
            Ok((!page.content.is_empty()).then_some(page))
        });
    }
    let mut out = BTreeMap::new();
    while let Some(next) = tasks.join_next().await {
        if let Some(page) = next?? {
            out.insert(page.path.clone(), page);
        }
    }
    Ok(out)
}
fn npy_data<'a>(buf: &'a [u8], kind: &str) -> Result<&'a [u8]> {
    if buf.len() < 10 || &buf[..8] != b"\x93NUMPY\x01\0" {
        return Err("invalid NPY".into());
    }
    let start = 10 + u16::from_le_bytes([buf[8], buf[9]]) as usize;
    if start > buf.len() || !std::str::from_utf8(&buf[10..start])?.contains(kind) {
        return Err("invalid NPY type".into());
    }
    Ok(&buf[start..])
}
fn previous(path: &Path) -> Result<Cache> {
    if !path.try_exists()? {
        return Ok(Cache::default());
    }
    let mut archive = ZipArchive::new(File::open(path)?)?;
    let mut meta: Value = serde_json::from_reader(archive.by_name("meta.json")?)?;
    let mut cache = Cache::default();
    for page in serde_json::from_value::<Vec<Page>>(meta["pages"].take())? {
        cache.pages.insert(page.path.clone(), page);
    }
    if meta["model"] != MODEL || meta["dimension"] != DIM {
        return Ok(cache);
    }
    let mut hashes = vec![];
    let mut data = vec![];
    archive
        .by_name("chunk_hash.npy")?
        .read_to_end(&mut hashes)?;
    archive.by_name("vectors.npy")?.read_to_end(&mut data)?;
    let hashes = npy_data(&hashes, "<U64")?;
    let data = npy_data(&data, "<f4")?;
    if hashes.len() % 256 != 0 || data.len() != hashes.len() / 256 * DIM * 4 {
        return Err("invalid cached vectors".into());
    }
    for (hash, row) in hashes
        .as_chunks::<256>()
        .0
        .iter()
        .zip(data.as_chunks::<{ DIM * 4 }>().0)
    {
        let key = hash.iter().step_by(4).map(|b| *b as char).collect();
        cache.vectors.insert(key, row.to_vec());
    }
    Ok(cache)
}
fn header(kind: &str, shape: &str) -> Result<Vec<u8>> {
    let mut s = format!("{{'descr': '{kind}', 'fortran_order': False, 'shape': ({shape}), }}");
    s.push_str(&" ".repeat(64 - (11 + s.len()) % 64));
    s.push('\n');
    let mut bytes = b"\x93NUMPY\x01\0".to_vec();
    bytes.extend(u16::try_from(s.len())?.to_le_bytes());
    bytes.extend(s.as_bytes());
    Ok(bytes)
}
async fn embed(key: &str, missing: &[(String, String)], cache: &mut Cache) -> Result<()> {
    let base = env::var("OPENAI_BASE_URL").unwrap_or_else(|_| "https://api.openai.com/v1".into());
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()?;
    let size = env::var("DOCS_EMBED_BATCH")
        .unwrap_or_else(|_| "100".into())
        .parse::<usize>()?;
    if size == 0 {
        return Err("Invalid batch size".into());
    }
    for batch in missing.chunks(size) {
        let texts = batch.iter().map(|(_, text)| text).collect::<Vec<_>>();
        let mut data = client
            .post(format!("{}/embeddings", base.trim_end_matches('/')))
            .bearer_auth(key)
            .json(&json!({"model":MODEL,"input":texts}))
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()
            .await?;
        let rows = data["data"]
            .as_array_mut()
            .ok_or("Missing embedding result")?;
        if rows.len() != batch.len() {
            return Err("Incorrect embedding batch length".into());
        }
        rows.sort_by_key(|r| r["index"].as_u64());
        for (i, (row, (hash, _))) in rows.iter_mut().zip(batch).enumerate() {
            let v = serde_json::from_value::<Vec<f32>>(row["embedding"].take())?;
            if row["index"] != i || v.len() != DIM {
                return Err("Embedding response mismatch".into());
            }
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            if !norm.is_finite() || norm == 0. {
                return Err("Invalid embedding".into());
            }
            cache.vectors.insert(
                hash.clone(),
                v.into_iter()
                    .flat_map(|x| (x / norm).to_le_bytes())
                    .collect(),
            );
        }
    }
    Ok(())
}
fn publish(
    path: &Path,
    pages: &BTreeMap<String, Page>,
    chunks: &[(i32, String)],
    cache: &Cache,
) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("No data directory")?)?;
    let mut archive = ZipWriter::new(tmp.as_file_mut());
    let options = SimpleFileOptions::default()
        .last_modified_time(zip::DateTime::default())
        .compression_method(zip::CompressionMethod::Deflated);
    let count = chunks.len();
    archive.start_file("vectors.npy", options)?;
    archive.write_all(&header("<f4", &format!("{count}, {DIM}"))?)?;
    for (_, hash) in chunks {
        archive.write_all(cache.vectors.get(hash).ok_or("Missing vector")?)?;
    }
    archive.start_file("chunk_page.npy", options)?;
    archive.write_all(&header("<i4", &format!("{count},"))?)?;
    for (id, _) in chunks {
        archive.write_all(&id.to_le_bytes())?;
    }
    archive.start_file("chunk_hash.npy", options)?;
    archive.write_all(&header("<U64", &format!("{count},"))?)?;
    for (_, hash) in chunks {
        for c in hash.chars() {
            archive.write_all(&(c as u32).to_le_bytes())?;
        }
    }
    archive.start_file("meta.json", options)?;
    serde_json::to_writer(
        &mut archive,
        &json!({"model":MODEL,"dimension":DIM,"pages":pages.values().collect::<Vec<_>>()}),
    )?;
    let file = archive.finish()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o644))?;
    }
    file.sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
#[tokio::main]
async fn main() -> Result<()> {
    let key = env::var("OPENAI_API_KEY")?;
    if key.is_empty() {
        return Err("OPENAI_API_KEY is empty".into());
    }
    let origin = env::var("DOCS_ORIGIN").unwrap_or_else(|_| "https://appwrite.io".into());
    let path = Path::new("src/mcp_server_appwrite/data/docs_index.npz");
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_file_name(".build.lock"))?;
    lock.try_lock()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()?;
    let pages = pages(&client, origin.trim_end_matches('/')).await?;
    if pages.len()
        < env::var("DOCS_MIN_PAGES")
            .unwrap_or_else(|_| "400".into())
            .parse::<usize>()?
    {
        return Err("Too few documentation pages".into());
    }
    let mut cache = previous(path)?;
    let mut missing = Vec::new();
    let mut seen = HashSet::new();
    let mut index = Vec::new();
    let mut changes = json!({"added":[],"changed":[],"removed":[]});
    for (i, p) in pages.values().enumerate() {
        for text in chunks(&p.content) {
            let h = digest(&text);
            if !cache.vectors.contains_key(&h) && seen.insert(h.clone()) {
                missing.push((h.clone(), text));
            }
            index.push((i32::try_from(i)?, h));
        }
        let group = match cache.pages.remove(&p.path) {
            None => "added",
            Some(old) if old.hash != p.hash => "changed",
            _ => continue,
        };
        changes[group]
            .as_array_mut()
            .ok_or("Invalid change group")?
            .push(json!({"path":p.path,"title":p.title}));
    }
    changes["removed"] = json!(
        cache
            .pages
            .values()
            .map(|p| json!({"path":p.path,"title":p.title}))
            .collect::<Vec<_>>()
    );
    if index.is_empty() {
        return Err("No chunks".into());
    }
    embed(&key, &missing, &mut cache).await?;
    if !missing.is_empty()
        || ["added", "changed", "removed"]
            .iter()
            .any(|k| changes[*k] != json!([]))
    {
        publish(path, &pages, &index, &cache)?;
    }
    let report = json!({"pages":pages.len(),"chunks":index.len(),"chunks_embedded":missing.len(),"chunks_reused":index.len()-missing.len(),"changes":changes});
    if let Ok(file) = env::var("DOCS_REPORT_FILE") {
        fs::write(file, serde_json::to_string_pretty(&report)?)?;
    }
    println!(
        "{} pages, {} chunks, {} embedded",
        pages.len(),
        index.len(),
        missing.len()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_index_is_reusable() -> Result<()> {
        let cache = previous(Path::new("src/mcp_server_appwrite/data/docs_index.npz"))?;
        assert!(cache.pages.len() >= 400);
        for p in cache.pages.values() {
            assert_eq!(
                update(
                    Page {
                        title: p.title.clone(),
                        description: p.description.clone(),
                        ..Default::default()
                    },
                    &p.content
                )
                .hash,
                p.hash
            );
            for text in chunks(&p.content) {
                assert!(cache.vectors.contains_key(&digest(&text)), "{}", p.path);
            }
        }
        Ok(())
    }
    #[test]
    fn deterministic_archive() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.npz");
        let page = update(Page::default(), "---\ntitle: 'Example'\n---\n# test");
        assert_eq!(page.title, "Example");
        let pages = BTreeMap::from([(String::new(), page)]);
        let hash = digest("# test");
        let mut cache = Cache::default();
        cache.vectors.insert(hash.clone(), vec![1; DIM * 4]);
        let records = [(0, hash)];
        publish(&path, &pages, &records, &cache)?;
        let first = fs::read(&path)?;
        assert_eq!(previous(&path)?.vectors, cache.vectors);
        publish(&path, &pages, &records, &cache)?;
        assert_eq!(fs::read(path)?, first);
        Ok(())
    }
}
