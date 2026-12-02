use super::*;
use sdk::{MenuAction, MenuHandlerCallback, MenuId, MenuItemStyle};
use std::{cell::RefCell, collections::HashMap};

const TIMEOUT: i32 = 1;
const INTERRUPTED: i32 = 3;
const DESTROYED: i32 = 4;
const BACK: i32 = 5;

struct Menu {
    title: String,
    handler: MenuHandlerCallback,
    items: Vec<(String, MenuItemStyle)>,
    page_size: i32,
    back: bool,
    close: bool,
}

#[derive(Default)]
struct SdkMenus {
    available: bool,
    menu_enabled: bool,
    panels: [String; CLIENTS as usize],
    provider_loaded: bool,
    fail_hud: bool,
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
    name.as_str() == "custom_hud" && MENUS.with_borrow(|m| m.menu_enabled && m.available)
}

unsafe extern "C" fn create(title: &Str, handler: MenuHandlerCallback, kind: &Str) -> MenuId {
    assert_eq!(kind.as_str(), "custom_hud");
    MENUS.with_borrow_mut(|m| {
        if !m.menu_enabled {
            return 0;
        }
        m.next_id += 1;
        m.menus.insert(
            m.next_id,
            Menu {
                title: title.as_str().to_owned(),
                handler,
                items: Vec::new(),
                page_size: 0,
                back: false,
                close: true,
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
    name == b"imomoe_native_base"
        && constraint == b">=0.6.1"
        && MENUS.with_borrow(|m| m.provider_loaded)
}

unsafe extern "C" fn refresh(slot: i32, id: MenuId) -> bool {
    MENUS.with_borrow_mut(|m| {
        assert_eq!(m.active[slot as usize], id);
        m.refreshes.push((id, slot, m.offsets[slot as usize]));
    });
    true
}

unsafe extern "C" fn center(slot: i32, html: &Str, _: i32) {
    MENUS.with_borrow_mut(|m| m.panels[slot as usize] = html.as_str().to_owned());
}

fn panel(slot: i32) -> String {
    MENUS.with_borrow(|m| m.panels[slot as usize].clone())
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
    if id(slot) != 0 {
        cancel(slot, INTERRUPTED);
    }
    let (callback, fail) = MENUS.with_borrow_mut(|m| {
        m.active[slot as usize] = id_;
        m.offsets[slot as usize] = 0;
        m.prev_offsets[slot as usize].clear();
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
    MENUS.with_borrow_mut(|m| {
        let slot = slot as usize;
        let menu = &m.menus[&m.active[slot]];
        let offset = m.offsets[slot];
        let next = offset + menu.page_size;
        if next >= menu.items.len() as i32 {
            return false;
        }
        m.prev_offsets[slot].push(offset);
        m.offsets[slot] = next;
        true
    })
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
    MENUS.with_borrow_mut(|m| m.menus.remove(&id).is_some())
}

fn install() -> Session {
    let session = Session::start();
    MENUS.set(SdkMenus {
        available: true,
        menu_enabled: true,
        provider_loaded: true,
        ..SdkMenus::default()
    });
    plugify::init_is_loaded(provider_loaded as *const () as usize);
    unsafe {
        engine::__imomoe_native_base_RefreshCustomHudMenu = Some(refresh);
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
        sdk::__s2sdk_PrintCentreHtml = Some(center);
        sdk::__s2sdk_GetClientMenu = Some(active);
        sdk::__s2sdk_GetClientMenuOffset = Some(offset);
    }
    session
}

fn frame() {
    admin::with_state(admin::menu::frame).unwrap();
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
    say(0, "!admin hud");
    assert_ne!(id(0), 0);
}

#[test]
fn hud_requires_confirmed_assets_and_the_in_place_provider_with_chat_fallback() {
    let session = install();
    say(0, "!admin");
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Type a number in chat"));

    MENUS.with_borrow_mut(|m| m.available = false);
    say(0, "!admin hud");
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Type a number in chat"));

    MENUS.with_borrow_mut(|m| {
        m.available = true;
        m.provider_loaded = false;
    });
    say(0, "!admin");
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Type a number in chat"));

    MENUS.with_borrow_mut(|m| {
        m.provider_loaded = true;
        m.fail_hud = true;
    });
    say(0, "!admin");
    frame();
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Type a number in chat"));

    open_hud();
    click(0, "Player Commands");
    assert!(unsafe { next_page(0) });
    frame();
    cancel(0, INTERRUPTED);
    frame();
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Type a number in chat"));
    assert!(panel(0).contains("1. Swap team") && panel(0).contains("8. Previous"));
    assert_eq!(say(0, "8"), sdk::ResultType::Stop);
    assert!(panel(0).contains("1. Slap (no damage)"));

    open_hud();
    click(0, "Player Commands");
    MENUS.with_borrow_mut(|m| m.fail_hud = true);
    click(0, "Slap (no damage)");
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Choose player: Slap (no damage)"));

    open_hud();
    let path = session.dir.path().join("config/admin.jsonc");
    let config = fs::read_to_string(&path)
        .unwrap()
        .replace("\"auto\"", "\"chat\"");
    fs::write(&path, config).unwrap();
    admin::with_state(|state| state.reload().unwrap()).unwrap();
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Type a number in chat"));
    say(0, "!admin hud");
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("Type a number in chat"));
}

#[test]
fn hud_navigates_three_levels_back_one_step_and_runs_server_actions_directly() {
    let _session = install();
    open_hud();
    assert!(!inspect(0, |m| m.back || m.close));
    assert_eq!(
        labels(0),
        [
            "Player Commands",
            "Comms Commands",
            "Server & Match",
            "Close after action: ON"
        ]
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
    assert!(panel(1).contains("1. Comms Commands<br>2. Close after action: ON"));
    assert!(!panel(1).contains("Player Commands"));
    assert_eq!(say(1, "1"), Stop);
    assert!(panel(1).contains("1. Mute / Unmute<br>0. Back"));
    assert_eq!(say(1, "10"), Continue);
    assert_eq!(say(1, "1 extra"), Continue);
    assert_eq!(say(1, "1"), Stop);
    assert!(panel(1).contains(&format!("1. {PLAYER}<br>0. Back"))); // no protected, self or bots
    assert_eq!(say(1, "0"), Stop);
    assert!(panel(1).contains("1. Mute / Unmute<br>0. Back"));
    assert_eq!(say(1, "1"), Stop);
    assert_eq!(say(1, "1"), Stop);
    assert_eq!(panel(1), " ");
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
        say(1, "!admin hud");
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
    admin::lifecycle(admin::Lifecycle::Death(0));
    frame();
    assert_eq!(id(0), 0);
    open_hud();
    cancel(0, TIMEOUT);
    frame();
    assert_eq!(id(0), 0);
    MENUS.with_borrow(|m| assert!(m.menus.is_empty()));
}

#[test]
fn chat_preserves_plain_digits_and_safe_player_selection() {
    let _session = install();
    unsafe extern "C" fn unavailable_userid(_: i32) -> i32 {
        -1
    }
    unsafe {
        admin::imomoe_native_base::__imomoe_native_base_GetClientUserID = Some(unavailable_userid)
    };
    world(|w| w.zh_slot = Some(0));
    say(0, "!admin");
    assert!(
        panel(0).contains("1. 玩家管理<br>2. 通信管理<br>3. 服务器与对局<br>4. 选择后关闭：开")
    );
    say(0, "1");
    say(0, "1");
    assert!(panel(0).contains(&format!("1. {OP}<br>2. {DEPUTY}<br>3. {PLAYER}<br>0.")));
    world(|w| {
        w.names[2] = "Back in play".into();
        w.name_reads.clear();
    });
    say(0, "3");
    assert_eq!(world(|w| w.slapped.clone()), [2]);
    assert!(
        messages()
            .iter()
            .any(|(_, line)| line.contains("Back in play"))
    );
    assert_eq!(world(|w| w.name_reads.clone()), [2]);
}

#[test]
fn hud_toggles_patch_the_same_row_on_the_same_handle() {
    let _session = install();
    open_hud();
    let root = id(0);
    click(0, "Close after action: ON");
    assert_eq!(id(0), root);
    assert_eq!(labels(0)[3], "Close after action: OFF (stay open)");
    MENUS.with_borrow(|m| {
        assert_eq!(m.refreshes, [(root, 0, 0)]);
        assert_eq!(m.displays, [(root, 0, 0)]);
    });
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
fn close_preference_follows_the_connection_through_a_slot_swap_and_resets_on_end() {
    let _session = install();
    say(0, "!admin");
    assert_eq!(say(0, "4"), sdk::ResultType::Stop);
    assert!(panel(0).contains("4. Close after action: OFF"));
    say(1, "!admin");
    assert!(panel(1).contains("2. Close after action: ON"));

    admin::lifecycle(admin::Lifecycle::Disconnect(0));
    admin::lifecycle(admin::Lifecycle::Disconnect(1));
    admin::lifecycle(admin::Lifecycle::MapEnd);
    world(|w| w.accounts.swap(0, 1));

    say(1, "!admin");
    assert!(panel(1).contains("4. Close after action: OFF"));
    say(0, "!admin");
    assert!(panel(0).contains("2. Close after action: ON"));
    say(0, "2");

    admin::with_state(|_| {
        unsafe { admin::on_session_end(1, Reason::Kicked) };
        // By the time the deferred lifecycle event runs, the slot has a
        // different account. The preference must be removed from its owner.
        world(|w| w.accounts.swap(0, 1));
    })
    .unwrap();
    say(0, "!admin");
    assert!(panel(0).contains("4. Close after action: ON"));
    say(1, "!admin");
    assert!(panel(1).contains("2. Close after action: OFF"));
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
        say(slot, if slot == 0 { "4" } else { "2" });
        assert!(panel(slot).contains("Close after action: OFF"));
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
    assert!(panel(1).contains("4. Close after action: ON"));
    say(0, "!admin");
    assert!(panel(0).contains("2. Close after action: OFF"));
}

#[test]
fn stale_hud_mute_rejects_a_delayed_click_on_the_old_handle() {
    let _session = install();
    install_roster();
    let player = "Bench 10";
    let target_slot = 10;
    for slot in [0, 1] {
        say(slot, "!admin hud");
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
    say(1, "!admin hud");
    click(1, "Comms Commands");
    click(1, "Mute / Unmute");
    world(|w| {
        w.revoked_mute = Some(ACCOUNT + 1);
        w.deputy_slap = true;
    });
    back(1);
    assert_eq!(labels(1), ["Player Commands", "Close after action: ON"]);

    click(1, "Player Commands");
    click(1, "Slap (no damage)");
    world(|w| w.deputy_slap = false);
    back(1);
    assert_eq!(id(1), 0);
    assert_eq!(messages(), [(1, "Permission denied.".into())]);
}

#[test]
fn server_reload_keeps_the_current_view_when_switching_to_chat() {
    let session = install();
    open_hud();
    click(0, "Close after action: ON");
    click(0, "Server & Match");
    let path = session.dir.path().join("config/admin.jsonc");
    let config = fs::read_to_string(&path)
        .unwrap()
        .replace("\"auto\"", "\"chat\"")
        .replace("\"close_on_select\": true", "\"close_on_select\": false");
    fs::write(path, config).unwrap();

    click(0, "Reload config");
    assert_eq!(id(0), 0);
    assert!(panel(0).contains("<b>Server &amp; Match</b>"));
    assert_eq!(say(0, "1"), sdk::ResultType::Stop);
    assert!(panel(0).contains("1. Pause match"));
    say(1, "!admin");
    assert!(panel(1).contains("2. Close after action: OFF"));
    say(0, "0");
    say(0, "4");
    assert!(panel(0).contains("4. Close after action: ON"));
    say(0, "3");
    say(0, "2");
    assert_eq!(panel(0), " ");
    assert_eq!(
        world(|w| w.commands.clone()),
        ["mp_pause_match", "mp_unpause_match"]
    );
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
fn digit_menu_works_with_sdk_menus_disabled_and_keeps_both_page_histories() {
    let _session = install();
    install_roster();
    MENUS.with_borrow_mut(|m| m.menu_enabled = false);

    say(0, "!admin hud");
    assert!(panel(0).contains("Type a number in chat"));
    say(0, "4");
    say(0, "1");
    say(0, "9");
    assert!(panel(0).contains("2. Kick<br>8. Previous"));
    say(0, "2");
    say(0, "9");
    assert!(panel(0).contains("2. Bench 9"));
    say(0, "2");
    let refreshed = panel(0);
    assert!(refreshed.contains("2. Player left (disabled)"));
    assert!(refreshed.contains("3. Bench 10<br>8. Previous"));
    assert_eq!(
        world(|w| w.kicks.iter().map(|k| k.0).collect::<Vec<_>>()),
        [9]
    );
    assert_eq!(say(0, "8"), sdk::ResultType::Stop);
    assert!(panel(0).contains("9. Next"));
    say(0, "0");
    assert!(panel(0).contains("2. Kick<br>8. Previous"));
    say(0, "8");
    assert!(panel(0).contains("1. Slap (no damage)"));
    MENUS.with_borrow(|m| assert!(m.displays.is_empty()));
}

#[test]
fn disconnect_and_kick_disable_original_absolute_rows_on_page_two() {
    let _session = install();
    install_roster();
    open_hud();
    click(0, "Close after action: ON");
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
