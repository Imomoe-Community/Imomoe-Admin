use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MenuBackend {
    #[default]
    Auto,
    Chat,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Menu {
    /// Auto uses the mouse only after the player confirms mounted UI assets with !admin hud.
    /// Chat always uses digits.
    pub backend: MenuBackend,
}
