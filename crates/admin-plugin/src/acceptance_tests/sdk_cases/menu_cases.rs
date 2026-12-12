use super::*;
use admin::imomoe_native_base as native;
use sdk::{MenuAction, MenuHandlerCallback, MenuId, MenuItemStyle};
use std::{cell::RefCell, collections::HashMap};

const TIMEOUT: i32 = 1;
const INTERRUPTED: i32 = 3;
const DESTROYED: i32 = 4;
const BACK: i32 = 5;
const MENU_UNAVAILABLE: &str = "Admin menu unavailable: install NativeBase 0.7.0 or later and mount the custom HUD UI addon. Direct admin commands still work.";

struct Footer {
    label: String,
    checked: bool,
    callback: native::CustomHudMenuToggleCallback,
}

struct Menu {
    title: String,
    subtitle: Option<String>,
    timeout: Option<i32>,
    handler: MenuHandlerCallback,
    items: Vec<(String, MenuItemStyle)>,
    page_size: i32,
    back: bool,
    close: bool,
    footer: Option<Footer>,
}

#[derive(Default)]
struct SdkMenus {
    available: bool,
    provider_loaded: bool,
    provider_072: bool,
    capture_held: [bool; CLIENTS as usize],
    fail_hud: bool,
    reject_display: bool,
    next_id: MenuId,
    menus: HashMap<MenuId, Menu>,
    active: [MenuId; CLIENTS as usize],
    offsets: [i32; CLIENTS as usize],
    prev_offsets: [Vec<i32>; CLIENTS as usize],
    displays: Vec<(MenuId, i32, i32)>,
    refreshes: Vec<(MenuId, i32, i32)>,
}

thread_local! {
    static MENUS: RefCell<SdkMenus> = RefCell::default();
}

unsafe extern "C" fn available(name: &Str) -> bool {
    name.as_str() == "custom_hud" && MENUS.with_borrow(|m| m.available)
}

unsafe extern "C" fn create(title: &Str, handler: MenuHandlerCallback, kind: &Str) -> MenuId {
    assert_eq!(kind.as_str(), "custom_hud");
    MENUS.with_borrow_mut(|m| {
        m.next_id += 1;
        m.menus.insert(
            m.next_id,
            Menu {
                title: title.as_str().to_owned(),
                subtitle: None,
                timeout: None,
                handler,
                items: Vec::new(),
                page_size: 0,
                back: false,
                close: true,
                footer: None,
            },
        );
        m.next_id
    })
}

unsafe extern "C" fn pagination(id: MenuId, size: i32) -> bool {
    MENUS.with_borrow_mut(|m| m.menus.get_mut(&id).unwrap().page_size = size);
    true
}

unsafe extern "C" fn exit_back(id: MenuId, enabled: bool) -> bool {
    MENUS.with_borrow_mut(|m| m.menus.get_mut(&id).unwrap().back = enabled);
    true
}

unsafe extern "C" fn close_on_select(id: MenuId, enabled: bool) -> bool {
    MENUS.with_borrow_mut(|m| m.menus.get_mut(&id).unwrap().close = enabled);
    true
}

unsafe extern "C" fn add(id: MenuId, _: &Str, label: &Str, style: MenuItemStyle) -> i32 {
    MENUS.with_borrow_mut(|m| {
        let menu = m.menus.get_mut(&id).unwrap();
        menu.items.push((label.as_str().to_owned(), style));
        (menu.items.len() - 1) as i32
    })
}

unsafe extern "C" fn set_style(id: MenuId, row: i32, style: MenuItemStyle) -> bool {
    MENUS.with_borrow_mut(|m| m.menus.get_mut(&id).unwrap().items[row as usize].1 = style);
    true
}

unsafe extern "C" fn set_label(id: MenuId, row: i32, label: &Str) -> bool {
    MENUS.with_borrow_mut(|m| {
        m.menus.get_mut(&id).unwrap().items[row as usize].0 = label.as_str().to_owned();
    });
    true
}

unsafe extern "C" fn provider_loaded(name: plugify::StrView, constraint: plugify::StrView) -> bool {
    let name = unsafe { std::slice::from_raw_parts(name.data, name.size) };
    let constraint = unsafe { std::slice::from_raw_parts(constraint.data, constraint.size) };
    if name == b"imomoe_native_base" {
        return MENUS.with_borrow(|m| {
            m.provider_loaded
                && match constraint {
                    b">=0.7.0" | b">=0.7.1" => true,
                    b">=0.7.2" => m.provider_072,
                    _ => false,
                }
        });
    }
    true
}

unsafe extern "C" fn set_timeout(id: MenuId, timeout_seconds: i32) -> bool {
    MENUS.with_borrow_mut(|m| {
        let Some(menu) = m.menus.get_mut(&id) else {
            return false;
        };
        menu.timeout = (timeout_seconds > 0).then_some(timeout_seconds);
        true
    })
}

unsafe extern "C" fn has_hud_capture(slot: i32) -> bool {
    MENUS.with_borrow(|m| {
        usize::try_from(slot)
            .ok()
            .and_then(|idx| m.capture_held.get(idx))
            .copied()
            .unwrap_or(false)
    })
}

unsafe extern "C" fn set_subtitle(id: MenuId, subtitle: &Str) -> bool {
    MENUS.with_borrow_mut(|m| {
        let Some(menu) = m.menus.get_mut(&id) else {
            return false;
        };
        let text = subtitle.as_str();
        menu.subtitle = (!text.is_empty()).then(|| text.to_owned());
        true
    })
}

