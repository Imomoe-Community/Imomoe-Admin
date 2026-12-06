// Generated from imomoe_native_base.pplugin (group: customhud)

#[allow(unused_imports)]
use super::aliases::*;
#[allow(unused_imports)]
use super::delegates::*;
#[allow(unused_imports)]
use super::enums::*;
#[allow(unused_imports)]
use plugify::{Arr, Mat4x4, Str, Var, Vec2, Vec3, Vec4, scope};
#[allow(unused_imports)]
use std::sync::RwLock;

/// On the game thread, returns true if the slot currently holds NativeBase input capture on an active custom HUD or menu.
///
/// # Arguments
/// * `slot` - (int32)
#[track_caller]
#[allow(dead_code, non_snake_case)]
pub fn HasHudCapture(slot: i32) -> bool {
    unsafe {
        __imomoe_native_base_HasHudCapture.expect("HasHudCapture function was not found")(slot)
    }
}
pub type _HasHudCapture = unsafe extern "C" fn(i32) -> bool;
#[allow(dead_code, non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static mut __imomoe_native_base_HasHudCapture: Option<_HasHudCapture> = None;

/// On the game thread, redraw the current custom_hud or custom_hud_passive display in place after changing SDK items or the footer toggle. Preserves the SDK session's page, navigation history, timeout and capture state. Returns false if the slot does not have this displayed menu or the redraw failed.
///
/// # Arguments
/// * `slot` - (int32)
/// * `menuId` - (uint32)
#[track_caller]
#[allow(dead_code, non_snake_case)]
pub fn RefreshCustomHudMenu(slot: i32, menuId: u32) -> bool {
    unsafe {
        __imomoe_native_base_RefreshCustomHudMenu
            .expect("RefreshCustomHudMenu function was not found")(slot, menuId)
    }
}
pub type _RefreshCustomHudMenu = unsafe extern "C" fn(i32, u32) -> bool;
#[allow(dead_code, non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static mut __imomoe_native_base_RefreshCustomHudMenu: Option<_RefreshCustomHudMenu> = None;

/// On the game thread, configure the optional footer toggle for a valid S2SDK menu handle. An empty label or null callback clears it. Set before display or follow with RefreshCustomHudMenu for each displayed slot. The last display closing clears the configuration. Clear or destroy the menu before releasing callback state.
///
/// # Arguments
/// * `menuId` - (uint32)
/// * `label` - (string)
/// * `checked` - (bool)
/// * `onToggle` - (function)
#[track_caller]
#[allow(dead_code, non_snake_case)]
pub fn SetCustomHudMenuToggle(
    menuId: u32,
    label: &Str,
    checked: bool,
    onToggle: Option<CustomHudMenuToggleCallback>,
) -> bool {
    unsafe {
        __imomoe_native_base_SetCustomHudMenuToggle
            .expect("SetCustomHudMenuToggle function was not found")(
            menuId, label, checked, onToggle,
        )
    }
}
pub type _SetCustomHudMenuToggle =
    unsafe extern "C" fn(u32, &Str, bool, Option<CustomHudMenuToggleCallback>) -> bool;
#[allow(dead_code, non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static mut __imomoe_native_base_SetCustomHudMenuToggle: Option<_SetCustomHudMenuToggle> = None;

/// On the game thread, set or clear an optional subtitle suffix for a valid S2SDK menu handle (appended after the page indicator, for example '1 / 2 · 28s'). An empty subtitle clears the suffix. Updates active custom_hud displays for that menu in place without redrawing rows or changing capture, and clears when the last display closes.
///
/// # Arguments
/// * `menuId` - (uint32)
/// * `subtitle` - (string)
#[track_caller]
#[allow(dead_code, non_snake_case)]
pub fn SetCustomHudMenuSubtitle(menuId: u32, subtitle: &Str) -> bool {
    unsafe {
        __imomoe_native_base_SetCustomHudMenuSubtitle
            .expect("SetCustomHudMenuSubtitle function was not found")(menuId, subtitle)
    }
}
pub type _SetCustomHudMenuSubtitle = unsafe extern "C" fn(u32, &Str) -> bool;
#[allow(dead_code, non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static mut __imomoe_native_base_SetCustomHudMenuSubtitle: Option<_SetCustomHudMenuSubtitle> =
    None;

/// On the game thread, configure or clear (<= 0) an idle timeout in seconds for a valid S2SDK menu handle displayed through custom_hud or custom_hud_passive. Displays a 1 Hz countdown suffix, renews on interactive clicks (item, page turn, footer toggle) rather than RefreshCustomHudMenu, and cancels with MenuCancelReason::Timeout when expired.
///
/// # Arguments
/// * `menuId` - (uint32)
/// * `timeoutSeconds` - (int32)
#[track_caller]
#[allow(dead_code, non_snake_case)]
pub fn SetCustomHudMenuTimeout(menuId: u32, timeoutSeconds: i32) -> bool {
    unsafe {
        __imomoe_native_base_SetCustomHudMenuTimeout
            .expect("SetCustomHudMenuTimeout function was not found")(menuId, timeoutSeconds)
    }
}
pub type _SetCustomHudMenuTimeout = unsafe extern "C" fn(u32, i32) -> bool;
#[allow(dead_code, non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static mut __imomoe_native_base_SetCustomHudMenuTimeout: Option<_SetCustomHudMenuTimeout> =
    None;
