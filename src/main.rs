use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{anyhow, bail, Context, Result};
use clap::Parser;
use tempfile::tempdir;

#[derive(Parser, Debug)]
#[command(
    name = "cr",
    version,
    about = "Clone a specific GitHub folder, file, or repository from a GitHub URL"
)]
struct Args {
    /// GitHub repository, tree, or blob URL
    url: String,

    /// Output path
    #[arg(short, long)]
    out: Option<PathBuf>,

    /// Overwrite output if it already exists
    #[arg(long)]
    force: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RepoPathKind {
    Repo,
    Tree,
    Blob,
}

#[derive(Debug)]
struct RepoSpec {
    owner: String,
    repo: String,
    git_ref: Option<String>,
    subpath: Option<PathBuf>,
    kind: RepoPathKind,
}

#[derive(Debug)]
struct ParsedBaseUrl {
    owner: String,
    repo: String,
    kind: RepoPathKind,
    tail: Vec<String>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let spec = parse_github_url(&args.url)?;
    let output_path = resolve_output_path(&spec, args.out)?;

    prepare_output_path(&output_path, args.force)?;
    print_plan(&spec, &output_path);
    run_cr(&spec, &output_path)?;

    println!("✓ done: {}", output_path.display());
    Ok(())
}

fn run_cr(spec: &RepoSpec, output_path: &Path) -> Result<()> {
    ensure_git_exists()?;

    let repo_url = format!("https://github.com/{}/{}.git", spec.owner, spec.repo);

    match spec.kind {
        RepoPathKind::Repo => {
            println!("→ cloning repository...");
            run_git_command(
                Command::new("git")
                    .args(["clone", "--depth", "1", &repo_url])
                    .arg(output_path),
                "git clone failed",
            )?;
        }
        RepoPathKind::Tree | RepoPathKind::Blob => {
            let temp = tempdir().context("failed to create temporary directory")?;
            let temp_path = temp.path();

            let git_ref = spec
                .git_ref
                .as_deref()
                .ok_or_else(|| anyhow!("missing resolved git ref"))?;

            let subpath = spec
                .subpath
                .as_ref()
                .ok_or_else(|| anyhow!("missing resolved path"))?;

            println!("→ cloning sparse repo...");
            run_git_command(
                Command::new("git")
                    .args([
                        "clone",
                        "--depth",
                        "1",
                        "--filter=blob:none",
                        "--sparse",
                        "--branch",
                        git_ref,
                        &repo_url,
                    ])
                    .arg(temp_path),
                "git clone failed",
            )?;

            println!("→ selecting requested path...");
            run_git_command(
                Command::new("git")
                    .arg("-C")
                    .arg(temp_path)
                    .args(["sparse-checkout", "set", "--no-cone"])
                    .arg(subpath),
                "git sparse-checkout failed",
            )?;

            let source_path = temp_path.join(subpath);

            if !source_path.exists() {
                bail!(
                    "requested path '{}' was not found after sparse checkout",
                    subpath.display()
                );
            }

            println!("→ copying to output...");
            match spec.kind {
                RepoPathKind::Tree => copy_dir_recursive(&source_path, output_path)?,
                RepoPathKind::Blob => copy_file_to_output(&source_path, output_path)?,
                RepoPathKind::Repo => unreachable!(),
            }

            println!("→ cleaning up temporary files...");
        }
    }

    Ok(())
}

fn ensure_git_exists() -> Result<()> {
    let output = Command::new("git")
        .arg("--version")
        .output()
        .context("git is not installed or not available in PATH")?;

    if !output.status.success() {
        bail!("git is installed but not working correctly");
    }

    Ok(())
}

fn parse_github_url(input: &str) -> Result<RepoSpec> {
    ensure_git_exists()?;

    let base = parse_base_github_url(input)?;

    match base.kind {
        RepoPathKind::Repo => Ok(RepoSpec {
            owner: base.owner,
            repo: base.repo,
            git_ref: None,
            subpath: None,
            kind: RepoPathKind::Repo,
        }),
        RepoPathKind::Tree | RepoPathKind::Blob => {
            let repo_url = format!("https://github.com/{}/{}.git", base.owner, base.repo);
            let (git_ref, subpath) = resolve_ref_and_subpath(&repo_url, &base.tail)?;

            Ok(RepoSpec {
                owner: base.owner,
                repo: base.repo,
                git_ref: Some(git_ref),
                subpath: Some(subpath),
                kind: base.kind,
            })
        }
    }
}

fn parse_base_github_url(input: &str) -> Result<ParsedBaseUrl> {
    let cleaned = clean_github_url(input);

    let prefix = "https://github.com/";
    if !cleaned.starts_with(prefix) {
        bail!("only GitHub HTTPS URLs are supported");
    }

    let rest = &cleaned[prefix.len()..];
    let parts: Vec<&str> = rest
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();

    if parts.len() < 2 {
        bail!("expected at least https://github.com/<owner>/<repo>");
    }

    let owner = parts[0].to_string();
    let repo = parts[1].trim_end_matches(".git").to_string();

    if parts.len() == 2 {
        return Ok(ParsedBaseUrl {
            owner,
            repo,
            kind: RepoPathKind::Repo,
            tail: Vec::new(),
        });
    }

    let kind = match parts[2] {
        "tree" => RepoPathKind::Tree,
        "blob" => RepoPathKind::Blob,
        _ => bail!("supported URLs are repo root, tree, and blob URLs"),
    };

    let tail: Vec<String> = parts[3..].iter().map(|s| s.to_string()).collect();

    if tail.len() < 2 {
        bail!("missing ref or path in URL");
    }

    Ok(ParsedBaseUrl {
        owner,
        repo,
        kind,
        tail,
    })
}

fn clean_github_url(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');

    let without_fragment = trimmed.split('#').next().unwrap_or(trimmed);
    let without_query = without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment);

