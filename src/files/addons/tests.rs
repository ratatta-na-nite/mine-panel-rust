use super::*;
use crate::servers::{Spec, save};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const A: &str = "0a129c6d-9493-4d2d-a727-1a43949b62ce";
const B: &str = "5e21af88-0104-4d7f-b07a-9ea7d48656d7";
const C: &str = "bb0c39f9-457f-4671-a910-130e090cf973";
const WORLD: &str = "Bedrock level";

fn server(root: &Path, edition: Edition) -> Server {
    save(
        root,
        Spec {
            java: Default::default(),
            id: "ilha".into(),
            server_name: "Ilha".into(),
            edition,
            server_type: "VANILLA".into(),
            minecraft_version: "LATEST".into(),
            port: "19132".into(),
            memory_mb: 1024,
            max_players: 10,
        },
        &Default::default(),
    )
    .unwrap()
}

fn generate(s: &Server, name: &str) -> PathBuf {
    let path = s.data_dir().join("worlds").join(name);
    fs::create_dir_all(path.join("db")).unwrap();
    fs::write(path.join("level.dat"), b"test").unwrap();
    path
}

fn pack(id: &str, module: &str) -> Vec<u8> {
    json!({"header":{"name":"Ilha","uuid":id,"version":"1.2.3"},"modules":[{"type":module}]})
        .to_string()
        .into_bytes()
}

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        out.start_file(*name, SimpleFileOptions::default()).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn install(s: &Server, files: &[(&str, &[u8])]) -> ApiResult<()> {
    let mut input = tempfile::tempfile().unwrap();
    input.write_all(&zip_bytes(files)).unwrap();
    input.rewind().unwrap();
    package::install(s, input, None)
}

fn apply(s: &Server, action: Action, id: &str, kind: Kind) -> ApiResult<()> {
    change_pack(
        s,
        Change {
            action,
            id: id.into(),
            kind,
            world: WORLD.into(),
        },
    )
}

