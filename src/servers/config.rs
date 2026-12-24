use super::*;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

// An unset field leaves the corresponding game property to the server image.
#[derive(Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Game {
    pub motd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) use_aikar_flags: Option<bool>,
    difficulty: Option<String>,
    game_mode: Option<String>,
    pub(crate) cpu_limit: Option<f64>,
    view_distance: Option<u8>,
    player_idle_timeout: Option<u16>,
    pvp: Option<bool>,
    command_block: Option<bool>,
    allow_flight: Option<bool>,
    spawn_protection: Option<u16>,
    simulation_distance: Option<u8>,
    allow_cheats: Option<bool>,
    texturepack_required: Option<bool>,
    tick_distance: Option<u8>,
    max_threads: Option<u8>,
}

impl Game {
    pub(super) fn preset(creative: bool, paper: bool) -> Self {
        Self {
            game_mode: Some(if creative { "creative" } else { "survival" }.into()),
            difficulty: Some(if creative { "peaceful" } else { "normal" }.into()),
            view_distance: Some(if paper { 8 } else { 10 }),
            use_aikar_flags: paper.then_some(true),
            ..Self::default()
        }
    }

    pub(super) fn validate(&self, edition: Edition) -> ApiResult<()> {
        let min_view = if edition == Edition::Java { 2 } else { 5 };
        if !matches!(
            self.difficulty.as_deref(),
            None | Some("peaceful" | "easy" | "normal" | "hard")
        ) || !matches!(
            self.game_mode.as_deref(),
            None | Some("survival" | "creative" | "adventure" | "spectator")
        ) || self.player_idle_timeout.is_some_and(|n| n > 1440)
            || self
                .view_distance
                .is_some_and(|n| !(min_view..=32).contains(&n))
            || self
                .cpu_limit
                .is_some_and(|n| !(0.1..=64.0).contains(&n) || (n * 10.0).fract() != 0.0)
        {
            return Err(ApiError::Invalid);
        }
        let valid = match edition {
            Edition::Java => {
                self.allow_cheats.is_none()
                    && self.texturepack_required.is_none()
                    && self.tick_distance.is_none()
                    && self.max_threads.is_none()
                    && self
                        .simulation_distance
                        .is_none_or(|n| (3..=32).contains(&n))
                    && self.spawn_protection.is_none_or(|n| n <= 256)
                    && self.motd.as_ref().is_none_or(|s| {
                        !s.trim().is_empty()
                            && s.chars().count() <= 128
                            && !s.chars().any(|c| c.is_control() || "$%".contains(c))
                    })
            }
            Edition::Bedrock => {
                self.motd.is_none()
                    && self.use_aikar_flags.is_none()
                    && self.pvp.is_none()
                    && self.allow_flight.is_none()
                    && self.command_block.is_none()
                    && self.spawn_protection.is_none()
                    && self.simulation_distance.is_none()
                    && self.game_mode.as_deref() != Some("spectator")
                    && self.tick_distance.is_none_or(|n| (4..=12).contains(&n))
                    && self.max_threads.is_none_or(|n| (1..=64).contains(&n))
            }
        };
        valid.then_some(()).ok_or(ApiError::Invalid)
    }

    pub(crate) fn apply(&self, env: &mut Value, edition: Edition) {
        let mode = if edition == Edition::Java {
            "MODE"
        } else {
            "GAMEMODE"
        };
        for (key, value) in [
            ("MOTD", self.motd.as_ref()),
            (mode, self.game_mode.as_ref()),
            ("DIFFICULTY", self.difficulty.as_ref()),
        ] {
            if let Some(value) = value {
                env[key] = json!(value);
            }
        }
        for (key, value) in [
            ("USE_AIKAR_FLAGS", self.use_aikar_flags),
            ("PVP", self.pvp),
            ("ENABLE_COMMAND_BLOCK", self.command_block),
            ("ALLOW_FLIGHT", self.allow_flight),
            ("ALLOW_CHEATS", self.allow_cheats),
            ("TEXTUREPACK_REQUIRED", self.texturepack_required),
        ] {
            if let Some(value) = value {
                env[key] = json!(value.to_string());
            }
        }
        for (key, value) in [
            ("VIEW_DISTANCE", self.view_distance.map(u16::from)),
            ("PLAYER_IDLE_TIMEOUT", self.player_idle_timeout),
            ("SPAWN_PROTECTION", self.spawn_protection),
            (
                "SIMULATION_DISTANCE",
                self.simulation_distance.map(u16::from),
            ),
            ("TICK_DISTANCE", self.tick_distance.map(u16::from)),
            ("MAX_THREADS", self.max_threads.map(u16::from)),
        ] {
            if let Some(value) = value {
                env[key] = json!(value.to_string());
            }
        }
    }
}

