use crate::{
    config::is_chinese, dispatch, engine, menu_config::MenuBackend, s2sdk as sdk, state::State,
};
use imomoe_admin_core::{
    command::{Command, lookup},
    target::{Actor, Player},
};
use plugify::Str;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fmt::Write as _,
    time::Instant,
};

const HUD: &str = "custom_hud";

const PAGE_SIZE: usize = 7;
const SECONDS: i32 = 20;
// MenuHandlerCallback carries cancel reasons in an untyped int32 parameter.
const INTERRUPTED: i32 = 3;
const EXIT_BACK: i32 = 5;

struct AdminAction {
    name: &'static str,
    label: (&'static str, &'static str),
}

impl AdminAction {
    fn command(&self) -> &'static Command {
        lookup(self.name, false).expect("menu action must be in the command directory")
    }
}

// Only actions that can execute with one selected target and their command defaults.
const ACTIONS: &[AdminAction] = &[
    AdminAction {
        name: "slap",
        label: ("拍击（无伤害）", "Slap (no damage)"),
    },
    AdminAction {
        name: "mute",
        label: ("禁麦", "Mute voice"),
    },
    AdminAction {
        name: "unmute",
        label: ("解除禁麦", "Unmute voice"),
    },
    AdminAction {
        name: "gag",
        label: ("禁言", "Block text chat"),
    },
    AdminAction {
        name: "ungag",
        label: ("解除禁言", "Restore text chat"),
    },
    AdminAction {
        name: "silence",
        label: ("禁麦并禁言", "Block voice and text"),
    },
    AdminAction {
        name: "unsilence",
        label: ("解除禁麦和禁言", "Restore voice and text"),
    },
    AdminAction {
        name: "bring",
        label: ("拉到身边", "Bring player"),
    },
    AdminAction {
        name: "respawn",
        label: ("复活", "Respawn player"),
    },
];

