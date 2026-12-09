use anyhow::{Context, Result, bail};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

pub use crate::engine::Engine;

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    // MacTeX installs here but GUI-launched shells often lack it in PATH.
    dirs.push("/Library/TeX/texbin".into());
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    dirs.into_iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// pdflatex first: with a precompiled preamble it compiles in a fraction of
/// the time of the Unicode engines, which are used when the text needs them.
const AUTO_ORDER: [Engine; 4] = [
    Engine::Pdflatex,
    Engine::Xelatex,
    Engine::Lualatex,
    Engine::Tectonic,
];

/// Engines installed on this machine, in preference order.
pub fn available_engines() -> Vec<Engine> {
    AUTO_ORDER
        .into_iter()
        .filter(|e| find_in_path(e.binary()).is_some())
        .collect()
}

pub fn has_pandoc() -> bool {
    find_in_path("pandoc").is_some()
}

/// Characters pdflatex (utf8 + T1 + TS1) typesets without extra packages.
/// The first argument of `\tablrsym{c}{cmd}` is never typeset by pdfLaTeX.
fn pdflatex_can_set(tex: &str) -> bool {
    static SYM: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let sym = SYM.get_or_init(|| regex::Regex::new(r"\\tablrsym\{[^}]\}").unwrap());
    let tex = sym.replace_all(tex, "");
    tex.chars().all(|c| {
        (matches!(c as u32, 0x09 | 0x0A | 0x0D | 0x20..=0x7E | 0xA0..=0x17F)
            && !crate::render::PDFTEX_UNSET.contains(&c))
            || "‘’‚“”„–—†‡•…‰‹›€™".contains(c)
    })
}

fn run(cmd: &mut Command, log: Option<&Path>) -> Result<()> {
    let out = cmd
        .output()
        .with_context(|| format!("running {:?}", cmd.get_program()))?;
    if out.status.success() {
        return Ok(());
    }
    let mut msg = String::from_utf8_lossy(&out.stdout).to_string();
    msg.push_str(&String::from_utf8_lossy(&out.stderr));
    if let Some(l) = log.and_then(|l| std::fs::read_to_string(l).ok()) {
        msg = l;
    }
    // LaTeX logs are long; errors are near the end.
    let tail: Vec<&str> = msg.lines().rev().take(30).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    bail!(
        "{:?} failed ({}):\n{}",
        cmd.get_program(),
        out.status,
        tail.join("\n")
    )
}

// ---------------------------------------------------------------- caches

fn hash(parts: &[&[u8]]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts {
        p.hash(&mut h);
    }
    h.finish()
}

/// Recently compiled PDFs, so re-rendering an unchanged table is instant.
type CachedPdf = (u64, Engine, Arc<Vec<u8>>);
static PDF_CACHE: Mutex<Vec<CachedPdf>> = Mutex::new(Vec::new());
const PDF_CACHE_ENTRIES: usize = 48;

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("TABLR_CACHE_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(|d| PathBuf::from(d).join("tablr")))
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("HOME")?);
            Some(if cfg!(target_os = "macos") {
                home.join("Library/Caches/tablr")
            } else {
                home.join(".cache/tablr")
            })
        })
        .unwrap_or_else(|| std::env::temp_dir().join("tablr-cache"));
    let dir = base.join("formats");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// A pdflatex format with this document's preamble already loaded, built once
/// per distinct preamble and reused. Loading acmart and its packages is most
/// of a compile, so this is what makes PDFs fast. Returns the path without `.fmt`.
fn preamble_format(bin: &Path, tex: &str) -> Option<PathBuf> {
    let preamble = &tex[..tex.find("\\begin{document}")?];
    let stamp = std::fs::metadata(bin)
        .and_then(|m| m.modified())
        .map(|t| format!("{t:?}"))
        .unwrap_or_default();
    let key = hash(&[
        preamble.as_bytes(),
        bin.as_os_str().as_encoded_bytes(),
        stamp.as_bytes(),
        b"tablr-fmt-1",
    ]);
    let dir = cache_dir()?;
    let stem = format!("pre-{key:016x}");
    if dir.join(format!("{stem}.fmt")).is_file() {
        return Some(dir.join(stem));
    }
    // mylatexformat dumps everything up to \begin{document}.
    let work = tempfile::tempdir().ok()?;
    std::fs::write(work.path().join("pre.tex"), tex).ok()?;
    let ok = Command::new(bin)
        .args(["-ini", "-interaction=nonstopmode", "-halt-on-error"])
        .arg(format!("-jobname={stem}"))
        .args(["&pdflatex", "mylatexformat.ltx", "pre.tex"])
        .current_dir(work.path())
        .output()
        .ok()?
        .status
        .success();
    if !ok {
        return None;
    }
    // Copy under a temporary name, then rename: a concurrent compile never
    // sees a half-written format.
    let tmp = dir.join(format!("{stem}.{}.tmp", std::process::id()));
    std::fs::copy(work.path().join(format!("{stem}.fmt")), &tmp).ok()?;
    std::fs::rename(&tmp, dir.join(format!("{stem}.fmt"))).ok()?;
    Some(dir.join(stem))
}

