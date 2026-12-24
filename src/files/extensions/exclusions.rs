use super::*;
use std::collections::BTreeSet;

// The two directories are the exclusion list. Renaming a JAR changes its state
// atomically, without a second configuration file to keep in sync.
pub(super) fn check_name(name: &str) -> ApiResult<()> {
    if !valid_name(name) || name.contains([',', '#', '$', '{', '}']) {
        return Err(ApiError::InvalidExclusion);
    }
    Ok(())
}

pub(in crate::files) fn archive_mod(s: &Server, path: &Path) -> ApiResult<()> {
    let leaf = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(ApiError::Invalid)?;
    let name = leaf.strip_suffix(".disabled").unwrap_or(leaf);
    if s.pack.is_none()
        || path.parent() != Some(&s.data_dir().join("mods"))
        || !name.to_ascii_lowercase().ends_with(".jar")
        || !path.is_file()
    {
        return archive(s, path);
    }
    check_name(name)?;
    Jar {
        kind: Kind::Mod,
        name: name.into(),
    }
    .validate_name()?;
    let base = s.profile_path("archived");
    if metadata(&base)?.is_none() {
        fs::create_dir(&base)?;
    }
    let dir = resolve(&base, "mods")?;
    if !dir.exists() {
        fs::create_dir(&dir)?;
    }
    let target = dir.join(name);
    match metadata(&target)? {
        None => move_all(&[(path.to_owned(), target)]),
        // Keep the original restorable when archiving a same-name replacement.
        Some(meta) if meta.is_file() => archive(s, path),
        Some(_) => Err(ApiError::FileConflict),
    }
}

fn restore_path(s: &Server, jar: &Jar) -> ApiResult<PathBuf> {
    if s.pack.is_none() || !matches!(jar.kind, Kind::Mod) {
        return Err(ApiError::Invalid);
    }
    jar.validate_name()?;
    resolve(&s.profile_path("archived"), &format!("mods/{}", jar.name))
}

pub(super) fn restore(s: &Server, jar: &Jar) -> ApiResult<()> {
    let path = restore_path(s, jar)?;
    if !path.is_file() {
        return Err(ApiError::FileMissing);
    }
    let target = jar.install_target(s)?;
    validate_installed_jar(File::open(&path)?, &s.spec.server_type)?;
    move_all(&[(path, target)])
}

pub(super) fn list(s: &Server, out: &mut Vec<Value>) -> ApiResult<()> {
    if s.pack.is_some() {
        for (jar, _, size) in read_entries(&s.profile_path("archived"), Kind::Mod)? {
            out.push(
                json!({"name":jar.name,"kind":"mod","enabled":false,"archived":true,"size":size}),
            );
        }
    }
    Ok(())
}

fn excluded(data: &Path, archived: &Path) -> ApiResult<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for (jar, enabled, _) in read_entries(data, Kind::Mod)? {
        if !enabled {
            names.insert(jar.name);
        }
    }
    for (jar, _, _) in read_entries(archived, Kind::Mod)? {
        names.insert(jar.name);
    }
    Ok(names)
}

fn configure(env: &mut Value, names: BTreeSet<String>) -> ApiResult<()> {
    if names.is_empty() {
        return Ok(());
    }
    let mut patterns = Vec::new();
    let mut paths = Vec::new();
    for name in names {
        check_name(&name)?;
        // Only literal filenames, never user-provided regexes or Compose variables.
        patterns.push(format!(r"/^(?:mods/)?\Q{name}\E\z/"));
        paths.push(format!("mods/{name}"));
    }
    let patterns = patterns.join(",");
    if patterns.len() > 96 * 1024 {
        return Err(ApiError::InvalidExclusion);
    }
    env["MODRINTH_EXCLUDE_FILES"] = json!(patterns);
    env["MODRINTH_OVERRIDES_EXCLUSIONS"] = json!(paths.join(","));
    Ok(())
}

