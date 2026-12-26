use crate::{imomoe_native_base as native, permissions as perm, s2sdk as sdk};
use imomoe_admin_core::{
    command::COMMANDS,
    target::{Actor, Player, Team, individual_steam_id},
};
use plugify::{Str, StrView};
use std::{collections::BTreeSet, sync::LazyLock};

pub fn online(slot: i32) -> bool {
    (0..sdk::GetMaxClients()).contains(&slot)
        && sdk::IsClientInGame(slot)
        && !sdk::IsClientSourceTV(slot)
}

pub fn account(slot: i32) -> Option<u64> {
    if !online(slot) {
        return None;
    }
    connected_account(slot)
}

pub fn connected_account(slot: i32) -> Option<u64> {
    if !(0..sdk::GetMaxClients()).contains(&slot)
        || !sdk::IsClientConnected(slot)
        || sdk::IsFakeClient(slot)
        || !sdk::IsClientAuthorized(slot)
    {
        return None;
    }
    individual_steam_id(sdk::GetClientSteamID64(slot))
}

pub fn actor_id(actor: Actor) -> Option<u64> {
    match actor {
        Actor::Console => None,
        Actor::Player(slot) => account(slot),
    }
}

pub fn allowed(actor: Actor, node: &str) -> bool {
    actor == Actor::Console || actor_id(actor).is_some_and(|id| account_allowed(id, node))
}

pub fn account_allowed(id: u64, node: &str) -> bool {
    perm::HasPermission(id, &Str::from_str(node)) == perm::Status::Allow
}

pub fn admin_permissions(id: u64) -> impl Iterator<Item = &'static str> {
    static NODES: LazyLock<BTreeSet<&str>> = LazyLock::new(|| {
        COMMANDS
            .iter()
            .flat_map(|cmd| cmd.permissions.iter().copied())
            .collect()
    });
    NODES
        .iter()
        .copied()
        .filter(move |node| account_allowed(id, node))
}

pub fn can_affect(actor: Actor, target: Option<u64>, bot: bool) -> bool {
    actor == Actor::Console
        || actor_id(actor).is_some_and(|id| {
            bot || target
                .is_some_and(|target| perm::CanAffectUser(id, target) == perm::Status::Allow)
        })
}

/// An unloaded account is not equivalent to an account with no immunity.
pub fn offline_access(actor: Actor, id: u64) -> Result<bool, &'static str> {
    if actor == Actor::Console {
        return Ok(true);
    }
    let Some(admin) = actor_id(actor) else {
        return Ok(false);
    };
    match perm::CanAffectUser(admin, id) {
        perm::Status::Allow => Ok(true),
        perm::Status::TargetUserNotFound => {
            let plugin = plugify::PLUGIN.get().ok_or("permissions_unavailable")?;
            let status = perm::LoadUser(plugin.id as i64, id, &Str::new(), true, false);
            if !matches!(
                status,
                perm::Status::Success | perm::Status::UserAlreadyExist
            ) {
                return Err("permissions_unavailable");
            }
            match perm::CanAffectUser(admin, id) {
                perm::Status::Allow => Ok(true),
                perm::Status::TargetUserNotFound => Err("permissions_loading"),
                _ => Ok(false),
            }
        }
        _ => Ok(false),
    }
}

pub fn players() -> Vec<Player> {
    (0..sdk::GetMaxClients()).filter_map(player).collect()
}

fn player(slot: i32) -> Option<Player> {
    online(slot).then(|| Player {
        slot,
        user_id: native::GetClientUserID(slot),
        steam_id: connected_account(slot),
        name: player_name(slot),
        team: match sdk::GetClientTeam(slot) {
            sdk::CSTeam::None => Team::Unassigned,
            sdk::CSTeam::Spectator => Team::Spectator,
            sdk::CSTeam::T => Team::Terrorist,
            sdk::CSTeam::CT => Team::CounterTerrorist,
        },
        alive: sdk::IsClientAlive(slot),
        bot: sdk::IsFakeClient(slot),
    })
}

pub fn selected_player(shown: &Player) -> Option<Player> {
    player(shown.slot).filter(|p| {
        p.user_id == shown.user_id && p.steam_id == shown.steam_id && p.bot == shown.bot
    })
}

pub fn connected_slot(id: u64) -> Option<i32> {
    (0..sdk::GetMaxClients()).find(|&slot| connected_account(slot) == Some(id))
}

pub fn clean(message: &str) -> String {
    message
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}

