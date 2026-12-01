use super::*;
use sdk::{MenuAction, MenuHandlerCallback, MenuId, MenuItemStyle};
use std::{cell::RefCell, collections::HashMap};

const EXIT: i32 = 0;
const INTERRUPTED: i32 = 3;
const DESTROYED: i32 = 4;

struct Menu {
    title: String,
    handler: MenuHandlerCallback,
    items: Vec<(String, MenuItemStyle)>,
    page_size: i32,
    back: bool,
}

#[derive(Default)]
struct SdkMenus {
    available: bool,
    provider_loaded: bool,
    fail_display: bool,
    next_id: MenuId,
    menus: HashMap<MenuId, Menu>,
    active: [MenuId; CLIENTS as usize],
    offsets: [i32; CLIENTS as usize],
    redraws: Vec<(MenuId, i32, i32)>,
}

thread_local! {
    static MENUS: RefCell<SdkMenus> = RefCell::default();
}

unsafe extern "C" fn available(name: &Str) -> bool {
    name.as_str() == "custom_hud" && MENUS.with_borrow(|m| m.available)
}

unsafe extern "C" fn create(title: &Str, handler: MenuHandlerCallback, kind: &Str) -> MenuId {
    if kind.as_str() != "custom_hud" {
        return 0;
    }
    MENUS.with_borrow_mut(|m| {
        m.next_id += 1;
        m.menus.insert(
            m.next_id,
            Menu {
                title: title.as_str().to_owned(),
                handler,
                items: Vec::new(),
                page_size: 0,
                back: false,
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
        && constraint == b">=0.6.0"
        && MENUS.with_borrow(|m| m.provider_loaded)
}

unsafe extern "C" fn refresh(slot: i32, id: MenuId) -> bool {
    MENUS.with_borrow_mut(|m| {
        assert_eq!(m.active[slot as usize], id);
        m.redraws.push((id, slot, m.offsets[slot as usize]));
    });
    true
}

fn event(slot: i32, action: MenuAction, param: i32) {
    let (id, callback) = MENUS.with_borrow_mut(|m| {
        let id = std::mem::take(&mut m.active[slot as usize]);
        (id, m.menus[&id].handler)
    });
    unsafe { callback(id, action, slot, param) };
}

unsafe extern "C" fn display(id: MenuId, slot: i32, _: i32) -> bool {
    let fail = MENUS.with_borrow_mut(|m| {
        m.active[slot as usize] = id;
        m.offsets[slot as usize] = 0;
        std::mem::take(&mut m.fail_display)
    });
    if fail {
        // Like S2SDK's void backend display callback: cancel even though
        // DisplayMenu later returns true.
        event(slot, MenuAction::Cancel, INTERRUPTED);
    }
    true
}

unsafe extern "C" fn active(slot: i32) -> MenuId {
    MENUS.with_borrow(|m| m.active[slot as usize])
}

unsafe extern "C" fn offset(slot: i32) -> i32 {
    MENUS.with_borrow(|m| m.offsets[slot as usize])
}

unsafe extern "C" fn destroy(id: MenuId) -> bool {
    let slot = MENUS.with_borrow(|m| m.active.iter().position(|&active| active == id));
    if let Some(slot) = slot {
        event(slot as i32, MenuAction::Cancel, DESTROYED);
    }
    MENUS.with_borrow_mut(|m| m.menus.remove(&id).is_some())
}

fn install() -> Session {
    let session = Session::start();
    MENUS.set(SdkMenus {
        available: true,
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
        sdk::__s2sdk_AddMenuItem = Some(add);
        sdk::__s2sdk_SetMenuItemDisplay = Some(set_label);
        sdk::__s2sdk_SetMenuItemStyle = Some(set_style);
        sdk::__s2sdk_DisplayMenu = Some(display);
        sdk::__s2sdk_GetClientMenu = Some(active);
        sdk::__s2sdk_GetClientMenuOffset = Some(offset);
    }
    session
}

fn frame() {
    admin::with_state(admin::menu::frame).unwrap();
}

fn menu_count() -> usize {
    MENUS.with_borrow(|m| m.menus.len())
}

#[test]
fn hud_requires_confirmation_and_falls_back_on_unavailable_backend_or_render_failure() {
    let _session = install();
    assert_eq!(say(0, "!admin"), sdk::ResultType::Stop);
    assert_eq!(menu_count(), 0);
    assert!(panel(0).contains("Type a number in chat"));

    MENUS.with_borrow_mut(|m| m.available = false);
    say(0, "!admin hud");
    assert_eq!(menu_count(), 0);
    assert!(panel(0).contains("Type a number in chat"));

    MENUS.with_borrow_mut(|m| {
        m.available = true;
        m.provider_loaded = false;
    });
    say(0, "!admin");
    assert_eq!(menu_count(), 0);
    assert!(panel(0).contains("Type a number in chat"));

    MENUS.with_borrow_mut(|m| {
        m.provider_loaded = true;
        m.fail_display = true;
    });
    say(0, "!admin");
    frame();
    assert_eq!(menu_count(), 0);
    assert!(panel(0).contains("Type a number in chat"));

    say(0, "!admin");
    MENUS.with_borrow_mut(|m| {
        let page = &m.menus[&m.active[0]];
        assert_eq!(page.title, "Admin menu");
        assert_eq!(page.page_size, 7);
        assert_eq!(page.items[7].0, "Bring player");
        m.offsets[0] = 7;
    });
    frame();
    event(0, MenuAction::Cancel, INTERRUPTED);
    frame();
    assert_eq!(menu_count(), 0);
    let second = panel(0);
    assert!(second.contains("1. Bring player") && !second.contains("Slap"));

    say(0, "!admin chat");
    say(0, "!admin");
    assert_eq!(menu_count(), 0);
    assert!(panel(0).contains("1. Slap"));
}

#[test]
fn hud_ignores_replaced_menu_selection_and_reused_target_and_releases_on_lifecycle() {
    let session = install();
    say(0, "!admin hud");
    event(0, MenuAction::Select, 0);
    // Before the deferred click runs, opening again replaces its SDK menu ID.
    say(0, "!admin");
    frame();
    MENUS.with_borrow(|m| assert_eq!(m.menus[&m.active[0]].title, "Admin menu"));

    event(0, MenuAction::Select, 3); // gag
    frame();
    MENUS.with_borrow(|m| {
        let page = &m.menus[&m.active[0]];
        assert!(page.back);
        assert_eq!(
            page.items
                .iter()
                .map(|row| row.0.as_str())
                .collect::<Vec<_>>(),
            [DEPUTY, PLAYER],
        );
    });
    admin::lifecycle(admin::Lifecycle::Disconnect(2));
    world(|w| w.accounts[2] = ACCOUNT + 9);
    event(0, MenuAction::Select, 1);
    frame();
    assert!(messages().contains(&(0, "No matching player.".into())));
    assert!(!admin::IsClientGagged(2));

    say(0, "!admin");
    assert_eq!(menu_count(), 1);
    admin::lifecycle(admin::Lifecycle::Death(0));
    frame();
    assert_eq!(menu_count(), 0);

    say(0, "!admin");
    assert_eq!(menu_count(), 1);
    event(0, MenuAction::Cancel, EXIT);
    frame();
    assert_eq!(menu_count(), 0);

    say(0, "!admin");
    let path = session.dir.path().join("config/admin.jsonc");
    let config = fs::read_to_string(&path)
        .unwrap()
        .replace("\"auto\"", "\"chat\"");
    fs::write(&path, config).unwrap();
    admin::with_state(|state| state.reload().unwrap()).unwrap();
    assert_eq!(menu_count(), 0);
    assert!(panel(0).contains("Type a number in chat"));
    say(0, "!admin hud");
    assert_eq!(menu_count(), 0);
}

#[test]
fn disconnected_target_is_disabled_at_its_original_index_and_only_visible_page_redraws() {
    let _session = install();
    unsafe extern "C" fn count() -> i32 {
        10
    }
    unsafe extern "C" fn in_game(slot: i32) -> bool {
        (0..10).contains(&slot)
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
    unsafe {
        sdk::__s2sdk_GetMaxClients = Some(count);
        sdk::__s2sdk_IsClientConnected = Some(in_game);
        sdk::__s2sdk_IsClientInGame = Some(in_game);
        sdk::__s2sdk_IsClientAuthorized = Some(in_game);
        sdk::__s2sdk_GetClientSteamID64 = Some(roster_account);
        sdk::__s2sdk_GetClientName = Some(roster_name);
        sdk::__s2sdk_GetClientTeam = Some(roster_team);
        sdk::__s2sdk_IsClientAlive = Some(in_game);
    }

    say(0, "!admin hud");
    event(0, MenuAction::Select, 0); // slap: above fixture has ten eligible targets
    frame();
    let id = MENUS.with_borrow(|m| {
        let id = m.active[0];
        assert_eq!(m.menus[&id].items[7].0, "Bench 7");
        id
    });
    admin::lifecycle(admin::Lifecycle::Disconnect(8));
    MENUS.with_borrow_mut(|m| {
        assert_eq!(
            m.menus[&id].items[8],
            ("Player left".into(), MenuItemStyle::Disabled)
        );
        assert!(
            m.redraws.is_empty(),
            "off-page updates don't replace the visible HUD"
        );
        m.offsets[0] = 7;
    });
    // Disconnect the visible row while already on page two, before Admin's frame
    // poll has cached that offset.
    admin::lifecycle(admin::Lifecycle::Disconnect(9));
    MENUS.with_borrow(|m| {
        assert_eq!(
            m.menus[&id].items[9],
            ("Player left".into(), MenuItemStyle::Disabled)
        );
        assert_eq!(m.menus[&id].items.len(), 10);
        assert_eq!(
            m.menus[&id].items[7],
            ("Bench 7".into(), MenuItemStyle::Default)
        );
        assert_eq!(m.redraws, [(id, 0, 7)]);
        assert_eq!(m.active[0], id);
    });
    event(0, MenuAction::Select, 9);
    frame();
    assert!(messages().contains(&(0, "No matching player.".into())));
    assert!(world(|w| w.slapped.is_empty()));
}