impl Stored {
    // Hash the base profile before an active pack substitutes its loader and version.
    pub(super) fn revision(&self) -> String {
        hex::encode(Sha256::digest(json!(self).to_string()))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Update {
    config_revision: String,
    server_name: String,
    port: String,
    memory_mb: u32,
    max_players: u16,
    game: Game,
}

impl Update {
    fn apply(&self, spec: &mut Spec) {
        spec.server_name.clone_from(&self.server_name);
        spec.port.clone_from(&self.port);
        spec.memory_mb = self.memory_mb;
        spec.max_players = self.max_players;
    }
}

pub(super) fn overlaps(servers: &Servers, id: &str, ports: &RangeInclusive<u16>) -> bool {
    servers.values().any(|s| {
        s.spec.id != id && s.ports.start() <= ports.end() && ports.start() <= s.ports.end()
    })
}

// Operation only admits admins on this route and serializes changes to this server.
pub async fn update(
    op: Operation,
    State(app): State<App>,
    Json(update): Json<Update>,
) -> ApiResult<Json<Value>> {
    let old = &op.server;
    if update.config_revision != old.config_revision {
        return Err(ApiError::PendingVersion);
    }
    update.game.validate(old.spec.edition)?;
    old.spec.java.validate_collectors(Some(&update.game))?;
    let mut spec = old.spec.clone();
    update.apply(&mut spec);
    let ports = spec.validate()?;
    let network = ports != old.ports;
    if network {
        if !old.bind_ip.is_loopback() {
            return Err(ApiError::BoundPort);
        }
        let registry = app.servers.read().await;
        if overlaps(&registry, &spec.id, &ports) {
            return Err(ApiError::ServerConflict);
        }
    }
    crate::files::disk(op, network, move |old| {
        commit(&app, old, |stored| {
            update.apply(&mut stored.config);
            stored.game = Some(update.game);
            Ok(false)
        })
    })
    .await
}

// Shared by settings, version changes and pack switches. The operation guard is
// held until both the atomic file replacement and the registry update finish.
pub(super) fn commit(
    app: &App,
    old: &Server,
    change: impl FnOnce(&mut Stored) -> ApiResult<bool>,
) -> ApiResult<Json<Value>> {
    let path = old.dir.join("server.json");
    if !crate::files::metadata(&path)?.is_some_and(|m| m.is_file()) {
        return Err(ApiError::PendingVersion);
    }
    let mut stored: Stored =
        serde_json::from_slice(&fs::read(&path)?).map_err(|_| ApiError::PendingVersion)?;
    if stored.revision() != old.config_revision {
        return Err(ApiError::PendingVersion);
    }
    let backed_up = change(&mut stored)?;
    let ports = stored.config.validate()?;
    let mut temp = NamedTempFile::new_in(&old.dir)?;
    serde_json::to_writer_pretty(&mut temp, &stored).map_err(|_| ApiError::Internal)?;
    temp.as_file().sync_all()?;
    let mut registry = app.servers.blocking_write();
    // Another operation may have claimed this range since the initial check.
    if ports != old.ports && overlaps(&registry, &old.spec.id, &ports) {
        return Err(ApiError::ServerConflict);
    }
    temp.persist(path).map_err(|e| e.error)?;
    let mut next = Server::from_stored(stored, old.dir.clone(), ports);
    next.operation = old.operation.clone();
    next.bind_ip = old.bind_ip;
    next.public_host = old.public_host.clone();
    let result = json!({"server":next.summary(),"backupCreated":backed_up});
    registry.insert(next.spec.id.clone(), Arc::new(next));
    Ok(Json(result))
}
