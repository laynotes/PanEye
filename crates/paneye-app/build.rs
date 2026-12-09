#[cfg(target_os = "windows")]
fn parse_numeric_version_tuple(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim();
    let tail = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let rest = tail.strip_prefix('v').unwrap_or(tail);
    let numeric_head = rest.split('-').next().unwrap_or(rest);
    let mut parts = numeric_head.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = match parts.next() {
        Some(p) if !p.is_empty() => p.parse::<u32>().ok()?,
        _ => 0,
    };
    Some((major, minor, patch))
}

#[cfg(target_os = "windows")]
fn git_output(repo_root: &std::path::Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(repo_root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(target_os = "windows")]
fn resolve_windows_version(repo_root: &std::path::Path) -> (u32, u32, u32) {
    if let Ok(env_ver) = std::env::var("PANEYE_VERSION")
        && let Some(tuple) = parse_numeric_version_tuple(&env_ver)
    {
        return tuple;
    }

    if let Some(branch) = git_output(repo_root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .or_else(|| git_output(repo_root, &["describe", "--tags", "--exact-match"]))
    {
        if let Some(tuple) = parse_numeric_version_tuple(&branch) {
            return tuple;
        }
    }

    if let Some(refs) = git_output(
        repo_root,
        &["for-each-ref", "--points-at", "HEAD", "--format=%(refname:short)"],
    ) {
        let mut best: Option<(u32, u32, u32)> = None;
        for line in refs.lines() {
            if let Some(tuple) = parse_numeric_version_tuple(line)
                && best.is_none_or(|b| tuple > b)
            {
                best = Some(tuple);
            }
        }
        if let Some(tuple) = best {
            return tuple;
        }
    }

    if let Ok(pkg_ver) = std::env::var("CARGO_PKG_VERSION")
        && let Some(tuple) = parse_numeric_version_tuple(&pkg_ver)
    {
        return tuple;
    }

    (0, 1, 0)
}

fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let manifest_dir = std::path::PathBuf::from(
                std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR set"),
            );
            let repo_root = manifest_dir.join("..").join("..");
            let rc_file = manifest_dir.join("resources").join("paneye.rc");
            let icon_dir = repo_root.join("assets").join("icon");
            let icon_file = icon_dir.join("PanEye.ico");

            println!("cargo:rerun-if-env-changed=PANEYE_VERSION");
            println!("cargo:rerun-if-changed={}", rc_file.display());
            println!("cargo:rerun-if-changed={}", icon_file.display());

            let git_head = repo_root.join(".git").join("HEAD");
            if git_head.exists() {
                println!("cargo:rerun-if-changed={}", git_head.display());
                if let Ok(head_text) = std::fs::read_to_string(&git_head)
                    && let Some(ref_rel) = head_text.strip_prefix("ref: ").map(str::trim)
                {
                    let ref_path = repo_root.join(".git").join(ref_rel);
                    if ref_path.exists() {
                        println!("cargo:rerun-if-changed={}", ref_path.display());
                    }
                }
            }

            if icon_file.exists() {
                let (major, minor, patch) = resolve_windows_version(&repo_root);
                let rc_src = std::fs::read_to_string(&rc_file).expect("read paneye.rc");
                let rc_rendered = rc_src
                    .replace("0,1,0,0", &format!("{major},{minor},{patch},0"))
                    .replace("0.1.0.0", &format!("{major}.{minor}.{patch}.0"));
                let out_dir =
                    std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR set"));
                let out_rc = out_dir.join("paneye.rc");
                std::fs::write(&out_rc, rc_rendered).expect("write generated paneye.rc");

                embed_resource::compile(&out_rc, embed_resource::ParamsIncludeDirs([&icon_dir]))
                    .manifest_optional()
                    .expect("paneye.rc compiles cleanly");
            } else {
                println!(
                    "cargo:warning=PanEye.ico not found at {}; skipping Windows icon resource",
                    icon_file.display()
                );
            }
        }
    }
}