unsafe extern "C" fn refresh(slot: i32, id: MenuId) -> bool {
    MENUS.with_borrow_mut(|m| {
        assert_eq!(m.active[slot as usize], id);
        m.refreshes.push((id, slot, m.offsets[slot as usize]));
    });
    true
}

unsafe extern "C" fn set_toggle(
    id: MenuId,
    label: &Str,
    checked: bool,
    callback: Option<native::CustomHudMenuToggleCallback>,
) -> bool {
    MENUS.with_borrow_mut(|m| {
        let menu = m.menus.get_mut(&id).unwrap();
        menu.footer = callback.map(|callback| Footer {
            label: label.as_str().to_owned(),
            checked,
            callback,
        });
    });
    true
}

fn toggle(slot: i32) {
    let callback = inspect(slot, |m| m.footer.as_ref().unwrap().callback);
    unsafe { callback(slot, id(slot)) };
}

fn checked(slot: i32) -> bool {
    inspect(slot, |m| m.footer.as_ref().unwrap().checked)
}

fn cancel(slot: i32, reason: i32) {
    let (id, callback) = MENUS.with_borrow_mut(|m| {
        let slot = slot as usize;
        let id = std::mem::take(&mut m.active[slot]);
        m.offsets[slot] = 0;
        m.prev_offsets[slot].clear();
        (id, m.menus[&id].handler)
    });
    unsafe {
        callback(id, MenuAction::Cancel, slot, reason);
        callback(id, MenuAction::End, slot, 0);
    }
}

fn select_row(slot: i32, row: usize) -> bool {
    let id = id(slot);
    let Some((callback, close)) = MENUS.with_borrow_mut(|m| {
        let menu = &m.menus[&id];
        let offset = m.offsets[slot as usize] as usize;
        if !(offset..offset + menu.page_size as usize).contains(&row)
            || menu.items.get(row)?.1 != MenuItemStyle::Default
        {
            return None;
        }
        if menu.close {
            m.active[slot as usize] = 0;
            m.offsets[slot as usize] = 0;
            m.prev_offsets[slot as usize].clear();
        }
        Some((menu.handler, menu.close))
    }) else {
        return false;
    };
    unsafe {
        callback(id, MenuAction::Select, slot, row as i32);
        if close {
            callback(id, MenuAction::End, slot, 0);
        }
    }
    true
}

unsafe extern "C" fn display(id_: MenuId, slot: i32, _: i32) -> bool {
    if MENUS.with_borrow_mut(|m| std::mem::take(&mut m.reject_display)) {
        return false;
    }
    if id(slot) != 0 {
        cancel(slot, INTERRUPTED);
    }
    let (callback, fail) = MENUS.with_borrow_mut(|m| {
        m.active[slot as usize] = id_;
        m.offsets[slot as usize] = 0;
        m.prev_offsets[slot as usize].clear();
        assert!(m.menus[&id_].footer.is_some(), "set footer before display");
        m.displays.push((id_, slot, 0));
        (m.menus[&id_].handler, std::mem::take(&mut m.fail_hud))
    });
    unsafe { callback(id_, MenuAction::Start, slot, 0) };
    if fail {
        // SDK display may return true after the backend cancels synchronously.
        cancel(slot, INTERRUPTED);
    }
    true
}

unsafe extern "C" fn next_page(slot: i32) -> bool {
    let Some(fail) = MENUS.with_borrow_mut(|m| {
        let slot = slot as usize;
        let menu = &m.menus[&m.active[slot]];
        let offset = m.offsets[slot];
        let next = offset + menu.page_size;
        if next >= menu.items.len() as i32 {
            return None;
        }
        m.prev_offsets[slot].push(offset);
        m.offsets[slot] = next;
        Some(std::mem::take(&mut m.fail_hud))
    }) else {
        return false;
    };
    if fail {
        cancel(slot, INTERRUPTED);
    }
    true
}

fn prev_page(slot: i32) -> bool {
    MENUS.with_borrow_mut(|m| {
        let slot = slot as usize;
        let Some(prev) = m.prev_offsets[slot].pop() else {
            return false;
        };
        m.offsets[slot] = prev;
        true
    })
}

fn id(slot: i32) -> MenuId {
    MENUS.with_borrow(|m| m.active[slot as usize])
}

unsafe extern "C" fn active(slot: i32) -> MenuId {
    id(slot)
}

unsafe extern "C" fn offset(slot: i32) -> i32 {
    MENUS.with_borrow(|m| m.offsets[slot as usize])
}

unsafe extern "C" fn destroy(id: MenuId) -> bool {
    let slot = MENUS.with_borrow(|m| m.active.iter().position(|&active| active == id));
    if let Some(slot) = slot {
        cancel(slot as i32, DESTROYED);
    }
    MENUS.with_borrow_mut(|m| {
        assert!(
            m.menus[&id].footer.is_none(),
            "clear callback before destroying"
        );
        m.menus.remove(&id).is_some()
    })
}

