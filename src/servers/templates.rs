use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    category: &'static str,
    image: &'static str,
    defaults: Spec,
    game: config::Game,
}

fn catalog() -> Vec<Template> {
    [
        (
            "survival",
            "Sobrevivência",
            Edition::Java,
            "VANILLA",
            2048,
            "Clássico",
        ),
        (
            "creative",
            "Construção livre",
            Edition::Java,
            "VANILLA",
            2048,
            "Criativo",
        ),
        (
            "paper",
            "Paper otimizado",
            Edition::Java,
            "PAPER",
            4096,
            "Plugins",
        ),
        ("fabric", "Fabric", Edition::Java, "FABRIC", 4096, "Mods"),
        ("forge", "Forge", Edition::Java, "FORGE", 6144, "Mods"),
        (
            "neoforge",
            "NeoForge",
            Edition::Java,
            "NEOFORGE",
            6144,
            "Mods",
        ),
        (
            "bedrock",
            "Bedrock Survival",
            Edition::Bedrock,
            "VANILLA",
            2048,
            "Clássico",
        ),
    ]
    .into_iter()
    .map(|(id, name, edition, kind, memory_mb, category)| {
        let defaults = Spec {
            java: Default::default(),
            id: id.into(),
            server_name: name.into(),
            edition,
            server_type: kind.into(),
            minecraft_version: "LATEST".into(),
            memory_mb,
            port: if edition == Edition::Java {
                "25565"
            } else {
                "19132"
            }
            .into(),
            max_players: 10,
        };
        Template {
            category,
            image: match edition {
                Edition::Java => version::java_image(&defaults),
                Edition::Bedrock => docker::BEDROCK_IMAGE,
            },
            defaults,
            game: config::Game::preset(id == "creative", kind == "PAPER"),
        }
    })
    .collect()
}

pub async fn list(user: User) -> ApiResult<Json<Vec<Template>>> {
    user.require("accessAllServers")?;
    Ok(Json(catalog()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Overrides {
    id: String,
    server_name: String,
    minecraft_version: Option<String>,
    #[serde(default)]
    java: version::Java,
    port: Option<String>,
    memory_mb: Option<u32>,
    max_players: Option<u16>,
}

pub async fn create(
    user: User,
    State(app): State<App>,
    Id(template): Id<String>,
    Json(input): Json<Overrides>,
) -> ApiResult<CreatedServer> {
    user.require("accessAllServers")?;
    let preset = catalog()
        .into_iter()
        .find(|t| t.defaults.id == template)
        .ok_or(ApiError::Invalid)?;
    let base = preset.defaults;
    let spec = Spec {
        id: input.id,
        java: input.java,
        server_name: input.server_name,
        minecraft_version: input.minecraft_version.unwrap_or(base.minecraft_version),
        port: input.port.unwrap_or(base.port),
        memory_mb: input.memory_mb.unwrap_or(base.memory_mb),
        max_players: input.max_players.unwrap_or(base.max_players),
        ..base
    };
    register(app, spec, Some(preset.game)).await
}
