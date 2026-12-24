use super::*;
use crate::files::{extensions, worlds::backups};

pub(crate) fn valid(version: &str, edition: Edition) -> bool {
    if version == "LATEST" {
        return true;
    }
    if version.len() > 15 {
        return false;
    }
    let parts: Vec<_> = version.split('.').collect();
    if !parts
        .iter()
        .all(|part| (1..=3).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    match edition {
        Edition::Java => (2..=3).contains(&parts.len()),
        // This panel publishes only the newer Bedrock NetherNet ports.
        Edition::Bedrock => (3..=4).contains(&parts.len()) && release(version) >= (1, 26, 50),
    }
}

fn release(version: &str) -> (u16, u16, u16) {
    let mut values = version.split('.').map(|p| p.parse().unwrap_or_default());
    (
        values.next().unwrap_or_default(),
        values.next().unwrap_or_default(),
        values.next().unwrap_or_default(),
    )
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Java {
    pub version: Option<u8>,
    pub loader_version: String,
    pub jvm_flags: String,
}

impl Java {
    pub fn automatic(&self) -> bool {
        self == &Self::default()
    }

    pub(super) fn validate(&self, spec: &Spec) -> ApiResult<()> {
        let build = &self.loader_version;
        if (spec.edition != Edition::Java && !self.automatic())
            || !matches!(self.version, None | Some(17 | 21 | 25))
            || (!build.is_empty()
                && (spec.loader_key().is_none()
                    || build.len() > 80
                    || !build.as_bytes()[0].is_ascii_digit()
                    || build.contains("..")
                    || !build
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-+_".contains(&b))))
        {
            return Err(ApiError::Invalid);
        }
        if self.jvm_flags.len() > 512
            || (!self.jvm_flags.is_empty() && !self.jvm_flags.split(' ').all(valid_flag))
        {
            return Err(ApiError::InvalidFlags);
        }
        Ok(())
    }

    // Check edits separately from loading, so a conflicting profile can still be repaired.
    pub(super) fn validate_collectors(&self, game: Option<&config::Game>) -> ApiResult<()> {
        let mut collector = game
            .is_some_and(|g| g.use_aikar_flags == Some(true))
            .then_some("-XX:+UseG1GC");
        for flag in self
            .jvm_flags
            .split(' ')
            .filter(|flag| COLLECTORS.contains(flag))
        {
            if collector
                .replace(flag)
                .is_some_and(|previous| previous != flag)
            {
                return Err(ApiError::ConflictingCollectors);
            }
        }
        Ok(())
    }
}

impl Spec {
    pub(crate) fn loader_key(&self) -> Option<&'static str> {
        match self.server_type.as_str() {
            "FABRIC" => Some("FABRIC_LOADER_VERSION"),
            "FORGE" => Some("FORGE_VERSION"),
            "NEOFORGE" => Some("NEOFORGE_VERSION"),
            _ => None,
        }
    }
}

const COLLECTORS: [&str; 3] = ["-XX:+UseG1GC", "-XX:+UseZGC", "-XX:+UseParallelGC"];

// Version editors can tune the JVM but never supply a command, agent, file or heap size.
fn valid_flag(flag: &str) -> bool {
    match flag {
        _ if COLLECTORS.contains(&flag) => true,
        "-XX:+AlwaysPreTouch"
        | "-XX:+DisableExplicitGC"
        | "-XX:+UseStringDeduplication"
        | "-XX:+ParallelRefProcEnabled"
        | "-XX:+PerfDisableSharedMem"
        | "-XX:+ExitOnOutOfMemoryError"
        | "-Dfile.encoding=UTF-8"
        | "-Djava.awt.headless=true" => true,
        _ => flag.split_once('=').is_some_and(|(key, value)| {
            let Ok(n) = value.parse::<u16>() else {
                return false;
            };
            let max = match key {
                "-XX:MaxGCPauseMillis" | "-Dfml.readTimeout" => 10000,
                "-XX:ActiveProcessorCount" | "-XX:ParallelGCThreads" | "-XX:ConcGCThreads" => 64,
                "-XX:InitiatingHeapOccupancyPercent" | "-XX:G1ReservePercent" => 100,
                _ => return false,
            };
            (1..=max).contains(&n) && n.to_string() == value
        }),
    }
}

pub(crate) fn java_image(cfg: &Spec) -> &'static str {
    match cfg.java.version {
        Some(17) => return "itzg/minecraft-server:java17",
        Some(21) => return "itzg/minecraft-server:java21",
        Some(25) => return "itzg/minecraft-server:java25",
        _ => {}
    }
    match release(&cfg.minecraft_version) {
        (1, 0..=16, _) => "itzg/minecraft-server:java8",
        (1, 17, _) => "itzg/minecraft-server:java16",
        (1, 18..=19, _) => "itzg/minecraft-server:java17",
        (1, 20, 0..=4) if cfg.server_type != "PAPER" => "itzg/minecraft-server:java17",
        (1, 20..=21, _) => "itzg/minecraft-server:java21",
        _ => "itzg/minecraft-server:latest",
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Update {
    server_type: String,
    minecraft_version: String,
    java: Option<Java>,
    config_revision: Option<String>,
    backup: bool,
    confirm: String,
}

pub async fn change(
    op: Operation,
    State(app): State<App>,
    Json(update): Json<Update>,
) -> ApiResult<Json<Value>> {
    if update.confirm != op.server.spec.id {
        return Err(ApiError::Invalid);
    }
    let mut spec = op.server.spec.clone();
    if update
        .config_revision
        .as_ref()
        .is_some_and(|r| *r != op.server.config_revision)
    {
        return Err(ApiError::PendingVersion);
    }
    if let Some(java) = update.java {
        spec.java = java;
    } else if spec.server_type != update.server_type {
        spec.java.loader_version.clear();
    }
    spec.server_type = update.server_type;
    spec.minecraft_version = update.minecraft_version;
    spec.validate()?;
    spec.java.validate_collectors(op.server.game.as_ref())?;
    crate::files::disk(op, true, move |old| {
        config::commit(&app, old, |stored| {
            if old.pack.is_some() || old.installed_neoforge.is_some() {
                if old.spec.server_type != spec.server_type
                    || old.spec.minecraft_version != spec.minecraft_version
                    || !spec.java.loader_version.is_empty()
                    || update.config_revision.is_none()
                {
                    return Err(ApiError::ActivePack);
                }
                // Keep the original server's loader and Minecraft version under the pack.
                stored.config.java.version = spec.java.version;
                stored.config.java.jvm_flags = spec.java.jvm_flags;
            } else {
                if old.spec.server_type != spec.server_type {
                    extensions::check_loader(old, &spec.server_type)?;
                }
                stored.config = spec;
            }
            Ok(update.backup && backups::before_update(old)?)
        })
    })
    .await
}

pub(crate) fn switch_pack(app: &App, old: &Server, pack: Option<Pack>) -> ApiResult<Json<Value>> {
    config::commit(app, old, |stored| {
        stored.pack = pack;
        Ok(false)
    })
}