fn install() -> Session {
    let session = Session::start();
    MENUS.set(SdkMenus {
        available: true,
        provider_loaded: true,
        provider_072: true,
        ..SdkMenus::default()
    });
    plugify::init_is_loaded(provider_loaded as *const () as usize);
    unsafe {
        native::__imomoe_native_base_HasHudCapture = Some(has_hud_capture);
        native::__imomoe_native_base_RefreshCustomHudMenu = Some(refresh);
        native::__imomoe_native_base_SetCustomHudMenuToggle = Some(set_toggle);
        native::__imomoe_native_base_SetCustomHudMenuSubtitle = Some(set_subtitle);
        native::__imomoe_native_base_SetCustomHudMenuTimeout = Some(set_timeout);
        sdk::__s2sdk_IsMenuTypeRegistered = Some(available);
        sdk::__s2sdk_CreateMenu = Some(create);
        sdk::__s2sdk_DestroyMenu = Some(destroy);
        sdk::__s2sdk_SetMenuPagination = Some(pagination);
        sdk::__s2sdk_SetMenuExitBackButton = Some(exit_back);
        sdk::__s2sdk_SetMenuCloseOnSelect = Some(close_on_select);
        sdk::__s2sdk_AddMenuItem = Some(add);
        sdk::__s2sdk_SetMenuItemDisplay = Some(set_label);
        sdk::__s2sdk_SetMenuItemStyle = Some(set_style);
        sdk::__s2sdk_DisplayMenu = Some(display);
        sdk::__s2sdk_MenuNextPage = Some(next_page);
        sdk::__s2sdk_GetClientMenu = Some(active);
        sdk::__s2sdk_GetClientMenuOffset = Some(offset);
    }
    session
}

fn frame() {
    for open in admin::with_state(admin::menu::frame).unwrap() {
        open.run();
    }
}

fn inspect<R>(slot: i32, f: impl FnOnce(&Menu) -> R) -> R {
    MENUS.with_borrow(|m| f(&m.menus[&m.active[slot as usize]]))
}

fn labels(slot: i32) -> Vec<String> {
    inspect(slot, |menu| {
        menu.items.iter().map(|row| row.0.clone()).collect()
    })
}

fn row(slot: i32, label: &str) -> usize {
    labels(slot)
        .iter()
        .position(|l| l == label)
        .unwrap_or_else(|| panic!("missing {label}"))
}

fn click(slot: i32, label: &str) {
    assert!(select_row(slot, row(slot, label)));
    frame();
}

fn back(slot: i32) {
    assert!(inspect(slot, |m| m.back));
    cancel(slot, BACK);
    frame();
}

fn open_hud() {
    say(0, "!admin");
    assert_ne!(id(0), 0);
}

#[test]
fn unavailable_hud_reports_the_requirement_without_disabling_direct_commands() {
    let _session = install();
    let assert_unavailable = || {
        say(0, "!admin");
        frame();
        assert_eq!(id(0), 0);
        assert_eq!(messages(), [(0, MENU_UNAVAILABLE.into())]);
        MENUS.with_borrow(|m| assert!(m.menus.is_empty()));
    };

    MENUS.with_borrow_mut(|m| m.available = false);
    assert_unavailable();
    MENUS.with_borrow_mut(|m| m.available = true);
    unsafe { native::__imomoe_native_base_SetCustomHudMenuToggle = None };
    assert_unavailable();
    unsafe { native::__imomoe_native_base_SetCustomHudMenuToggle = Some(set_toggle) };

    MENUS.with_borrow_mut(|m| m.reject_display = true);
    assert_unavailable();
    MENUS.with_borrow_mut(|m| m.fail_hud = true);
    assert_unavailable(); // DisplayMenu returns true after synchronous backend cancellation.

    MENUS.with_borrow_mut(|m| m.provider_loaded = false);
    world(|w| w.zh_slot = Some(0));
    say(0, "!admin");
    assert_eq!(messages(), [(0, "管理菜单不可用：需要 NativeBase 0.7.0 或更高版本的自定义 HUD，并挂载 UI 插件资源。管理指令仍可直接使用。".into())]);
    assert_eq!(say(0, "!slap #slot:2"), sdk::ResultType::Stop);
    run(Actor::Player(0), "imomoe_pause");
    assert_eq!(world(|w| w.slapped.clone()), [2]);
    assert_eq!(world(|w| w.commands.clone()), ["mp_pause_match"]);
    assert_eq!(say(0, "1"), sdk::ResultType::Continue);
}

