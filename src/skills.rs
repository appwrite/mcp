//! Keep each manifest beside the exact bytes served by resources/read.
use rmcp::model::{Skill, SkillFrontmatter, SkillResource, SkillResources};

pub const TTL_MS: u64 = 300_000;

pub struct Embedded {
    pub manifest: Skill,
    pub markdown: &'static str,
}

pub fn load() -> Result<Vec<Embedded>, Box<dyn std::error::Error>> {
    Ok(vec![
        embed(
            "skill://tablesdb-schema/SKILL.md",
            include_str!("mcp_server_appwrite/assets/skills/tablesdb-schema/SKILL.md"),
        )?,
        embed(
            "skill://create-site/SKILL.md",
            include_str!("mcp_server_appwrite/assets/skills/create-site/SKILL.md"),
        )?,
    ])
}

fn embed(uri: &str, markdown: &'static str) -> Result<Embedded, Box<dyn std::error::Error>> {
    // Bundled skills use two plain, single-line frontmatter fields.
    let mut lines = markdown.lines();
    let (Some("---"), Some(name), Some(description), Some("---")) =
        (lines.next(), lines.next(), lines.next(), lines.next())
    else {
        return Err(format!("Invalid skill frontmatter at {uri}").into());
    };
    let frontmatter = SkillFrontmatter::new(
        name.strip_prefix("name: ").ok_or("Missing skill name")?,
        description
            .strip_prefix("description: ")
            .filter(|s| !s.trim().is_empty())
            .ok_or("Missing skill description")?,
    );
    let file = SkillResource::from_bytes(uri, markdown.as_bytes());
    let manifest = Skill::new(uri, frontmatter, SkillResources::Files(vec![file]));
    manifest.validate()?;
    Ok(Embedded { manifest, markdown })
}