pub fn player_name(slot: i32) -> String {
    clean(sdk::GetClientName(slot).as_str())
}

pub fn pawn(slot: i32) -> Option<i32> {
    let address = sdk::GetClientPawn(slot);
    if address == 0 {
        return None;
    }
    let handle = sdk::EntPointerToEntHandle(address);
    sdk::IsValidEntHandle(handle).then_some(handle)
}

pub fn kick(slot: i32, message: &str) {
    sdk::KickClient(
        slot,
        sdk::NetworkDisconnectionReason::Kicked,
        &Str::from_str(message),
    );
}

pub fn phrase_language(actor: Actor) -> Str {
    match actor {
        Actor::Player(slot) if online(slot) => sdk::GetClientLanguageCode(slot),
        _ => Str::from_str("en"),
    }
}

pub fn send(actor: Actor, message: &str) {
    match actor {
        Actor::Console => sdk::PrintToServer(&Str::from_str(message)),
        Actor::Player(slot) if online(slot) => sdk::PrintToChat(slot, &Str::from_str(message)),
        Actor::Player(_) => {}
    }
}

pub fn community_send(actor: Actor, text: &str) {
    match actor {
        Actor::Console => send(actor, text),
        Actor::Player(slot) if online(slot) => community_chat(std::iter::once(slot), text),
        Actor::Player(_) => {}
    }
}

pub fn community_broadcast(text: &str) {
    community_chat(
        (0..sdk::GetMaxClients()).filter(|&slot| account(slot).is_some()),
        text,
    );
}

fn chat_prefix_loaded() -> bool {
    #[cfg(test)]
    {
        true
    }
    #[cfg(not(test))]
    {
        let view = |text: &str| StrView {
            data: text.as_ptr(),
            size: text.len(),
        };
        plugify::is_loaded(view("imomoe_chat_prefix"), view(">=0.1.0"))
    }
}

fn community_chat(mut recipients: impl Iterator<Item = i32>, text: &str) {
    let Some(first) = recipients.next() else {
        return;
    };
    let prefix = chat_prefix_loaded()
        .then(|| unsafe { std::ptr::addr_of!(crate::__imomoe_chat_prefix_GetChatPrefix).read() })
        .flatten()
        .and_then(|get| {
            let mut prefix = Str::new();
            if !unsafe { get(&mut prefix) } {
                return None;
            }
            let prefix = prefix.as_str();
            (prefix.len() <= 96
                && prefix.starts_with(' ')
                && prefix.ends_with("\x01 ")
                && prefix
                    .chars()
                    .all(|ch| !ch.is_control() || ('\x01'..='\x10').contains(&ch)))
            .then(|| prefix[1..].replace('\x0a', "{bluegrey}"))
        });
    let (print, message): (fn(i32, &Str), Str) = match prefix {
        Some(prefix) => (
            sdk::PrintToChatColored,
            Str::from_str(&format!("{prefix}{text}")),
        ),
        None => (sdk::PrintToChat, Str::from_str(text)),
    };
    for slot in std::iter::once(first).chain(recipients) {
        print(slot, &message);
    }
}

#[derive(Clone, Copy)]
pub struct CustomHudMenu {
    pub refresh: native::_RefreshCustomHudMenu,
    pub set_toggle: native::_SetCustomHudMenuToggle,
    pub set_subtitle: Option<native::_SetCustomHudMenuSubtitle>,
    pub set_timeout: Option<native::_SetCustomHudMenuTimeout>,
    pub has_hud_capture: Option<native::_HasHudCapture>,
}

pub fn custom_hud_menu() -> Option<CustomHudMenu> {
    let view = |text: &str| StrView {
        data: text.as_ptr(),
        size: text.len(),
    };
    let refresh = unsafe { native::__imomoe_native_base_RefreshCustomHudMenu }?;
    let set_toggle = unsafe { native::__imomoe_native_base_SetCustomHudMenuToggle }?;
    // The language module does not clear import slots on provider unload.
    if !plugify::is_loaded(view("imomoe_native_base"), view(">=0.7.0")) {
        return None;
    }
    let has_071 = plugify::is_loaded(view("imomoe_native_base"), view(">=0.7.1"));
    let has_072 = plugify::is_loaded(view("imomoe_native_base"), view(">=0.7.2"));
    let set_subtitle =
        unsafe { native::__imomoe_native_base_SetCustomHudMenuSubtitle }.filter(|_| has_071);
    let set_timeout =
        unsafe { native::__imomoe_native_base_SetCustomHudMenuTimeout }.filter(|_| has_072);
    let has_hud_capture = unsafe { native::__imomoe_native_base_HasHudCapture }.filter(|_| has_072);
    Some(CustomHudMenu {
        refresh,
        set_toggle,
        set_subtitle,
        set_timeout,
        has_hud_capture,
    })
}