#[test]
fn hud_navigates_three_levels_back_one_step_and_runs_server_actions_directly() {
    let _session = install();
    for command in ["!admin hud", "!admin chat"] {
        assert_eq!(say(0, command), sdk::ResultType::Stop);
        assert_eq!(id(0), 0);
        assert_eq!(messages(), [(0, "Usage: !admin".into())]);
    }
    open_hud();
    assert!(!inspect(0, |m| m.back || m.close));
    assert_eq!(
        labels(0),
        ["Player Commands", "Comms Commands", "Server & Match"]
    );

    click(0, "Player Commands");
    assert!(inspect(0, |m| m.back && !m.close));
    assert_eq!(
        labels(0),
        [
            "Slap (no damage)",
            "Slay",
            "Respawn",
            "Freeze / Unfreeze",
            "Toggle noclip",
            "Bring",
            "Goto",
            "Swap team",
            "Kick"
        ]
    );
    click(0, "Goto");
    assert!(!labels(0).contains(&OP.to_owned()));
    back(0);
    assert!(unsafe { next_page(0) });
    click(0, "Kick");
    assert!(inspect(0, |m| m.back && m.close));
    assert_eq!(inspect(0, |m| m.title.clone()), "Choose player: Kick");
    back(0);
    assert_eq!(inspect(0, |m| m.title.clone()), "Player Commands");
    assert_eq!(unsafe { offset(0) }, 7);
    assert!(
        prev_page(0),
        "Back must repopulate the SDK's previous-page stack"
    );
    assert_eq!(unsafe { offset(0) }, 0);
    back(0);
    assert_eq!(inspect(0, |m| m.title.clone()), "Admin menu");

    click(0, "Server & Match");
    assert_eq!(
        labels(0),
        [
            "Pause match",
            "Unpause match",
            "Restart match",
            "Reload config"
        ]
    );
    assert!(inspect(0, |m| m.close && m.back));
    click(0, "Restart match");
    assert_eq!(world(|w| w.commands.clone()), ["mp_restartgame 1"]);
    assert_eq!(id(0), 0);

    open_hud();
    click(0, "Player Commands");
    click(0, "Slap (no damage)");
    click(0, PLAYER);
    assert_eq!(world(|w| w.slapped.clone()), [2]);
    assert_eq!(id(0), 0);
    MENUS.with_borrow(|m| assert!(m.menus.is_empty()));
}

#[test]
fn categories_items_and_targets_obey_permission_immunity_and_self_policy() {
    let session = install();
    use sdk::ResultType::{Continue, Stop};
    assert_eq!(say(2, "1"), Continue);
    assert_eq!(say(2, "!admin"), Stop);
    assert_eq!(messages(), [(2, "Permission denied.".into())]);
    assert_eq!(id(2), 0);
    let reads = world(|w| std::mem::take(&mut w.permission_reads));
    assert_eq!(reads.len(), reads.iter().collect::<HashSet<_>>().len());

    run(Actor::Player(1), "IMOMOE_ADMIN");
    assert_eq!(labels(1), ["Comms Commands"]);
    assert_eq!(say(1, "1"), Continue);
    click(1, "Comms Commands");
    assert_eq!(labels(1), ["Mute / Unmute"]);
    click(1, "Mute / Unmute");
    assert_eq!(labels(1), [PLAYER]); // no protected, self or bots
    back(1);
    click(1, "Mute / Unmute");
    click(1, PLAYER);
    assert_eq!(id(1), 0);
    assert!(messages().contains(&(1, format!("Applied: mute · {PLAYER}"))));
    admin::with_state(|state| {
        let rows = state
            .store
            .active(ACCOUNT + 2, crate::state::now())
            .unwrap();
        let mute = rows.iter().find(|row| row.kind == Kind::Mute).unwrap();
        assert_eq!(mute.actor, Some(ACCOUNT + 1));
        assert_eq!(mute.expires_at.unwrap() - mute.created_at, 600);
    })
    .unwrap();
    let audit = fs::read_to_string(session.dir.path().join("data/audit.log")).unwrap();
    assert!(audit.lines().any(|line| {
        let e: serde_json::Value = serde_json::from_str(line).unwrap();
        e["command"] == "mute" && e["target"] == PLAYER && e["actor"] == ACCOUNT + 1
    }));
}

#[test]
fn queued_or_stale_menu_choices_never_retarget_and_recheck_live_access() {
    let _session = install();
    open_hud();
    assert!(select_row(0, 0));
    say(0, "!admin"); // a different handle replaces the queued selection
    frame();
    assert_eq!(inspect(0, |m| m.title.clone()), "Admin menu");
    click(0, "Comms Commands");
    click(0, "Gag / Ungag");
    let target = row(0, PLAYER);
    assert!(select_row(0, target));
    admin::lifecycle(admin::Lifecycle::Disconnect(2));
    world(|w| w.accounts[2] = ACCOUNT + 9);
    frame();
    assert!(!admin::IsClientGagged(2));

    let open_mute = || {
        say(1, "!admin");
        click(1, "Comms Commands");
        click(1, "Mute / Unmute");
    };
    open_mute();
    world(|w| {
        w.revoked_mute = Some(ACCOUNT + 1);
        w.name_reads.clear();
    });
    click(1, PLAYER);
    assert!(world(|w| w.name_reads.is_empty()));
    assert!(messages().contains(&(1, "Permission denied.".into())));
    assert!(!admin::IsClientMuted(2));

    world(|w| w.revoked_mute = None);
    open_mute();
    world(|w| w.blocked_target = Some(ACCOUNT + 9));
    click(1, PLAYER);
    assert!(messages().contains(&(1, format!("Not allowed to target: {PLAYER}"))));
    assert!(!admin::IsClientMuted(2));

    open_hud();
    cancel(0, TIMEOUT);
    frame();
    assert_eq!(id(0), 0);
    MENUS.with_borrow(|m| assert!(m.menus.is_empty()));
}

#[test]
fn dead_admins_keep_and_can_reopen_the_hud() {
    let _session = install();
    open_hud();
    let handle = id(0);
    world(|w| w.alive[0] = false);
    admin::lifecycle(admin::Lifecycle::Death(0));
    frame();
    assert_eq!(id(0), handle);
    open_hud();
    click(0, "Server & Match");
    click(0, "Pause match");
    assert_eq!(world(|w| w.commands.clone()), ["mp_pause_match"]);
}

