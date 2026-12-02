// Generated from s2sdk.pplugin

#[allow(unused_imports)]
use super::aliases::*;
#[allow(unused_imports)]
use super::enums::*;
#[allow(unused_imports)]
use plugify::{Arr, Mat4x4, Str, Var, Vec2, Vec3, Vec4};

/// Handles the execution of a command triggered by a caller. This function processes the command, interprets its context, and handles any provided arguments.
#[allow(unused)]
pub type ConCommandCallback = unsafe extern "C" fn(i32, ConCommandContext, &Arr<Str>) -> ResultType;

/// Handles events triggered by the game event system. This function processes the event data, determines the necessary action, and optionally prevents event broadcasting.
#[allow(unused)]
pub type EventCallback = unsafe extern "C" fn(&Str, usize, bool) -> ResultType;

#[allow(unused)]
pub type MenuHandlerCallback = unsafe extern "C" fn(MenuId, MenuAction, i32, i32);

/// Called once when a client connection starts, for players (after OnClientConnect accepted them) and bots alike, right after the player_connect event and before OnClientPutInServer. Paired with OnClientSessionEnd. For clients already connected when the plugins are loaded it is called right before their OnClientPutInServer. A map change can move a player to another slot during the session, so keep per-player data by SteamID rather than by slot.
#[allow(unused)]
pub type OnClientSessionStartCallback = unsafe extern "C" fn(i32);

/// Called when a client is entering the game.
#[allow(unused)]
pub type OnClientPutInServerCallback = unsafe extern "C" fn(i32);

/// Called when a client leaves the current map, for players and bots, before the player_disconnect event. Paired with OnClientPutInServer: a player staying through a map change gets it too, with the reason NETWORK_DISCONNECT_SHUTDOWN. It can also come without OnClientPutInServer if the client leaves before entering the game. Use OnClientSessionEnd for the end of the connection. The controller and pawn are unavailable once the callbacks return.
#[allow(unused)]
pub type OnClientDisconnectCallback = unsafe extern "C" fn(i32, NetworkDisconnectionReason);

/// Called when a client connection really ends, for players and bots. Paired with OnClientSessionStart: unlike OnClientDisconnect it does not fire for a player staying through a map change, or when the plugins are unloaded. With extra addons a client really reconnects on a map change, so it fires with the reason NETWORK_DISCONNECT_LOOPDEACTIVATE and a new session starts. The SteamID, language and other client data are still available and are reset once the callbacks return; the controller and pawn are not, the client has already left the map.
#[allow(unused)]
pub type OnClientSessionEndCallback = unsafe extern "C" fn(i32, NetworkDisconnectionReason);

/// Called when a client receives an auth ID.
#[allow(unused)]
pub type OnClientAuthenticatedCallback = unsafe extern "C" fn(i32, u64);

/// Called when when an entity is destroyed.
#[allow(unused)]
pub type OnEntityDeletedCallback = unsafe extern "C" fn(i32);

/// Called on every map end.
#[allow(unused)]
pub type OnMapEndCallback = unsafe extern "C" fn();

/// Called before every server frame. Note that you should avoid doing expensive computations or declaring large local arrays.
#[allow(unused)]
pub type OnGameFrameCallback = unsafe extern "C" fn(bool, bool, bool);
