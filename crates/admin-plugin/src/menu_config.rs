use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Menu {
    /// Close after an action unless the player changes their connection preference.
    pub close_on_select: bool,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            close_on_select: true,
        }
    }
}