#[test]
fn footer_refreshes_in_place_on_every_view_and_preserves_page_history() {
    let _session = install();
    install_roster();
    world(|w| w.zh_slot = Some(0));
    open_hud();
    assert_eq!(
        inspect(0, |m| m.footer.as_ref().unwrap().label.clone()),
        "选择后关闭"
    );
    assert_eq!(labels(0), ["玩家管理", "通信管理", "服务器与对局"]);

    let flip = |page_offset, auto_closes| {
        let handle = id(0);
        let before = checked(0);
        let rows = labels(0);
        MENUS.with_borrow_mut(|m| m.refreshes.clear());
        toggle(0);
        assert_eq!(id(0), handle);
        assert_eq!(checked(0), !before);
        assert_eq!(inspect(0, |m| m.close), auto_closes);
        assert_eq!(unsafe { offset(0) }, page_offset);
        assert_eq!(labels(0), rows);
        MENUS.with_borrow(|m| {
            assert_eq!(m.refreshes, [(handle, 0, page_offset)]);
            assert_eq!(
                m.displays.iter().filter(|(id, _, _)| *id == handle).count(),
                1
            );
        });
    };

    flip(0, false); // root: checked -> unchecked, navigation stays open
    click(0, "玩家管理");
    assert!(!checked(0));
    assert!(unsafe { next_page(0) });
    flip(7, false); // category: unchecked -> checked; still navigation
    click(0, "踢出玩家");
    assert!(checked(0));
    assert!(inspect(0, |m| m.close));
    assert!(unsafe { next_page(0) });
    flip(7, false); // target page: checked -> unchecked, so Kick now stays open
    assert!(prev_page(0));
    assert!(unsafe { next_page(0) });
    back(0);
    back(0);
    click(0, "服务器与对局");
    assert!(!checked(0));
    flip(0, true); // server actions: unchecked -> checked
    click(0, "暂停对局");
    assert_eq!(id(0), 0);
    assert_eq!(world(|w| w.commands.clone()), ["mp_pause_match"]);

    open_hud();
    admin::end().unwrap();
    MENUS.with_borrow(|m| assert!(m.menus.is_empty()));
}

#[test]
fn hud_toggles_patch_the_same_row_on_the_same_handle() {
    let _session = install();
    open_hud();
    toggle(0);
    assert_eq!(
        inspect(0, |m| m.footer.as_ref().unwrap().label.clone()),
        "Close after action"
    );
    click(0, "Comms Commands");
    for (action, status, kinds) in [
        ("Mute / Unmute", "Muted", &[Kind::Mute][..]),
        ("Gag / Ungag", "Gagged", &[Kind::Gag][..]),
        (
            "Silence / Unsilence",
            "Silenced",
            &[Kind::Mute, Kind::Gag][..],
        ),
    ] {
        click(0, action);
        let handle = id(0);
        let original = labels(0);
        let target = row(0, PLAYER);
        assert!(!inspect(0, |m| m.close));
        if kinds.len() == 2 {
            // A partial silence must apply both restrictions, not lift the existing mute.
            run(Actor::Console, "imomoe_mute #slot:2");
        }
        click(0, PLAYER);
        let mut expected = original.clone();
        let marked = format!("[{status}] {PLAYER}");
        expected[target] = marked.clone();
        assert_eq!(labels(0), expected);
        for &kind in kinds {
            assert!(admin::with_state(|state| state.has(2, kind).unwrap()).unwrap());
        }
        click(0, &marked);
        assert_eq!(labels(0), original);
        assert_eq!(id(0), handle);
        for &kind in kinds {
            assert!(!admin::with_state(|state| state.has(2, kind).unwrap()).unwrap());
        }
        MENUS
            .with_borrow(|m| assert_eq!(m.refreshes[m.refreshes.len() - 2..], [(handle, 0, 0); 2]));
        back(0);
    }
    back(0);
    click(0, "Player Commands");
    for (action, status, mode) in [
        ("Freeze / Unfreeze", "Frozen", MoveType::None),
        ("Toggle noclip", "Noclip", MoveType::Noclip),
    ] {
        click(0, action);
        let handle = id(0);
        click(0, PLAYER);
        assert_eq!(world(|w| w.movement), mode);
        let marked = format!("[{status}] {PLAYER}");
        assert!(labels(0).contains(&marked));
        click(0, &marked);
        assert_eq!(world(|w| w.movement), MoveType::Walk);
        assert_eq!(id(0), handle);
        assert!(labels(0).contains(&PLAYER.to_owned()));
        back(0);
    }
}

#[test]
fn deferred_selection_uses_the_footer_preference_at_click_time() {
    let _session = install();
    open_hud();
    click(0, "Server & Match");
    toggle(0);
    let handle = id(0);

    assert!(select_row(0, row(0, "Pause match")));
    toggle(0);
    assert!(checked(0));
    frame();

    assert_eq!(world(|w| w.commands.clone()), ["mp_pause_match"]);
    assert_eq!(id(0), handle);
    click(0, "Unpause match");
    assert_eq!(
        world(|w| w.commands.clone()),
        ["mp_pause_match", "mp_unpause_match"]
    );
    assert_eq!(id(0), 0);
}