enum View {
    Actions(Vec<&'static AdminAction>),
    Targets(&'static AdminAction, Vec<Option<Player>>),
}

impl View {
    fn len(&self) -> usize {
        match self {
            Self::Actions(actions) => actions.len(),
            Self::Targets(_, players) => players.len(),
        }
    }

    fn is_back(&self) -> bool {
        matches!(self, Self::Targets(..))
    }

    fn title(&self, zh: bool) -> String {
        match self {
            Self::Actions(_) => text(zh, "管理菜单", "Admin menu").to_owned(),
            Self::Targets(action, _) => format!(
                "{}: {}",
                text(zh, "选择玩家", "Choose player"),
                text(zh, action.label.0, action.label.1),
            ),
        }
    }

    fn item(&self, row: usize, zh: bool) -> (&str, sdk::MenuItemStyle) {
        match self {
            Self::Actions(actions) => {
                let (label_zh, label_en) = actions[row].label;
                (text(zh, label_zh, label_en), sdk::MenuItemStyle::Default)
            }
            Self::Targets(_, players) => match &players[row] {
                Some(player) => (&player.name, sdk::MenuItemStyle::Default),
                None => (
                    text(zh, "玩家已离开", "Player left"),
                    sdk::MenuItemStyle::Disabled,
                ),
            },
        }
    }
}

fn text<'a>(zh: bool, cn: &'a str, en: &'a str) -> &'a str {
    if zh { cn } else { en }
}

fn chinese(slot: i32) -> bool {
    is_chinese(engine::phrase_language(Actor::Player(slot)).as_str())
}

struct Session {
    view: View,
    page: usize,
    shown: Instant,
    hud: Option<sdk::MenuId>,
}

impl Session {
    fn new(view: View) -> Self {
        Self {
            view,
            page: 0,
            shown: Instant::now(),
            hud: None,
        }
    }

    fn has_next(&self) -> bool {
        (self.page + 1) * PAGE_SIZE < self.view.len()
    }

    fn display_chat(&mut self, slot: i32) {
        let zh = chinese(slot);
        let mut html = format!(
            "<b>{}</b><br>{}<br>",
            self.view.title(zh),
            text(zh, "在聊天中输入数字", "Type a number in chat"),
        );
        let start = self.page * PAGE_SIZE;
        for row in start..(start + PAGE_SIZE).min(self.view.len()) {
            let number = row - start + 1;
            let (label, _) = self.view.item(row, zh);
            write!(html, "{number}. {}<br>", escape(label)).unwrap();
        }
        if self.page > 0 {
            write!(html, "8. {}<br>", text(zh, "上一页", "Previous")).unwrap();
        }
        if self.has_next() {
            write!(html, "9. {}<br>", text(zh, "下一页", "Next")).unwrap();
        }
        let exit = if self.view.is_back() {
            text(zh, "返回", "Back")
        } else {
            text(zh, "退出", "Exit")
        };
        write!(html, "0. {exit}").unwrap();
        sdk::PrintCentreHtml(slot, &Str::from_str(&html), SECONDS);
        self.shown = Instant::now();
    }

    fn display_hud(&mut self, slot: i32) -> bool {
        let zh = chinese(slot);
        let id = sdk::CreateMenu(
            &Str::from_str(&self.view.title(zh)),
            on_menu,
            &Str::from_str(HUD),
        );
        if id == 0 {
            return false;
        }
        self.hud = Some(id);
        // Keep target slots stable until this handle ends. Never reorder after rendering.
        let info = Str::new();
        let built = sdk::SetMenuPagination(id, PAGE_SIZE as i32)
            && sdk::SetMenuExitBackButton(id, self.view.is_back())
            && (0..self.view.len()).all(|row| {
                let (label, style) = self.view.item(row, zh);
                sdk::AddMenuItem(id, &info, &Str::from_str(label), style) == row as i32
            });
        if built && sdk::DisplayMenu(id, slot, SECONDS) && sdk::GetClientMenu(slot) == id {
            return true;
        }
        // A display callback can synchronously cancel the SDK session.
        self.destroy_hud();
        false
    }

    fn destroy_hud(&mut self) {
        if let Some(id) = self.hud.take() {
            sdk::DestroyMenu(id);
        }
    }

    fn invalidate_target(&mut self, viewer: i32, disconnected: i32) {
        let View::Targets(_, players) = &mut self.view else {
            return;
        };
        let Some(row) = players.iter().position(|player| {
            player
                .as_ref()
                .is_some_and(|player| player.slot == disconnected)
        }) else {
            return;
        };
        // The absolute index remains stable, including for selections already queued.
        players[row] = None;
        let Some(id) = self.hud.filter(|&id| sdk::GetClientMenu(viewer) == id) else {
            return;
        };

        let (label, style) = self.view.item(row, chinese(viewer));
        let offset = sdk::GetClientMenuOffset(viewer) as usize;
        self.page = offset / PAGE_SIZE;
        let visible = (offset..offset + PAGE_SIZE).contains(&row);
        let updated = sdk::SetMenuItemStyle(id, row as i32, style)
            && sdk::SetMenuItemDisplay(id, row as i32, &Str::from_str(label));
        if !updated
            || visible
                && !engine::custom_hud_refresh()
                    .is_some_and(|refresh| unsafe { refresh(viewer, id) })
        {
            self.destroy_hud();
            self.display_chat(viewer);
        }
    }
}

fn escape(text: &str) -> String {
    let mut html = String::new();
    for ch in text.chars().take(40) {
        match ch {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            ch => html.push(ch),
        }
    }
    html
}

#[derive(Default)]
pub struct Menus {
    sessions: HashMap<i32, Session>,
    confirmed: HashSet<i32>,
}

impl Menus {
    pub fn disconnect(&mut self, slot: i32) {
        self.close(slot, false);
        self.confirmed.remove(&slot);
        for (&viewer, session) in &mut self.sessions {
            session.invalidate_target(viewer, slot);
        }
    }

    pub fn close_hud(&mut self, slot: i32) {
        if self
            .sessions
            .get(&slot)
            .is_some_and(|session| session.hud.is_some())
        {
            self.close(slot, false);
        }
    }

    pub fn force_chat(&mut self) {
        self.confirmed.clear();
        for (&slot, session) in &mut self.sessions {
            if session.hud.is_some() {
                session.destroy_hud();
                if engine::online(slot) {
                    session.display_chat(slot);
                }
            }
        }
    }

    pub fn clear(&mut self) {
        for (slot, mut session) in self.sessions.drain() {
            if session.hud.is_some() {
                session.destroy_hud();
            } else if session.shown.elapsed().as_secs() < SECONDS as u64 && engine::online(slot) {
                hide(slot);
            }
        }
        self.confirmed.clear();
        MENU_EVENTS.take();
    }

    fn close(&mut self, slot: i32, hide_chat: bool) {
        if let Some(mut session) = self.sessions.remove(&slot) {
            if session.hud.is_some() {
                session.destroy_hud();
            } else if hide_chat {
                hide(slot);
            }
        }
    }

    fn display(&mut self, slot: i32, mut session: Session, backend: MenuBackend) {
        let use_hud = backend == MenuBackend::Auto
            && self.confirmed.contains(&slot)
            && sdk::IsMenuTypeRegistered(&Str::from_str(HUD))
            && engine::custom_hud_refresh().is_some();
        if !use_hud || !session.display_hud(slot) {
            session.display_chat(slot);
        }
        self.sessions.insert(slot, session);
    }
}

fn hide(slot: i32) {
    sdk::PrintCentreHtml(slot, &Str::from_str(" "), 1);
}

pub fn open(state: &mut State, actor: Actor, mode: Option<&str>) {
    let Actor::Player(slot) = actor else {
        state.reply(actor, "player_only", "");
        return;
    };
    let id = engine::account(slot);
    let mut grants = HashMap::new();
    let mut allows = |node: &'static str| {
        *grants
            .entry(node)
            .or_insert_with(|| id.is_some_and(|id| engine::account_allowed(id, node)))
    };
    let actions: Vec<_> = ACTIONS
        .iter()
        .filter(|a| a.command().permitted_by(&mut allows))
        .collect();
    state.menus.close(slot, true);
    if actions.is_empty() {
        state.reply(actor, "denied", "");
        return;
    }
    let backend = state.config.admin.menu.backend;
    if mode.is_some_and(|mode| mode.eq_ignore_ascii_case("chat")) {
        state.menus.confirmed.remove(&slot);
    } else if backend == MenuBackend::Auto
        && mode.is_some_and(|mode| mode.eq_ignore_ascii_case("hud"))
    {
        state.menus.confirmed.insert(slot);
    }
    state
        .menus
        .display(slot, Session::new(View::Actions(actions)), backend);
}

pub fn input(state: &mut State, actor: Actor, text: &str) -> bool {
    let Actor::Player(slot) = actor else {
        return false;
    };
    let [digit @ b'0'..=b'9'] = *text.as_bytes() else {
        return false;
    };
    if !state
        .menus
        .sessions
        .get(&slot)
        .is_some_and(|session| session.hud.is_none())
    {
        return false;
    }
    let mut session = state.menus.sessions.remove(&slot).unwrap();
    if session.shown.elapsed().as_secs() >= SECONDS as u64 {
        return false;
    }
    match digit {
        b'0' => {
            hide(slot);
            if session.view.is_back() {
                open(state, actor, None);
            }
            return true;
        }
        b'8' if session.page > 0 => session.page -= 1,
        b'9' if session.has_next() => session.page += 1,
        b'1'..=b'7' => {
            let row = session.page * PAGE_SIZE + usize::from(digit - b'1');
            if row >= session.view.len() {
                state.menus.sessions.insert(slot, session);
                return false;
            }
            let Some(next) = select(state, slot, session, row, true) else {
                return true;
            };
            session = next;
        }
        _ => {
            state.menus.sessions.insert(slot, session);
            return false;
        }
    }
    session.display_chat(slot);
    state.menus.sessions.insert(slot, session);
    true
}

fn select(
    state: &mut State,
    slot: i32,
    session: Session,
    row: usize,
    hide_chat: bool,
) -> Option<Session> {
    let actor = Actor::Player(slot);
    match &session.view {
        View::Actions(actions) => {
            let action = actions[row];
            let cmd = action.command();
            if !dispatch::authorized(actor, cmd) {
                if hide_chat {
                    hide(slot);
                }
                state.reply(actor, "denied", "");
                return None;
            }
            let players: Vec<_> = engine::players()
                .into_iter()
                .filter(|p| {
                    p.steam_id.is_some() || (p.bot && dispatch::online_punishments(cmd).is_empty())
                })
                .filter(|p| p.slot != slot || state.config.admin.allow_self.contains(cmd.name))
                .map(Some)
                .collect();
            if players.is_empty() {
                state.reply(actor, "not_found", "");
                Some(session)
            } else {
                Some(Session::new(View::Targets(action, players)))
            }
        }
        View::Targets(action, players) => {
            if hide_chat {
                hide(slot);
            }
            if let Some(target) = &players[row] {
                dispatch::run_menu(state, actor, action.command(), target);
            } else {
                state.reply(actor, "not_found", "");
            }
            None
        }
    }
}

struct MenuEvent {
    id: sdk::MenuId,
    action: sdk::MenuAction,
    slot: i32,
    param: i32,
}

thread_local! {
    static MENU_EVENTS: RefCell<Vec<MenuEvent>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn on_menu(id: sdk::MenuId, action: sdk::MenuAction, slot: i32, param: i32) {
    // S2SDK may invoke this from DisplayMenu, DestroyMenu, or a native input
    // callback. Process outside that call stack, never reenter a borrowed State.
    if matches!(action, sdk::MenuAction::Select | sdk::MenuAction::Cancel) {
        MENU_EVENTS.with_borrow_mut(|event| {
            event.push(MenuEvent {
                id,
                action,
                slot,
                param,
            })
        });
    }
}

pub fn frame(state: &mut State) {
    for MenuEvent {
        id,
        action,
        slot,
        param,
    } in MENU_EVENTS.take()
    {
        if !state
            .menus
            .sessions
            .get(&slot)
            .is_some_and(|session| session.hud == Some(id))
        {
            continue;
        }
        let mut session = state.menus.sessions.remove(&slot).unwrap();
        session.destroy_hud();
        if !engine::online(slot) {
            continue;
        }
        let actor = Actor::Player(slot);
        match action {
            sdk::MenuAction::Select if (0..session.view.len() as i32).contains(&param) => {
                if let Some(next) = select(state, slot, session, param as usize, false) {
                    state
                        .menus
                        .display(slot, next, state.config.admin.menu.backend);
                }
            }
            sdk::MenuAction::Cancel if param == EXIT_BACK => {
                open(state, actor, None);
            }
            sdk::MenuAction::Cancel if param == INTERRUPTED && sdk::GetClientMenu(slot) == 0 => {
                session.display_chat(slot);
                state.menus.sessions.insert(slot, session);
            }
            _ => {}
        }
    }

    for (&slot, session) in &mut state.menus.sessions {
        if let Some(id) = session.hud
            && sdk::GetClientMenu(slot) == id
        {
            // Retain the last displayed page if the following native redraw fails.
            session.page = sdk::GetClientMenuOffset(slot) as usize / PAGE_SIZE;
        }
    }
}
