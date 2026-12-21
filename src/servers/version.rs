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

pub(crate) fn java_image(cfg: &Spec) -> &'static str {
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
    spec.server_type = update.server_type;
    spec.minecraft_version = update.minecraft_version;
    spec.validate()?;
    crate::files::disk(op, true, move |old| {
        config::commit(&app, old, |stored| {
            if old.pack.is_some() || old.installed_neoforge.is_some() {
                return Err(ApiError::ActivePack);
            }
            if old.spec.server_type != spec.server_type {
                extensions::check_loader(old, &spec.server_type)?;
            }
            stored.config = spec;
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