#[test]
fn deferred_selections_drain_in_order_when_the_last_click_auto_closes() {
    let _session = install();
    open_hud();
    click(0, "Server & Match");
    toggle(0);

    assert!(select_row(0, row(0, "Pause match")));
    toggle(0);
    assert!(select_row(0, row(0, "Unpause match")));
    assert_eq!(id(0), 0);
    frame();

    assert_eq!(
        world(|w| w.commands.clone()),
        ["mp_pause_match", "mp_unpause_match"]
    );
    assert_eq!(id(0), 0);
    assert_eq!(messages(), vec![(0, "Match command queued.".into()); 2]);
    MENUS.with_borrow(|m| assert!(m.menus.is_empty()));

    open_hud();
    click(0, "Server & Match");
    toggle(0);
    assert!(select_row(0, row(0, "Pause match")));
    cancel(0, TIMEOUT);
    frame();
    assert_eq!(
        world(|w| w.commands.clone()),
        ["mp_pause_match", "mp_unpause_match"]
    );
    assert!(messages().is_empty());
}

#[test]
fn deferred_interruption_reports_failed_page_turn_but_not_replacement() {
    let _session = install();
    open_hud();
    click(0, "Player Commands");
    MENUS.with_borrow_mut(|m| m.fail_hud = true);
    // The SDK accepts navigation even if the HUD backend cancels the redraw.
    assert!(unsafe { next_page(0) });
    frame();
    assert_eq!(id(0), 0);
    assert_eq!(messages(), [(0, MENU_UNAVAILABLE.into())]);
    MENUS.with_borrow(|m| assert!(m.menus.is_empty()));

    open_hud();
    say(1, "!admin");
    let replacement = id(1);
    assert!(unsafe { display(replacement, 0, 20) });
    frame();
    assert_eq!(id(0), replacement);
    assert!(messages().is_empty());
}

#[test]
fn close_preference_follows_the_connection_through_a_slot_swap_and_resets_on_end() {
    let _session = install();
    say(0, "!admin");
    toggle(0);
    assert!(!checked(0));
    say(1, "!admin");
    assert!(checked(1));

    admin::lifecycle(admin::Lifecycle::Disconnect(0));
    admin::lifecycle(admin::Lifecycle::Disconnect(1));
    admin::lifecycle(admin::Lifecycle::MapEnd);
    world(|w| w.accounts.swap(0, 1));

    say(1, "!admin");
    assert!(!checked(1));
    say(0, "!admin");
    assert!(checked(0));
    toggle(0);

    admin::with_state(|_| {
        unsafe { admin::on_session_end(1, Reason::Kicked) };
        // By the time the deferred lifecycle event runs, the slot has a
        // different account. The preference must be removed from its owner.
        world(|w| w.accounts.swap(0, 1));
    })
    .unwrap();
    say(0, "!admin");
    assert!(checked(0));
    say(1, "!admin");
    assert!(!checked(1));
}

#[test]
fn session_end_clears_account_preference_after_steam_authorization_is_lost() {
    let _session = install();
    for slot in [0, 1] {
        unsafe {
            admin::on_session_start(slot);
            admin::on_authenticated(slot, account(slot));
        }
        say(slot, "!admin");
        toggle(slot);
        assert!(!checked(slot));
        admin::lifecycle(admin::Lifecycle::Disconnect(slot));
    }

    // The retained connections move slots as they enter the new map.
    admin::lifecycle(admin::Lifecycle::MapEnd);
    world(|w| w.accounts.swap(0, 1));
    for slot in [0, 1] {
        unsafe { admin::on_put_in_server(slot) };
    }

    world(|w| w.authorization_lost = Some(1));
    assert!(!sdk::IsClientAuthorized(1));
    unsafe { admin::on_session_end(1, Reason::Kicked) };

    world(|w| w.authorization_lost = None);
    unsafe {
        admin::on_session_start(1);
        admin::on_authenticated(1, ACCOUNT);
    }
    say(1, "!admin");
    assert!(checked(1));
    say(0, "!admin");
    assert!(!checked(0));
}

#[test]
fn stale_hud_mute_rejects_a_delayed_click_on_the_old_handle() {
    let _session = install();
    install_roster();
    let player = "Bench 10";
    let target_slot = 10;
    for slot in [0, 1] {
        say(slot, "!admin");
        click(slot, "Comms Commands");
        click(slot, "Mute / Unmute");
        assert!(unsafe { next_page(slot) });
    }

    let old_menu = id(1);
    let old_handler = inspect(1, |menu| menu.handler);
    let target = row(1, player);
    click(0, player);
    assert_eq!(id(0), 0); // single-shot still closes when it executes
    assert!(admin::IsClientMuted(target_slot));
    messages();

    assert!(select_row(1, target));
    frame();
    let new_menu = id(1);
    assert_ne!(new_menu, old_menu);
    assert_eq!(unsafe { offset(1) }, 7);
    assert_eq!(labels(1)[target], format!("[Muted] {player}"));
    assert!(admin::IsClientMuted(target_slot));
    assert_eq!(
        messages(),
        [(1, "Target state changed. Select again.".into())]
    );

    // Deliver an old-handle callback directly, even if the HUD discards it
    // before it can reach Admin. This arrives on the next frame.
    unsafe { old_handler(old_menu, MenuAction::Select, 1, target as i32) };
    frame();
    assert!(admin::IsClientMuted(target_slot));
    assert_eq!(id(1), new_menu);
    assert!(messages().is_empty());
    assert!(prev_page(1));
    assert_eq!(unsafe { offset(1) }, 0);
    assert!(unsafe { next_page(1) });

    click(1, &format!("[Muted] {player}"));
    assert!(!admin::IsClientMuted(target_slot));
    assert_eq!(id(1), 0);
}

