#[path = "../src/menu_config.rs"]
mod menu_config;

use schemars::generate::SchemaSettings;
use serde_json::Value;
use std::{env, error::Error, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let check = match (env::args().nth(1).as_deref(), env::args().nth(2)) {
        (Some("--check"), None) => true,
        (None, None) => false,
        _ => return Err("usage: menu_schema [--check]".into()),
    };
    let schema = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/imomoe_admin/schemas/admin.schema.json");
    let mut admin: Value = serde_json::from_str(&fs::read_to_string(&schema)?)?;
    let mut settings = SchemaSettings::draft2020_12();
    settings.inline_subschemas = true;
    let mut menu = serde_json::to_value(
        settings
            .into_generator()
            .into_root_schema_for::<menu_config::Menu>(),
    )?;
    menu.as_object_mut().unwrap().remove("$schema");
    menu.as_object_mut().unwrap().remove("title");
    if admin["properties"]["menu"] == menu {
        return Ok(());
    }
    if check {
        return Err("admin.schema.json is stale; run cargo run -p imomoe-admin-plugin --example menu_schema".into());
    }
    admin["properties"]["menu"] = menu;
    fs::write(schema, serde_json::to_string_pretty(&admin)? + "\n")?;
    Ok(())
}