    without_query.to_string()
}

fn resolve_ref_and_subpath(repo_url: &str, tail: &[String]) -> Result<(String, PathBuf)> {
    if tail.len() < 2 {
        bail!("missing ref or path");
    }

    for split_idx in (1..tail.len()).rev() {
        let candidate_ref = tail[..split_idx].join("/");
        let candidate_path = tail[split_idx..].join("/");

        if candidate_path.is_empty() {
            continue;
        }

        if git_ref_exists(repo_url, &candidate_ref)? {
            return Ok((candidate_ref, PathBuf::from(candidate_path)));
        }
    }

    bail!(
        "could not resolve branch or tag from URL. The ref may not exist, or the URL may be invalid"
    );
}

fn git_ref_exists(repo_url: &str, candidate_ref: &str) -> Result<bool> {
    let output = Command::new("git")
        .args(["ls-remote", "--heads", "--tags", repo_url, candidate_ref])
        .output()
        .with_context(|| format!("failed to check ref '{}'", candidate_ref))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git ls-remote failed: {}", stderr.trim());
    }

    Ok(!output.stdout.is_empty())
}

fn resolve_output_path(spec: &RepoSpec, out: Option<PathBuf>) -> Result<PathBuf> {
    match out {
        Some(path) => Ok(path),
        None => match spec.kind {
            RepoPathKind::Repo => Ok(PathBuf::from(&spec.repo)),
            RepoPathKind::Tree | RepoPathKind::Blob => {
                let subpath = spec
                    .subpath
                    .as_ref()
                    .ok_or_else(|| anyhow!("missing path for tree/blob URL"))?;

                let name = subpath
                    .file_name()
                    .ok_or_else(|| anyhow!("could not determine output name from URL path"))?;

                Ok(PathBuf::from(name))
            }
        },
    }
}

fn prepare_output_path(path: &Path, force: bool) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }

    if !force {
        bail!(
            "output path '{}' already exists. Use --force to overwrite it",
            path.display()
        );
    }

    println!("→ removing existing output...");
    if path.is_dir() {
        fs::remove_dir_all(path)
            .with_context(|| format!("failed to remove '{}'", path.display()))?;
    } else {
        fs::remove_file(path).with_context(|| format!("failed to remove '{}'", path.display()))?;
    }

    Ok(())
}

fn print_plan(spec: &RepoSpec, output_path: &Path) {
    println!("repo   : {}/{}", spec.owner, spec.repo);
    println!("kind   : {}", kind_as_str(spec.kind));

    if let Some(git_ref) = &spec.git_ref {
        println!("ref    : {}", git_ref);
    }

    if let Some(subpath) = &spec.subpath {
        println!("path   : {}", subpath.display());
    }

    println!("output : {}", output_path.display());
}

fn run_git_command(command: &mut Command, context_message: &str) -> Result<()> {
    let output = command
        .output()
        .with_context(|| context_message.to_string())?;

    if output.status.success() {
        return Ok(());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    bail!(
        "{}\nstdout: {}\nstderr: {}",
        context_message,
        stdout.trim(),
        stderr.trim()
    );
}

fn copy_dir_recursive(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        bail!("source '{}' is not a directory", from.display());
    }

    fs::create_dir_all(to).with_context(|| format!("failed to create '{}'", to.display()))?;

    for entry in
        fs::read_dir(from).with_context(|| format!("failed to read '{}'", from.display()))?
    {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src = entry.path();
        let dst = to.join(entry.file_name());

        if file_type.is_dir() {
            copy_dir_recursive(&src, &dst)?;
        } else if file_type.is_file() {
            fs::copy(&src, &dst).with_context(|| {
                format!("failed to copy '{}' to '{}'", src.display(), dst.display())
            })?;
        }
    }

    Ok(())
}

fn copy_file_to_output(from: &Path, to: &Path) -> Result<()> {
    if !from.is_file() {
        bail!("source '{}' is not a file", from.display());
    }

    if let Some(parent) = to.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create '{}'", parent.display()))?;
        }
    }

    fs::copy(from, to)
        .with_context(|| format!("failed to copy '{}' to '{}'", from.display(), to.display()))?;

    Ok(())
}

fn kind_as_str(kind: RepoPathKind) -> &'static str {
    match kind {
        RepoPathKind::Repo => "repo",
        RepoPathKind::Tree => "tree",
        RepoPathKind::Blob => "blob",
    }
}