pub(crate) async fn apply(s: &Server, env: &mut Value) -> ApiResult<()> {
    let data = s.data_dir();
    let archive = s.profile_path("archived");
    let names = tokio::task::spawn_blocking(move || excluded(&data, &archive))
        .await
        .map_err(|_| ApiError::Internal)??;
    configure(env, names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn large_pack_jar_can_be_enabled_but_not_uploaded_individually() {
        let file = NamedTempFile::new().unwrap();
        let mut output = file.reopen().unwrap();
        // Leave a sparse prefix so the fixture does not need a large payload.
        output.seek(io::SeekFrom::Start(FILE_LIMIT)).unwrap();
        let mut zip = ZipWriter::new(output);
        zip.start_file("fabric.mod.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
        drop(zip.finish().unwrap());
        assert!(matches!(
            validate_jar(file.reopen().unwrap(), "FABRIC"),
            Err(ApiError::FileLimit)
        ));
        validate_installed_jar(file.reopen().unwrap(), "FABRIC").unwrap();
        assert!(matches!(
            validate_installed_jar(file.reopen().unwrap(), "FORGE"),
            Err(ApiError::InvalidExtension)
        ));
    }

    #[tokio::test]
    async fn exclusions_follow_the_profile_and_match_literal_jar_names() {
        let dir = tempfile::tempdir().unwrap();
        let spec = serde_json::from_value(json!({"id":"s","serverName":"s","serverType":"FABRIC",
            "edition":"JAVA","minecraftVersion":"1.21.1","port":"25565","memoryMb":2048,"maxPlayers":10})).unwrap();
        let mut s = crate::servers::save(dir.path(), spec, &Default::default()).unwrap();
        s.pack = Some(
            serde_json::from_value(json!({"id":"a".repeat(64),"loader":"FABRIC",
            "minecraft":"1.21.1","name":"Test","version":"1","files":3}))
            .unwrap(),
        );
        let dir = s.data_dir().join("mods");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("c2me+0.4.jar.disabled"), "x").unwrap();
        let active = dir.join("other.jar");
        let mut zip = ZipWriter::new(File::create(&active).unwrap());
        zip.start_file("fabric.mod.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
        drop(zip.finish().unwrap());
        fs::write(dir.join("keep.jar"), "x").unwrap();
        archive_mod(&s, &dir.join("other.jar")).unwrap();
        let mut env = json!({});
        apply(&s, &mut env).await.unwrap();
        assert_eq!(
            env["MODRINTH_EXCLUDE_FILES"],
            r"/^(?:mods/)?\Qc2me+0.4.jar\E\z/,/^(?:mods/)?\Qother.jar\E\z/"
        );
        assert_eq!(
            env["MODRINTH_OVERRIDES_EXCLUSIONS"],
            "mods/c2me+0.4.jar,mods/other.jar"
        );
        assert!(check_name("a,other.jar").is_err());
        assert!(check_name("a$VAR.jar").is_err());
        let jar = Jar {
            kind: Kind::Mod,
            name: "other.jar".into(),
        };
        let original = restore_path(&s, &jar).unwrap();
        assert!(original.is_file());
        fs::write(&active, "x").unwrap();
        archive_mod(&s, &active).unwrap();
        let trash = fs::read_dir(&s.dir)
            .unwrap()
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().starts_with(".trash-"))
            .unwrap();
        assert_eq!(fs::read(trash.path().join("other.jar")).unwrap(), b"x");
        for occupied in [&active, &dir.join("other.jar.disabled")] {
            fs::write(occupied, "keep").unwrap();
            assert!(matches!(restore(&s, &jar), Err(ApiError::FileConflict)));
            assert_eq!(fs::read(occupied).unwrap(), b"keep");
            assert!(original.is_file());
            fs::remove_file(occupied).unwrap();
        }
        restore(&s, &jar).unwrap();
        assert!(active.is_file());
        assert!(!original.exists());
        let mut env = json!({});
        apply(&s, &mut env).await.unwrap();
        assert_eq!(env["MODRINTH_OVERRIDES_EXCLUSIONS"], "mods/c2me+0.4.jar");
        s.pack.as_mut().unwrap().id = "b".repeat(64);
        let mut env = json!({});
        apply(&s, &mut env).await.unwrap();
        assert_eq!(env, json!({}));
    }
}