#[test]
fn bundled_packs_use_separate_world_files_and_keep_manual_entries() {
    let temp = tempfile::tempdir().unwrap();
    let s = server(temp.path(), Edition::Bedrock);
    let nested = zip_bytes(&[("manifest.json", &pack(C, "resources"))]);
    install(
        &s,
        &[
            ("one/manifest.json", &pack(A, "script")),
            ("two/manifest.json", &pack(B, "data")),
            ("resources.mcpack", &nested),
        ],
    )
    .unwrap();
    assert_eq!(inventory(&s).unwrap().0["ready"], false);
    assert!(matches!(
        apply(&s, Action::Enable, A, Kind::Behavior),
        Err(ApiError::InvalidWorld)
    ));
    let dir = generate(&s, WORLD);
    let order = Kind::Behavior.order_file(&dir);
    let manual =
        json!({"pack_id":"f9a2d758-06f2-41ac-bdae-3b29163a095e","version":[1,0,0],"custom":true});
    fs::write(
        &order,
        json!([{"pack_id":A,"version":[1,2,3]},manual]).to_string(),
    )
    .unwrap();
    apply(&s, Action::Enable, B, Kind::Behavior).unwrap();
    apply(&s, Action::Enable, C, Kind::Resource).unwrap();
    apply(&s, Action::Up, B, Kind::Behavior).unwrap();
    let entries = references(&order).unwrap();
    assert_eq!(entries[0], json!({"pack_id":B,"version":[1,2,3]}));
    assert_eq!(entries[1], manual);
    assert_eq!(entries[2]["pack_id"], A);
    let data = inventory(&s).unwrap().0;
    let rows = data["packs"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().find(|p| p["id"] == B).unwrap()["position"], 1);
    assert_eq!(
        references(&Kind::Resource.order_file(&dir)).unwrap()[0]["pack_id"],
        C
    );
    apply(&s, Action::Down, B, Kind::Behavior).unwrap();
    assert_eq!(references(&order).unwrap()[0]["pack_id"], A);
    apply(&s, Action::Disable, B, Kind::Behavior).unwrap();
    assert_eq!(references(&order).unwrap()[1], manual);
    apply(&s, Action::Archive, B, Kind::Behavior).unwrap();
    assert_eq!(
        inventory(&s).unwrap().0["packs"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn rejects_duplicate_unsafe_and_nested_bundles_before_publication() {
    let temp = tempfile::tempdir().unwrap();
    let s = server(temp.path(), Edition::Bedrock);
    let data = pack(A, "data");
    let nested = zip_bytes(&[("part.mcpack", &zip_bytes(&[("manifest.json", &data)]))]);
    for (name, value) in [
        ("another/manifest.json", pack(&A.to_uppercase(), "data")),
        ("other/manifest.json", pack("../../outside", "data")),
        ("../manifest.json", pack(B, "data")),
        ("unsupported/manifest.json", pack(B, "world_template")),
        ("nested.zip", nested),
    ] {
        assert!(install(&s, &[("one/manifest.json", &data), (name, &value)]).is_err());
        assert!(!s.data_dir().join("behavior_packs").exists());
    }
    install(&s, &[("manifest.json", &data)]).unwrap();
    assert!(matches!(
        install(&s, &[("manifest.json", &data)]),
        Err(ApiError::FileConflict)
    ));
    let temp = tempfile::tempdir().unwrap();
    let java = server(temp.path(), Edition::Java);
    assert!(matches!(
        install(&java, &[("manifest.json", &data)]),
        Err(ApiError::Unsupported)
    ));
}

#[test]
fn restoring_missing_packs_requires_exact_current_references_and_consent() {
    let temp = tempfile::tempdir().unwrap();
    let s = server(temp.path(), Edition::Bedrock);
    let first = generate(&s, WORLD);
    let second = generate(&s, "Resort");
    let entry = json!([{"pack_id": A,"version":[1,2,3],"custom":true}]).to_string();
    let order = Kind::Behavior.order_file(&first);
    fs::write(&order, &entry).unwrap();
    let restore = |kind: &str, extra: &[u8], confirmation: Option<&str>| {
        let mut input = tempfile::tempfile().unwrap();
        input
            .write_all(&zip_bytes(&[
                ("manifest.json", &pack(A, kind)),
                ("extra", extra),
            ]))
            .unwrap();
        input.rewind().unwrap();
        package::install(&s, input, confirmation)
    };
    let Err(ApiError::AddonConfirmation { worlds, token }) = restore("data", b"a", None) else {
        panic!()
    };
    assert_eq!(worlds, [WORLD]);
    assert!(matches!(
        restore("resources", b"a", None),
        Err(ApiError::AddonMismatch)
    ));
    assert!(matches!(
        restore("data", b"b", Some(&token)),
        Err(ApiError::AddonConfirmation { .. })
    ));
    let other = Kind::Behavior.order_file(&second);
    for bad in [json!([1, 2, 4]), json!(null)] {
        fs::write(&other, json!([{"pack_id":A, "version":bad}]).to_string()).unwrap();
        assert!(matches!(
            restore("data", b"a", Some(&token)),
            Err(ApiError::AddonMismatch)
        ));
    }
    fs::write(&other, &entry).unwrap();
    let Err(ApiError::AddonConfirmation { worlds, token }) = restore("data", b"a", Some(&token))
    else {
        panic!()
    };
    assert_eq!(worlds, [WORLD, "Resort"]);
    assert!(!s.data_dir().join("behavior_packs").exists());
    restore("data", b"a", Some(&token)).unwrap();
    assert_eq!(fs::read_to_string(&order).unwrap(), entry);
    assert_eq!(fs::read_to_string(&other).unwrap(), entry);
    assert_eq!(inventory(&s).unwrap().0["packs"][0]["enabled"], true);
    assert!(matches!(
        apply(&s, Action::Archive, A, Kind::Behavior),
        Err(ApiError::AddonInUse)
    ));
}

#[test]
fn protects_other_worlds_stale_selection_malformed_files_and_links() {
    let temp = tempfile::tempdir().unwrap();
    let s = server(temp.path(), Edition::Bedrock);
    install(&s, &[("manifest.json", &pack(A, "resources"))]).unwrap();
    let first = generate(&s, WORLD);
    let other = generate(&s, "Resort");
    let order = Kind::Resource.order_file(&first);
    fs::write(&order, "malformed").unwrap();
    assert!(apply(&s, Action::Enable, A, Kind::Resource).is_err());
    assert_eq!(fs::read_to_string(&order).unwrap(), "malformed");
    fs::write(&order, "[]").unwrap();
    fs::hard_link(&order, temp.path().join("outside")).unwrap();
    assert!(matches!(
        apply(&s, Action::Enable, A, Kind::Resource),
        Err(ApiError::Protected)
    ));
    fs::remove_file(&order).unwrap();
    let selection = s.profile_path("world.txt");
    fs::write(&selection, "Resort").unwrap();
    assert!(matches!(
        apply(&s, Action::Enable, A, Kind::Resource),
        Err(ApiError::PendingVersion)
    ));
    fs::write(selection, WORLD).unwrap();
    fs::write(
        Kind::Resource.order_file(&other),
        json!([{"pack_id":A,"version":[1,2,3]}]).to_string(),
    )
    .unwrap();
    assert!(matches!(
        apply(&s, Action::Archive, A, Kind::Resource),
        Err(ApiError::AddonInUse)
    ));
}