// ---------------------------------------------------------------- compile

/// Compile a standalone LaTeX document to PDF bytes.
pub fn latex_to_pdf(tex: &str, engine: Option<Engine>) -> Result<(Vec<u8>, Engine)> {
    let key = hash(&[tex.as_bytes(), format!("{engine:?}").as_bytes()]);
    {
        let mut cache = PDF_CACHE.lock().unwrap();
        if let Some(pos) = cache.iter().position(|(k, _, _)| *k == key) {
            let hit = cache.remove(pos);
            let out = (hit.2.as_ref().clone(), hit.1);
            cache.push(hit);
            return Ok(out);
        }
    }

    let candidates: Vec<Engine> = match engine {
        Some(e) => vec![e],
        None => AUTO_ORDER
            .into_iter()
            .filter(|e| *e != Engine::Pdflatex || pdflatex_can_set(tex))
            .collect(),
    };
    let mut tried = Vec::new();
    for e in candidates {
        let Some(bin) = find_in_path(e.binary()) else {
            tried.push(e.binary());
            continue;
        };
        match compile(tex, e, &bin) {
            Ok(pdf) => {
                let mut cache = PDF_CACHE.lock().unwrap();
                cache.push((key, e, Arc::new(pdf.clone())));
                if cache.len() > PDF_CACHE_ENTRIES {
                    cache.remove(0);
                }
                return Ok((pdf, e));
            }
            // A character pdflatex can't set: let a Unicode engine have a go.
            Err(err)
                if engine.is_none()
                    && e == Engine::Pdflatex
                    && format!("{err:#}").contains("Unicode character") =>
            {
                tried.push(e.binary());
            }
            Err(err) => return Err(err),
        }
    }
    match engine {
        Some(e) => bail!("PDF engine '{}' not found in PATH", e.binary()),
        None => bail!(
            "no usable LaTeX engine found (tried {}).\n\
             Install one, e.g. `brew install tectonic` or MacTeX/TeX Live.",
            tried.join(", ")
        ),
    }
}

fn compile(tex: &str, engine: Engine, bin: &Path) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("table.tex");
    std::fs::write(&src, tex)?;

    if engine == Engine::Tectonic {
        run(
            Command::new(bin)
                .arg("--chatter=minimal")
                .arg("--outdir")
                .arg(dir.path())
                .arg(&src),
            None,
        )?;
        return std::fs::read(dir.path().join("table.pdf")).context("reading compiled PDF");
    }

    let fmt = if engine == Engine::Pdflatex {
        preamble_format(bin, tex)
    } else {
        None
    };
    // Seed the page count a first pass lacks. acmart's totpages adds a
    // placeholder page only when the recorded count exceeds the real one, so
    // a seed of 1 is always safe and every compile is a single pass (unless a
    // long table has more rows than one longtable chunk).
    let aux = dir.path().join("table.aux");
    std::fs::write(
        &aux,
        "\\relax\n\\newlabel{TotPages}{{1}{1}{}{page.1}{}}\n\\gdef \\@abspage@last{1}\n",
    )?;
    let log = dir.path().join("table.log");
    for _ in 0..3 {
        let mut cmd = Command::new(bin);
        if let Some(f) = &fmt {
            cmd.arg(format!("-fmt={}", f.display()));
        }
        run(
            cmd.arg("-interaction=nonstopmode")
                .arg("-halt-on-error")
                .arg("table.tex")
                .current_dir(dir.path()),
            Some(&log),
        )?;
        let log_text = std::fs::read_to_string(&log).unwrap_or_default();
        // Long tables are set as one chunk (LTchunksize), so their widths
        // are final in the first pass unless they have more rows than that.
        let many_rows = tex.matches("\\\\\n").count() > 1900;
        // "Label(s) may have changed" is ignored: the only labels whose values
        // move are the page counters, and tablr documents never print or \ref them.
        let rerun = many_rows && log_text.contains("Table widths have changed");
        if !rerun {
            break;
        }
    }
    std::fs::read(dir.path().join("table.pdf")).context("reading compiled PDF")
}

/// Read a file from the TeX Live installation by name (as `kpsewhich` finds
/// it). Only plain file names are accepted, and the result must lie inside
/// the TeX trees: this only ever hands out TeX Live's own files.
pub fn tex_file(name: &str) -> Option<Vec<u8>> {
    if name.is_empty()
        || name.starts_with('.')
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c))
    {
        return None;
    }
    let path = tex_path(name)?;
    std::fs::read(path).ok()
}