pub fn plugin_loaded(name: &str) -> bool {
    #[cfg(test)]
    {
        let _ = name;
        true
    }
    #[cfg(not(test))]
    {
        let view = |text: &str| StrView {
            data: text.as_ptr(),
            size: text.len(),
        };
        plugify::is_loaded(view(name), view(""))
    }
}

pub fn require_bindings() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! require {
        ($module:ident: $($symbol:ident),+ $(,)?) => {
            $(if unsafe { std::ptr::addr_of!($module::$symbol).read() }.is_none() {
                return Err(format!("missing required binding {}", stringify!($symbol)).into());
            })+
        }
    }
    require!(sdk:
        __s2sdk_AddConsoleCommand, __s2sdk_RemoveCommand, __s2sdk_AddCommandListener,
        __s2sdk_RemoveCommandListener, __s2sdk_GetMaxClients, __s2sdk_IsClientInGame,
        __s2sdk_IsClientConnected, __s2sdk_IsClientAlive, __s2sdk_IsFakeClient,
        __s2sdk_IsClientSourceTV, __s2sdk_GetClientName, __s2sdk_GetClientTeam,
        __s2sdk_GetClientSteamID64, __s2sdk_GetClientLanguageCode, __s2sdk_GetClientPawn,
        __s2sdk_EntPointerToEntHandle, __s2sdk_PrintToChat, __s2sdk_PrintToChatColored, __s2sdk_PrintToServer,
        __s2sdk_KickClient, __s2sdk_GetClientListening, __s2sdk_SetClientListening,
        __s2sdk_OnClientAuthenticated_Register, __s2sdk_OnClientAuthenticated_Unregister,
        __s2sdk_OnClientDisconnect_Register, __s2sdk_OnClientDisconnect_Unregister,
        __s2sdk_OnClientSessionStart_Register, __s2sdk_OnClientSessionStart_Unregister, __s2sdk_OnClientSessionEnd_Register,
        __s2sdk_OnClientSessionEnd_Unregister, __s2sdk_OnClientPutInServer_Register, __s2sdk_OnClientPutInServer_Unregister,
        __s2sdk_OnMapEnd_Register, __s2sdk_OnMapEnd_Unregister,
        __s2sdk_OnGameFrame_Register, __s2sdk_OnGameFrame_Unregister,
        __s2sdk_OnEntityDeleted_Register, __s2sdk_OnEntityDeleted_Unregister,
        __s2sdk_ForcePlayerSuicide, __s2sdk_ChangeClientTeam,
        __s2sdk_SwitchClientTeam, __s2sdk_GetClientHealth, __s2sdk_SetClientHealth,
        __s2sdk_ApplyAbsVelocityImpulseToClient, __s2sdk_GetClientAbsOrigin,
        __s2sdk_SetClientAbsOrigin, __s2sdk_GetEntityMoveType, __s2sdk_SetEntityMoveType,
        __s2sdk_IsValidEntHandle, __s2sdk_FindConVar, __s2sdk_IsConVarFlagSet,
        __s2sdk_GetConVarValue, __s2sdk_SetConVarValue, __s2sdk_ServerCommand,
        __s2sdk_HookEvent, __s2sdk_UnhookEvent, __s2sdk_GetEventPlayerSlot, __s2sdk_IsClientAuthorized,
        __s2sdk_IsMenuTypeRegistered, __s2sdk_CreateMenu, __s2sdk_DestroyMenu,
        __s2sdk_SetMenuPagination, __s2sdk_SetMenuExitBackButton, __s2sdk_SetMenuCloseOnSelect, __s2sdk_AddMenuItem,
        __s2sdk_SetMenuItemDisplay, __s2sdk_SetMenuItemStyle,
        __s2sdk_DisplayMenu, __s2sdk_MenuNextPage, __s2sdk_GetClientMenu, __s2sdk_GetClientMenuOffset
    );
    require!(native: __imomoe_native_base_GetClientUserID, __imomoe_native_base_ForceRespawnClient);
    require!(perm: __permissions_HasPermission, __permissions_CanAffectUser, __permissions_LoadUser);
    Ok(())
}
