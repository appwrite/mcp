//! Read the shipped NumPy index directly. Never parse pickles.
use super::*;
use std::io::{Cursor, Read};
struct Index {
    vectors: Vec<f32>,
    pages: Vec<V>,
    ids: Vec<usize>,
    width: usize,
}
pub struct Docs {
    client: reqwest::Client,
    key: String,
    endpoint: String,
    index: tokio::sync::OnceCell<Arc<Index>>,
    min: f32,
    limit: usize,
}
type ErrBox = Box<dyn std::error::Error>;
fn npy(bytes: &[u8], kind: &str) -> Result<usize, ErrBox> {
    if !bytes.starts_with(b"\x93NUMPY\x01\x00") || bytes.len() < 10 {
        return Err("Unsupported NPY version".into());
    }
    let n = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    let header = std::str::from_utf8(bytes.get(10..10 + n).ok_or("Malformed NPY header")?)?;
    if !header.contains(kind)
        || !header.contains("'fortran_order': False")
        || !(bytes.len() - 10 - n).is_multiple_of(4)
    {
        return Err("Invalid array type".into());
    }
    Ok(10 + n)
}
fn numbers<T>(
    bytes: Vec<u8>,
    kind: &str,
    convert: impl Fn([u8; 4]) -> T,
) -> Result<Vec<T>, ErrBox> {
    let start = npy(&bytes, kind)?;
    Ok(bytes[start..]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(convert)
        .collect())
}
impl Index {
    fn parse(bytes: &[u8]) -> Result<Self, ErrBox> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        let mut read = |name: &str| -> Result<Vec<u8>, ErrBox> {
            let mut buf = Vec::new();
            zip.by_name(name)?.read_to_end(&mut buf)?;
            Ok(buf)
        };
        let mut meta: V = serde_json::from_slice(&read("meta.json")?)?;
        let pages: Vec<V> = serde_json::from_value(meta["pages"].take())?;
        let ids = numbers(read("chunk_page.npy")?, "<i4", i32::from_le_bytes)?
            .into_iter()
            .map(usize::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let vectors = numbers(read("vectors.npy")?, "<f4", f32::from_le_bytes)?;
        if ids.is_empty()
            || ids.iter().any(|id| *id >= pages.len())
            || vectors.is_empty()
            || !vectors.len().is_multiple_of(ids.len())
        {
            return Err("Invalid docs index".into());
        }
        let width = vectors.len() / ids.len();
        Ok(Self {
            vectors,
            pages,
            ids,
            width,
        })
    }
    fn rank(&self, mut emb: Vec<f32>, min: f32, limit: usize) -> Result<Vec<V>, String> {
        if self.width != emb.len() {
            return Err("Invalid embedding dimensions".into());
        }
        let norm = emb.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm == 0.0 {
            return Ok(vec![]);
        }
        emb.iter_mut().for_each(|x| *x /= norm);
        let mut scores = self
            .vectors
            .chunks_exact(self.width)
            .enumerate()
            .map(|(i, row)| {
                // Independent lanes let LLVM vectorize without reassociating sums.
                let mut lanes = [0f32; 8];
                let width = row.len() / 8 * 8;
                for (left, right) in row.as_chunks::<8>().0.iter().zip(emb.as_chunks::<8>().0) {
                    for k in 0..8 {
                        lanes[k] += left[k] * right[k];
                    }
                }
                for k in width..row.len() {
                    lanes[k - width] += row[k] * emb[k];
                }
                (i, lanes.into_iter().sum::<f32>())
            })
            .collect::<Vec<_>>();
        let cmp = |x: &(usize, f32), y: &(usize, f32)| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0));
        if scores.len() > limit {
            scores.select_nth_unstable_by(limit, cmp);
            scores.truncate(limit);
        }
        scores.sort_unstable_by(cmp);
        let mut seen = HashSet::new();
        Ok(scores.into_iter().take(limit).filter_map(|(i,score)|{
            let id=self.ids[i];if score<min||!seen.insert(id){return None}
            let page=&self.pages[id];
            Some(json!({"path":page["path"],"title":page["title"],"description":page["description"],"score":(score as f64*1000.).round_ties_even()/1000.,"content":page["content"]}))
        }).collect())
    }
}
impl Docs {
    pub fn load() -> Result<Option<Self>, ErrBox> {
        let key = env::var("OPENAI_API_KEY").unwrap_or_default();
        if key.is_empty() {
            return Ok(None);
        }
        #[cfg(feature = "embedded-docs")]
        let index = tokio::sync::OnceCell::new_with(Some(Arc::new(Index::parse(include_bytes!(
            "mcp_server_appwrite/data/docs_index.npz"
        ))?)));
        #[cfg(not(feature = "embedded-docs"))]
        let index = tokio::sync::OnceCell::new();
        let base =
            env::var("OPENAI_BASE_URL").unwrap_or_else(|_| "https://api.openai.com/v1".into());
        Ok(Some(Self {
            key,
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(60))
                .build()?,
            endpoint: format!("{}/embeddings", base.trim_end_matches('/')),
            index,
            limit: env::var("DOCS_SEARCH_LIMIT")
                .unwrap_or_else(|_| "5".into())
                .parse()?,
            min: env::var("DOCS_SEARCH_MIN_SCORE")
                .unwrap_or_else(|_| "0.25".into())
                .parse()?,
        }))
    }
    /// Wheels leave the index out: it was most of their size, and few local servers search the docs.
    async fn download(&self) -> Result<Arc<Index>, String> {
        let failure = "Documentation index download failed. Check outbound connectivity to raw.githubusercontent.com, then retry.";
        let tag = option_env!("PACKAGE_VERSION").map_or("main".into(), |v| format!("v{v}"));
        let bytes = self
            .client
            .get(format!("https://raw.githubusercontent.com/appwrite/mcp/{tag}/src/mcp_server_appwrite/data/docs_index.npz"))
            .timeout(std::time::Duration::from_secs(300))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| failure)?
            .bytes()
            .await
            .map_err(|_| failure)?;
        tokio::task::spawn_blocking(move || {
            Index::parse(&bytes)
                .map(Arc::new)
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|_| failure)?
    }
    pub async fn find(&self, a: &V) -> Response {
        let q = a["query"].as_str().ok_or("query must be a string.")?;
        if q.chars().count() > 500 {
            return Err("query must be at most 500 characters long.".into());
        }
        let q = q.trim();
        if q.chars().count() < 3 {
            return Err("query must be at least 3 characters long.".into());
        }
        let limit = catalog::limit(&a["limit"], self.limit, 10)?;
        let idx = self
            .index
            .get_or_try_init(|| self.download())
            .await?
            .clone();
        let failure = "Documentation search embedding request failed. Check OPENAI_API_KEY and outbound connectivity to OpenAI.";
        let mut body: V = self
            .client
            .post(&self.endpoint)
            .bearer_auth(&self.key)
            .json(&json!({"model":"text-embedding-3-small","input":q}))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| failure)?
            .json()
            .await
            .map_err(|_| failure)?;
        let vector = serde_json::from_value(
            body.get_mut("data")
                .and_then(|d| d.get_mut(0))
                .and_then(|v| v.get_mut("embedding"))
                .ok_or(failure)?
                .take(),
        )
        .map_err(|_| failure)?;
        let min = self.min;
        let results = tokio::task::spawn_blocking(move || idx.rank(vector, min, limit))
            .await
            .map_err(|_| failure)??;
        Ok(json!({"query":q,"results":results}))
    }
}