/// Where a TeX Live file lives. File names unique in TeX Live's `ls-R`
/// databases resolve from an in-memory index (fast enough to serve the
/// hundreds of files a LaTeX run reads); ambiguous ones ask `kpsewhich`,
/// which applies TeX's own search rules. Results are remembered.
fn tex_path(name: &str) -> Option<PathBuf> {
    static MEMO: Mutex<Option<std::collections::HashMap<String, Option<PathBuf>>>> =
        Mutex::new(None);
    if let Some(hit) = MEMO.lock().unwrap().get_or_insert_default().get(name) {
        return hit.clone();
    }
    let kpsewhich = find_in_path("kpsewhich")?;
    let roots = tex_roots(&kpsewhich);
    let found = match tex_index(&roots).get(name).map(Vec::as_slice) {
        None | Some([]) => None,
        Some([only]) => Some(only.clone()),
        Some(_) => kpsewhich_path(&kpsewhich, name),
    }
    // Inside a TeX tree as TeX Live lists it. Distributions (e.g. Debian)
    // symlink many font files to /usr/share/fonts, so the link's location is
    // what counts; it is then read through.
    .filter(|p| {
        !p.components().any(|c| c == std::path::Component::ParentDir)
            && roots.iter().any(|r| p.starts_with(r))
            && p.is_file()
    });
    MEMO.lock()
        .unwrap()
        .get_or_insert_default()
        .insert(name.to_string(), found.clone());
    found
}

/// Ask kpsewhich, from an empty directory so nothing local is found.
fn kpsewhich_path(kpsewhich: &Path, name: &str) -> Option<PathBuf> {
    let empty = tempfile::tempdir().ok()?;
    let out = Command::new(kpsewhich)
        .arg(name)
        .current_dir(empty.path())
        .output()
        .ok()?;
    let p = String::from_utf8(out.stdout).ok()?;
    let p = p.trim();
    (!p.is_empty()).then(|| PathBuf::from(p))
}

/// File name -> every path with that name, from the trees' `ls-R` databases.
fn tex_index(roots: &[PathBuf]) -> &'static std::collections::HashMap<String, Vec<PathBuf>> {
    static INDEX: std::sync::OnceLock<std::collections::HashMap<String, Vec<PathBuf>>> =
        std::sync::OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index: std::collections::HashMap<String, Vec<PathBuf>> = Default::default();
        // Each tree once (roots lists trees both as configured and resolved).
        let mut seen = std::collections::HashSet::new();
        for root in roots {
            if !seen.insert(root.canonicalize().unwrap_or_else(|_| root.clone())) {
                continue;
            }
            let Ok(ls_r) = std::fs::read_to_string(root.join("ls-R")) else {
                continue;
            };
            let mut dir = root.clone();
            for line in ls_r.lines() {
                if let Some(d) = line.strip_suffix(':') {
                    dir = root.join(d.trim_start_matches("./"));
                } else if !line.is_empty() && !line.starts_with('%') {
                    let paths = index.entry(line.to_string()).or_default();
                    let p = dir.join(line);
                    if !paths.contains(&p) {
                        paths.push(p);
                    }
                }
            }
        }
        index
    })
}

/// Canonical TeX tree roots (TEXMFDIST and friends).
fn tex_roots(kpsewhich: &Path) -> Vec<PathBuf> {
    static ROOTS: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
    ROOTS
        .get_or_init(|| {
            let mut roots = Vec::new();
            for v in [
                "TEXMFDIST",
                "TEXMFMAIN",
                "TEXMFLOCAL",
                "TEXMFSYSVAR",
                "TEXMFSYSCONFIG",
            ] {
                let Some(raw) = Command::new(kpsewhich)
                    .arg(format!("-var-value={v}"))
                    .output()
                    .ok()
                    .and_then(|o| String::from_utf8(o.stdout).ok())
                    .map(|p| PathBuf::from(p.trim()))
                    .filter(|p| p.is_absolute())
                else {
                    continue;
                };
                // Both as configured and resolved: paths may come either way.
                if let Ok(canonical) = raw.canonicalize() {
                    roots.push(canonical);
                }
                roots.push(raw);
            }
            roots
        })
        .clone()
}

/// Build the preamble formats for these documents ahead of time, so the first
/// PDF a user asks for is already fast.
pub fn prewarm(docs: Vec<String>) {
    let Some(bin) = find_in_path(Engine::Pdflatex.binary()) else {
        return;
    };
    for tex in docs {
        let _ = preamble_format(&bin, &tex);
    }
}

/// Convert Markdown to a LaTeX fragment with pandoc. The caller wraps it in a
/// document (so the `--template` applies to both PDF paths) and compiles it.
pub fn markdown_to_latex(md: &str) -> Result<String> {
    let pandoc = find_in_path("pandoc").context(
        "pandoc not found in PATH (install with `brew install pandoc`), or use --pdf-via latex",
    )?;
    let mut child = Command::new(pandoc)
        .args(["--from=markdown", "--to=latex"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("running pandoc")?;
    child.stdin.take().unwrap().write_all(md.as_bytes())?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!("pandoc failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8(out.stdout)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_tex_live_names_are_served() {
        for bad in [
            "",
            ".hidden",
            "../etc/passwd",
            "a/b.sty",
            "x;rm",
            "passwd\n",
        ] {
            assert!(tex_file(bad).is_none(), "{bad:?}");
        }
        // Not a TeX Live file, even if it exists elsewhere.
        assert!(tex_file("passwd").is_none());
    }
}
