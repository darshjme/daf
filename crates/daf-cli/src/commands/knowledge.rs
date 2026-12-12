//! Standalone retrieval uses selectors only. Supplied paths are never opened.
use anyhow::{Result, ensure};
use clap::Args;
use daf_review::context::KnowledgeBase;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Args)]
pub struct KnowledgeArgs {
    /// Print selectors and role names only.
    #[arg(long, conflicts_with_all = ["path","topic"])]
    pub list: bool,
    /// Relevant path, extension or domain prefix, e.g. science/mechanics/ or src/main.rs.
    #[arg(long, required_unless_present_any = ["list","topic"])]
    pub path: Vec<String>,
    /// Choose a topic or exact card ID. Repeatable.
    #[arg(long)]
    pub topic: Vec<String>,
    #[arg(long, default_value = "correctness", value_parser = ["correctness", "security"])]
    pub role: String,
    /// Maximum UTF-8 bytes including reference framing.
    #[arg(long, default_value_t = 2048)]
    pub knowledge_bytes: usize,
    /// Additional trusted local card file. Repeat for more packs.
    #[arg(long)]
    pub knowledge: Vec<PathBuf>,
    /// Use only the supplied local files.
    #[arg(long, requires = "knowledge")]
    pub no_builtin: bool,
}

pub(crate) fn load(builtin: bool, sources: &[PathBuf]) -> Result<Option<KnowledgeBase>> {
    ensure!(sources.len() <= 16, "at most 16 local knowledge files");
    let mut kb = builtin.then(KnowledgeBase::built_in).transpose()?;
    for source in sources {
        let other = KnowledgeBase::load(source)?;
        if let Some(existing) = &mut kb {
            existing.merge(other)?;
        } else {
            kb = Some(other);
        }
    }
    Ok(kb)
}

pub fn exec(args: &KnowledgeArgs) -> Result<()> {
    let Some(kb) = load(!args.no_builtin, &args.knowledge)? else {
        anyhow::bail!("provide a knowledge source");
    };
    if args.list {
        println!("{}", serde_json::to_string_pretty(&kb.catalog())?);
        return Ok(());
    }
    ensure!(
        args.knowledge_bytes <= 65536,
        "knowledge budget exceeds 64 KiB"
    );
    ensure!(
        args.path.len() <= 128 && args.path.iter().all(|s| !s.is_empty() && s.len() <= 4096),
        "expected up to 128 nonempty paths of at most 4096 bytes each"
    );
    let files: BTreeMap<_, _> = args.path.iter().map(|s| (s.clone(), 1)).collect();
    kb.validate_topics(&args.topic)?;
    let selection = kb.select_for(&args.role, &files, args.knowledge_bytes, &args.topic);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "role": args.role, "selected": selection.ids, "omitted": selection.omitted,
            "bytes": selection.text.len(), "text": selection.text
        }))?
    );
    Ok(())
}