#[test]
fn back_skips_empty_categories_and_denies_after_the_last_grant_expires() {
    let _session = install();
    say(1, "!admin");
    click(1, "Comms Commands");
    click(1, "Mute / Unmute");
    world(|w| {
        w.revoked_mute = Some(ACCOUNT + 1);
        w.deputy_slap = true;
    });
    back(1);
    assert_eq!(labels(1), ["Player Commands"]);

    click(1, "Player Commands");
    click(1, "Slap (no damage)");
    world(|w| w.deputy_slap = false);
    back(1);
    assert_eq!(id(1), 0);
    assert_eq!(messages(), [(1, "Permission denied.".into())]);
}

#[test]
fn reload_changes_the_default_without_replacing_an_open_menu() {
    let session = install();
    open_hud();
    toggle(0);
    click(0, "Server & Match");
    let handle = id(0);
    let path = session.dir.path().join("config/admin.jsonc");
    let config = fs::read_to_string(&path)
        .unwrap()
        .replace("\"close_on_select\": true", "\"close_on_select\": false");
    fs::write(path, config).unwrap();

    click(0, "Reload config");
    assert_eq!(id(0), handle);
    assert!(!checked(0));
    say(1, "!admin");
    assert!(!checked(1));
    toggle(0);
    click(0, "Unpause match");
    assert_eq!(id(0), 0);
    assert_eq!(world(|w| w.commands.clone()), ["mp_unpause_match"]);
}

fn install_roster() {
    unsafe extern "C" fn count() -> i32 {
        ROSTER_CLIENTS as i32
    }
    unsafe extern "C" fn in_game(slot: i32) -> bool {
        (0..ROSTER_CLIENTS as i32).contains(&slot)
    }
    unsafe extern "C" fn roster_account(slot: i32) -> u64 {
        if slot < CLIENTS {
            unsafe { account(slot) }
        } else {
            ACCOUNT + slot as u64
        }
    }
    unsafe extern "C" fn roster_name(slot: i32) -> Str {
        if slot < CLIENTS {
            unsafe { name(slot) }
        } else {
            Str::from_str(&format!("Bench {slot}"))
        }
    }
    unsafe extern "C" fn roster_team(_: i32) -> CSTeam {
        CSTeam::T
    }
    unsafe extern "C" fn kicking(slot: i32, reason: Reason, message: &Str) {
        unsafe { kick(slot, reason, message) };
        admin::lifecycle(admin::Lifecycle::Disconnect(slot));
    }
    unsafe {
        sdk::__s2sdk_GetMaxClients = Some(count);
        sdk::__s2sdk_IsClientConnected = Some(in_game);
        sdk::__s2sdk_IsClientInGame = Some(in_game);
        sdk::__s2sdk_IsClientAuthorized = Some(in_game);
        sdk::__s2sdk_GetClientSteamID64 = Some(roster_account);
        sdk::__s2sdk_GetClientName = Some(roster_name);
        sdk::__s2sdk_GetClientTeam = Some(roster_team);
        sdk::__s2sdk_IsClientAlive = Some(in_game);
        sdk::__s2sdk_KickClient = Some(kicking);
    }
}

#[test]
fn disconnect_and_kick_disable_original_absolute_rows_on_page_two() {
    let _session = install();
    install_roster();
    open_hud();
    toggle(0);
    click(0, "Player Commands");
    assert!(unsafe { next_page(0) });
    click(0, "Kick");
    let handle = id(0);
    let original = labels(0);
    let kicked = row(0, "Bench 9");
    MENUS.with_borrow_mut(|m| m.refreshes.clear());
    admin::lifecycle(admin::Lifecycle::Disconnect(7)); // absolute row 6, off-page below
    MENUS.with_borrow_mut(|m| {
        assert_eq!(m.refreshes, [(handle, 0, 0)]);
        m.refreshes.clear();
    });
    assert!(unsafe { next_page(0) });
    admin::lifecycle(admin::Lifecycle::Disconnect(6)); // off the currently displayed page
    MENUS.with_borrow(|m| assert!(m.refreshes.is_empty()));
    click(0, "Bench 9");
    assert_eq!(id(0), handle);
    assert_eq!(
        world(|w| w.kicks.iter().map(|kick| kick.0).collect::<Vec<_>>()),
        [9]
    );
    inspect(0, |m| {
        assert_eq!(m.items.len(), original.len());
        assert_eq!(
            m.items[kicked],
            ("Player left".into(), MenuItemStyle::Disabled)
        );
        assert_eq!(m.items[kicked + 1].0, original[kicked + 1]);
    });
    assert!(!select_row(0, kicked));
    MENUS.with_borrow(|m| {
        assert!(m.refreshes.contains(&(handle, 0, 7)));
        assert_eq!(
            m.displays.iter().filter(|(id, _, _)| *id == handle).count(),
            1
        );
    });
}

#[test]
fn external_menu_entries_and_subtitle_countdown_work_end_to_end() {
    use std::sync::atomic::{AtomicI32, Ordering};
    static OPENED_SLOT: AtomicI32 = AtomicI32::new(-1);

    unsafe extern "C" fn allow_slot_two(slot: i32) -> bool {
        slot == 2
    }
    unsafe extern "C" fn on_open(slot: i32) {
        OPENED_SLOT.store(slot, Ordering::Relaxed);
        // Re-opening Admin or invoking OpenAdminMenu from callback must not panic on RefCell borrow.
        assert!(!admin::OpenAdminMenu(-1));
    }

    let _session = install();
    OPENED_SLOT.store(-1, Ordering::Relaxed);
    assert!(admin::RegisterAdminMenuEntry(
        &Str::from_str("funrounds"),
        &Str::from_str("funrounds"),
        &Str::from_str("FunRounds 模式管理"),
        &Str::from_str("FunRounds Control"),
        Some(allow_slot_two),
        Some(on_open),
    ));

    // Slot 2 has zero built-in admin permissions, yet can open !admin via the external entry.
    assert!(admin::OpenAdminMenu(2));
    let handle = id(2);
    assert_ne!(handle, 0);
    assert_eq!(labels(2), ["FunRounds Control"]);
    assert_eq!(inspect(2, |m| m.timeout), Some(20));
    assert_eq!(inspect(2, |m| m.subtitle.clone()), None);

    // Slot 0 opens on NativeBase 0.7.1 fallback to verify plugin-driven subtitle countdown.
    MENUS.with_borrow_mut(|m| m.provider_072 = false);
    open_hud();
    assert!(!labels(0).contains(&"FunRounds Control".to_owned()));
    assert_eq!(inspect(0, |m| m.timeout), None);
    assert_eq!(
        inspect(0, |m| m.subtitle.as_deref().map(str::to_owned)),
        Some("20s".into())
    );

    // Slot 2 clicks the external entry: Admin closes first and then calls on_open outside State borrow.
    click(2, "FunRounds Control");
    assert_eq!(OPENED_SLOT.load(Ordering::Relaxed), 2);
    assert_eq!(id(2), 0);

    // Expiring slot 0's deadline in 0.7.1 fallback destroys the session cleanly in frame().
    admin::with_state(|state| admin::menu::expire_session_for_test(state, 0)).unwrap();
    frame();
    assert_eq!(id(0), 0);
    assert!(admin::OpenAdminMenu(2));
    OPENED_SLOT.store(-1, Ordering::Relaxed);
    assert!(select_row(2, row(2, "FunRounds Control")));
    assert_eq!(OPENED_SLOT.load(Ordering::Relaxed), -1);
    assert!(admin::UnregisterAdminMenuEntry(&Str::from_str("funrounds")));
    frame();
    assert_eq!(OPENED_SLOT.load(Ordering::Relaxed), -1);
    assert_eq!(id(2), 0);
    assert!(!admin::OpenAdminMenu(2));
}

#[test]
fn provider_timeout_and_hud_capture_busy_work_on_0_7_2() {
    let _session = install();
    open_hud();
    let handle = id(0);
    assert_eq!(inspect(0, |m| m.timeout), Some(20));

    // Plugin-side deadline expiry does not prematurely close a provider-timed session.
    admin::with_state(|state| admin::menu::expire_session_for_test(state, 0)).unwrap();
    frame();
    assert_eq!(id(0), handle);

    // Provider Timeout cancellation cleans up cleanly with no error reply.
    cancel(0, TIMEOUT);
    frame();
    assert_eq!(id(0), 0);
    assert!(messages().is_empty());

    // Opening while another HUD holds capture emits menu_busy instead of menu_unavailable.
    MENUS.with_borrow_mut(|m| m.capture_held[0] = true);
    say(0, "!admin");
    assert_eq!(id(0), 0);
    assert_eq!(
        messages(),
        [(
            0,
            "Another HUD or interactive menu is currently open. Close it before using !admin."
                .into()
        )]
    );

    // Interrupted by another HUD holding capture during page turn also emits menu_busy.
    MENUS.with_borrow_mut(|m| m.capture_held[0] = false);
    open_hud();
    click(0, "Player Commands");
    MENUS.with_borrow_mut(|m| {
        m.fail_hud = true;
        m.capture_held[0] = true;
    });
    assert!(unsafe { next_page(0) });
    frame();
    assert_eq!(id(0), 0);
    assert_eq!(
        messages(),
        [(
            0,
            "Another HUD or interactive menu is currently open. Close it before using !admin."
                .into()
        )]
    );

    // An external S2SDK menu holding HUD capture can be replaced symmetrically by !admin.
    unsafe extern "C" fn external_handler(_: MenuId, _: MenuAction, _: i32, _: i32) {}
    let external_id = MENUS.with_borrow_mut(|m| {
        m.next_id += 1;
        let ext = m.next_id;
        m.menus.insert(
            ext,
            Menu {
                title: "External".into(),
                subtitle: None,
                timeout: None,
                handler: external_handler,
                items: vec![("Entry".into(), MenuItemStyle::Default)],
                page_size: 7,
                back: false,
                close: true,
                footer: None,
            },
        );
        m.active[0] = ext;
        m.capture_held[0] = true;
        m.active[2] = ext;
        m.capture_held[2] = true;
        ext
    });

    // Unauthorized caller receives denied without disturbing the active external menu.
    say(2, "!admin");
    assert_eq!(id(2), external_id);
    assert_eq!(messages(), [(2, "Permission denied.".into())]);

    // Authorized caller replaces the external menu with !admin without menu_busy.
    say(0, "!admin");
    assert_ne!(id(0), 0);
    assert_ne!(id(0), external_id);
    assert!(messages().is_empty());
}
