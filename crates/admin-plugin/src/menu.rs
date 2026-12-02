use crate::{
    config::is_chinese,
    dispatch, engine, imomoe_native_base as native,
    menu_config::MenuBackend,
    s2sdk as sdk,
    state::{self, Result, State},
};
use imomoe_admin_core::{
    command::{Command, lookup},
    target::{Actor, Player, individual_steam_id},
};
use plugify::Str;
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{HashMap, HashSet},
    fmt::Write as _,
    time::{Duration, Instant},
};

const HUD: &str = "custom_hud";
const PAGE_SIZE: i32 = 7;
const SECONDS: i32 = 20;
const CHAT_TIMEOUT: Duration = Duration::from_secs(SECONDS as u64);
// MenuHandlerCallback carries cancel reasons in an untyped int32 parameter.
const INTERRUPTED: i32 = 3;
const EXIT_BACK: i32 = 5;

type Label = (&'static str, &'static str);

fn text(zh: bool, label: Label) -> &'static str {
    if zh { label.0 } else { label.1 }
}

#[derive(Clone, Copy)]
enum Category {
    Player,
    Comms,
    Server,
}

const CATEGORIES: [Category; 3] = [Category::Player, Category::Comms, Category::Server];

impl Category {
    fn label(self) -> Label {
        match self {
            Self::Player => ("玩家管理", "Player Commands"),
            Self::Comms => ("通信管理", "Comms Commands"),
            Self::Server => ("服务器与对局", "Server & Match"),
        }
    }

    fn actions(self) -> &'static [AdminAction] {
        match self {
            Self::Player => {
                const {
                    &[
                        AdminAction::plain("slap", ("拍击（无伤害）", "Slap (no damage)")),
                        AdminAction::plain("slay", ("处死", "Slay")),
                        AdminAction::plain("respawn", ("复活", "Respawn")),
                        AdminAction::toggle(
                            "freeze",
                            "unfreeze",
                            ("冻结 / 解冻", "Freeze / Unfreeze"),
                            ("已冻结", "Frozen"),
                        ),
                        AdminAction::toggle(
                            "noclip",
                            "noclip",
                            ("穿墙开关", "Toggle noclip"),
                            ("穿墙中", "Noclip"),
                        ),
                        AdminAction::plain("bring", ("拉到身边", "Bring")),
                        AdminAction::plain("goto", ("传送过去", "Goto")),
                        AdminAction::plain("swap", ("切换队伍", "Swap team")),
                        AdminAction::plain("kick", ("踢出玩家", "Kick")),
                    ]
                }
            }
            Self::Comms => {
                const {
                    &[
                        AdminAction::toggle(
                            "mute",
                            "unmute",
                            ("禁麦 / 解除禁麦", "Mute / Unmute"),
                            ("已禁麦", "Muted"),
                        ),
                        AdminAction::toggle(
                            "gag",
                            "ungag",
                            ("禁言 / 解除禁言", "Gag / Ungag"),
                            ("已禁言", "Gagged"),
                        ),
                        AdminAction::toggle(
                            "silence",
                            "unsilence",
                            ("禁麦并禁言 / 解除双禁", "Silence / Unsilence"),
                            ("已双禁", "Silenced"),
                        ),
                    ]
                }
            }
            Self::Server => {
                const {
                    &[
                        AdminAction::plain("pause", ("暂停对局", "Pause match")),
                        AdminAction::plain("unpause", ("继续对局", "Unpause match")),
                        AdminAction::plain("restart", ("重新开始对局", "Restart match")),
                        AdminAction::plain("reload", ("重载管理配置", "Reload config")),
                    ]
                }
            }
        }
    }
}

struct AdminAction {
    name: &'static str,
    label: Label,
    toggle: Option<Toggle>,
}

struct Toggle {
    reverse: &'static str,
    badge: Label,
}

impl AdminAction {
    const fn plain(name: &'static str, label: Label) -> Self {
        Self {
            name,
            label,
            toggle: None,
        }
    }

    const fn toggle(name: &'static str, reverse: &'static str, label: Label, badge: Label) -> Self {
        Self {
            name,
            label,
            toggle: Some(Toggle { reverse, badge }),
        }
    }

    fn command(&self, active: bool) -> &'static Command {
        let name = match &self.toggle {
            Some(toggle) if active => toggle.reverse,
            _ => self.name,
        };
        lookup(name, false).expect("menu action must be in the command directory")
    }

    fn active(&self, state: &State, player: &Player) -> Result<bool> {
        if self.toggle.is_none() {
            return Ok(false);
        }
        match self.name {
            "freeze" => Ok(state.has_movement(player.slot, sdk::MoveType::None)),
            "noclip" => Ok(state.has_movement(player.slot, sdk::MoveType::Noclip)),
            _ => {
                let kinds = dispatch::online_punishments(self.command(false));
                if let Some(id) = player.steam_id.filter(|_| !kinds.is_empty()) {
                    let active = state.store.active(id, state::now())?;
                    return Ok(kinds
                        .iter()
                        .all(|kind| active.iter().any(|row| row.kind == *kind)));
                }
                Ok(false)
            }
        }
    }
}

struct TargetRow {
    player: Player,
    was_active: bool,
    enabled: bool,
}

enum View {
    Categories(Vec<Category>),
    Actions(Category, Vec<&'static AdminAction>),
    Targets(Category, &'static AdminAction, Vec<Option<TargetRow>>),
}

impl View {
    fn len(&self) -> usize {
        match self {
            Self::Categories(categories) => categories.len() + 1,
            Self::Actions(_, actions) => actions.len(),
            Self::Targets(_, _, rows) => rows.len(),
        }
    }

    fn is_back(&self) -> bool {
        !matches!(self, Self::Categories(_))
    }

    fn executes_action(&self) -> bool {
        matches!(self, Self::Targets(..) | Self::Actions(Category::Server, _))
    }

    fn is_toggle(&self) -> bool {
        matches!(self, Self::Targets(_, action, _) if action.toggle.is_some())
    }

    fn title(&self, zh: bool) -> String {
        match self {
            Self::Categories(_) => text(zh, ("管理菜单", "Admin menu")).into(),
            Self::Actions(category, _) => text(zh, category.label()).into(),
            Self::Targets(_, action, _) => format!(
                "{}: {}",
                text(zh, ("选择玩家", "Choose player")),
                text(zh, action.label),
            ),
        }
    }

    fn item(&self, row: usize, zh: bool, close: bool) -> (Cow<'_, str>, sdk::MenuItemStyle) {
        use sdk::MenuItemStyle::{Default, Disabled};
        let label = match self {
            Self::Categories(categories) => categories.get(row).map_or_else(
                || {
                    if close {
                        ("选择后关闭：开", "Close after action: ON")
                    } else {
                        (
                            "选择后关闭：关（连续操作）",
                            "Close after action: OFF (stay open)",
                        )
                    }
                },
                |category| category.label(),
            ),
            Self::Actions(_, actions) => actions[row].label,
            Self::Targets(_, action, rows) => {
                let Some(target) = &rows[row] else {
                    return (text(zh, ("玩家已离开", "Player left")).into(), Disabled);
                };
                let style = if target.enabled { Default } else { Disabled };
                let label = match &action.toggle {
                    Some(toggle) if target.was_active => {
                        format!("[{}] {}", text(zh, toggle.badge), target.player.name).into()
                    }
                    _ => Cow::Borrowed(target.player.name.as_str()),
                };
                return (label, style);
            }
        };
        (text(zh, label).into(), Default)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Connection {
    Account(u64),
    UserId(i32),
}

#[derive(Clone, Copy)]
pub(crate) struct ConnectionSnapshot {
    pub account: Option<u64>,
    userid: Option<i32>,
}

impl ConnectionSnapshot {
    pub(crate) fn at(slot: i32) -> Self {
        let account = sdk::IsClientAuthorized(slot).then(|| sdk::GetClientSteamID64(slot));
        Self::with_account(slot, account)
    }

    pub(crate) fn with_account(slot: i32, account: Option<u64>) -> Self {
        let userid = native::GetClientUserID(slot);
        Self {
            account: account.and_then(individual_steam_id),
            userid: (userid >= 0).then_some(userid),
        }
    }

    fn key(self) -> Option<Connection> {
        self.account
            .map(Connection::Account)
            .or_else(|| self.userid.map(Connection::UserId))
    }
}

struct AccountLocation {
    slot: Option<i32>,
    userid: Option<i32>,
}

struct Session {
    view: View,
    offset: i32,
    parent_action_offset: i32,
    close: bool,
    connection: Option<Connection>,
    chat_shown: Option<Instant>,
    id: sdk::MenuId,
    hud: bool,
    zh: bool,
}

impl Session {
    fn new(view: View, close: bool, hud: bool, zh: bool, connection: Option<Connection>) -> Self {
        Self {
            view,
            offset: 0,
            parent_action_offset: 0,
            close,
            connection,
            chat_shown: None,
            id: 0,
            hud,
            zh,
        }
    }

    fn closes_after_action(&self) -> bool {
        self.close && self.view.executes_action()
    }

    fn sdk_auto_closes(&self) -> bool {
        // The SDK closes before Select. A toggle needs to validate its label
        // first so a stale click can redraw even in single-shot mode.
        self.closes_after_action() && !self.view.is_toggle()
    }

    fn display_hud(&mut self, slot: i32) -> bool {
        let id = sdk::CreateMenu(
            &Str::from_str(&self.view.title(self.zh)),
            on_menu,
            &Str::from_str(HUD),
        );
        if id == 0 {
            return false;
        }
        self.id = id;
        let info = Str::new();
        let built = sdk::SetMenuPagination(id, PAGE_SIZE)
            && sdk::SetMenuExitBackButton(id, self.view.is_back())
            && sdk::SetMenuCloseOnSelect(id, self.sdk_auto_closes())
            && (0..self.view.len()).all(|row| {
                let (label, style) = self.view.item(row, self.zh, self.close);
                sdk::AddMenuItem(id, &info, &Str::from_str(&label), style) == row as i32
            });
        // DisplayMenuAtItem would start with an empty prevOffsets stack.
        if built
            && sdk::DisplayMenu(id, slot, SECONDS)
            && sdk::GetClientMenu(slot) == id
            && (0..self.offset / PAGE_SIZE)
                .all(|_| sdk::MenuNextPage(slot) && sdk::GetClientMenu(slot) == id)
        {
            return true;
        }
        self.destroy_hud();
        false
    }

    fn display_chat(&mut self, slot: i32) -> bool {
        if !engine::online(slot) {
            plugify::error!(
                "imomoe_admin: cannot display digit menu for unavailable slot {}",
                slot
            );
            return false;
        }
        let zh = self.zh;
        let mut panel = format!(
            "<b>{}</b><br>{}<br>",
            escape(&self.view.title(zh)),
            text(zh, ("在聊天中输入数字", "Type a number in chat")),
        );
        let start = self.offset as usize;
        let end = (start + PAGE_SIZE as usize).min(self.view.len());
        for row in start..end {
            let (label, style) = self.view.item(row, zh, self.close);
            let suffix = if style == sdk::MenuItemStyle::Disabled {
                text(zh, ("（不可选）", " (disabled)"))
            } else {
                ""
            };
            write!(panel, "{}. {}{suffix}<br>", row - start + 1, escape(&label)).unwrap();
        }
        if start > 0 {
            write!(panel, "8. {}<br>", text(zh, ("上一页", "Previous"))).unwrap();
        }
        if end < self.view.len() {
            write!(panel, "9. {}<br>", text(zh, ("下一页", "Next"))).unwrap();
        }
        let exit = if self.view.is_back() {
            ("返回", "Back")
        } else {
            ("退出", "Exit")
        };
        write!(panel, "0. {}", text(zh, exit)).unwrap();
        sdk::PrintCentreHtml(slot, &Str::from_str(&panel), SECONDS);
        self.chat_shown = Some(Instant::now());
        true
    }

    fn destroy_hud(&mut self) {
        if self.id != 0 {
            sdk::DestroyMenu(std::mem::take(&mut self.id));
        }
    }

    fn close(&mut self, slot: i32, hide_chat: bool) {
        self.destroy_hud();
        if hide_chat && self.chat_visible() && engine::online(slot) {
            sdk::PrintCentreHtml(slot, &Str::from_str(" "), 1);
        }
    }

    fn chat_visible(&self) -> bool {
        self.chat_shown
            .is_some_and(|shown| shown.elapsed() < CHAT_TIMEOUT)
    }

    fn use_chat(&mut self, slot: i32) -> bool {
        self.destroy_hud();
        self.hud = false;
        self.display_chat(slot)
    }

    fn write_row(&self, row: usize) -> bool {
        let (label, style) = self.view.item(row, self.zh, self.close);
        sdk::SetMenuItemStyle(self.id, row as i32, style)
            && sdk::SetMenuItemDisplay(self.id, row as i32, &Str::from_str(&label))
    }

    fn refresh(&mut self, slot: i32, row: Option<usize>, redraw: bool) -> bool {
        if !self.hud {
            return !redraw || self.display_chat(slot);
        }
        if row.is_none_or(|row| self.write_row(row))
            && (!redraw
                || engine::custom_hud_refresh()
                    .is_some_and(|refresh| unsafe { refresh(slot, self.id) }))
        {
            return true;
        }
        self.use_chat(slot)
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
    close_preferences: HashMap<Connection, bool>,
    account_locations: HashMap<u64, AccountLocation>,
}

impl Menus {
    pub fn disconnect(&mut self, slot: i32) {
        self.close(slot, false);
        self.confirmed.remove(&slot);
        self.sessions.retain(|&viewer, session| {
            let View::Targets(_, _, rows) = &mut session.view else {
                return true;
            };
            let Some(row) = rows.iter().position(|target| {
                target
                    .as_ref()
                    .is_some_and(|target| target.player.slot == slot)
            }) else {
                return true;
            };
            // Keep absolute indices stable even for selections already queued.
            rows[row] = None;
            if session.hud {
                if sdk::GetClientMenu(viewer) != session.id {
                    return true;
                }
                session.offset = sdk::GetClientMenuOffset(viewer);
            } else if !session.chat_visible() {
                return false;
            }
            let visible = (session.offset..session.offset + PAGE_SIZE).contains(&(row as i32));
            session.refresh(viewer, Some(row), visible)
        });
    }

    pub fn start_connection(&mut self, slot: i32, live: ConnectionSnapshot) {
        for location in self.account_locations.values_mut() {
            // Keep the account if a slot moves, but drop old address claims
            // when the engine has assigned them to a different connection.
            if location.slot == Some(slot) {
                location.slot = None;
            }
            if live.userid.is_some() && location.userid == live.userid {
                location.userid = None;
            }
        }
    }

    pub fn observe_connection(&mut self, slot: i32, live: ConnectionSnapshot) {
        let account = live.account.or_else(|| {
            let userid = live.userid?;
            self.account_locations
                .iter()
                .find_map(|(&account, location)| {
                    (location.userid == Some(userid)).then_some(account)
                })
        });
        if let Some(account) = account {
            self.start_connection(slot, live);
            self.account_locations.insert(
                account,
                AccountLocation {
                    slot: Some(slot),
                    userid: live.userid,
                },
            );
        }
    }

    pub fn end_connection(&mut self, slot: i32, live: ConnectionSnapshot) {
        if let Some(key) = live.key() {
            self.close_preferences.remove(&key);
        }
        if let Some(userid) = live.userid {
            self.close_preferences.remove(&Connection::UserId(userid));
        }

        self.account_locations.retain(|&account, location| {
            let ended = live.account == Some(account)
                || match (live.userid, location.userid) {
                    (Some(live), Some(remembered)) => live == remembered,
                    _ => live.account.is_none() && location.slot == Some(slot),
                };
            if ended {
                self.close_preferences.remove(&Connection::Account(account));
                if let Some(userid) = location.userid {
                    self.close_preferences.remove(&Connection::UserId(userid));
                }
            }
            !ended
        });
    }

    pub fn close_hud(&mut self, slot: i32) {
        if self.sessions.get(&slot).is_some_and(|session| session.hud) {
            self.close(slot, false);
        }
    }

    pub fn force_chat(&mut self) {
        self.confirmed.clear();
        self.sessions.retain(|&slot, session| {
            if !session.hud {
                return true;
            }
            if sdk::GetClientMenu(slot) == session.id {
                session.offset = sdk::GetClientMenuOffset(slot);
                return session.use_chat(slot);
            }
            session.destroy_hud();
            false
        });
    }

    pub fn clear(&mut self) {
        for (slot, mut session) in self.sessions.drain() {
            session.close(slot, true);
        }
        self.confirmed.clear();
        MENU_EVENTS.take();
    }

    fn close(&mut self, slot: i32, hide_chat: bool) {
        if let Some(mut session) = self.sessions.remove(&slot) {
            session.close(slot, hide_chat);
        }
    }

    fn display(&mut self, slot: i32, mut session: Session) {
        if (session.hud && session.display_hud(slot)) || session.use_chat(slot) {
            self.sessions.insert(slot, session);
        }
    }
}

fn grants(slot: i32) -> impl FnMut(&'static str) -> bool {
    let id = engine::account(slot);
    let mut cache = HashMap::new();
    move |node| {
        *cache
            .entry(node)
            .or_insert_with(|| id.is_some_and(|id| engine::account_allowed(id, node)))
    }
}

fn categories(slot: i32) -> Vec<Category> {
    let mut allows = grants(slot);
    CATEGORIES
        .into_iter()
        .filter(|category| {
            category
                .actions()
                .iter()
                .any(|action| action.command(false).permitted_by(&mut allows))
        })
        .collect()
}

pub fn open(state: &mut State, actor: Actor, mode: Option<&str>) {
    let Actor::Player(slot) = actor else {
        state.reply(actor, "player_only", "");
        return;
    };
    state.menus.close(slot, true);
    let categories = categories(slot);
    if categories.is_empty() {
        state.reply(actor, "denied", "");
        return;
    }
    let config = &state.config.admin.menu;
    if mode.is_some_and(|mode| mode.eq_ignore_ascii_case("chat")) {
        state.menus.confirmed.remove(&slot);
    } else if config.backend == MenuBackend::Auto
        && mode.is_some_and(|mode| mode.eq_ignore_ascii_case("hud"))
    {
        state.menus.confirmed.insert(slot);
    }
    let hud = config.backend == MenuBackend::Auto
        && state.menus.confirmed.contains(&slot)
        && sdk::IsMenuTypeRegistered(&Str::from_str(HUD))
        && engine::custom_hud_refresh().is_some();
    let live = ConnectionSnapshot::at(slot);
    state.menus.observe_connection(slot, live);
    let connection = live.key();
    let close = connection
        .and_then(|key| state.menus.close_preferences.get(&key).copied())
        .unwrap_or(config.close_on_select);
    let zh = is_chinese(engine::phrase_language(actor).as_str());
    state.menus.display(
        slot,
        Session::new(View::Categories(categories), close, hud, zh, connection),
    );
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
        .is_some_and(|session| !session.hud)
    {
        return false;
    }
    let mut session = state.menus.sessions.remove(&slot).unwrap();
    if !session.chat_visible() {
        return false;
    }
    match digit {
        b'0' => {
            show_parent(state, slot, session);
            return true;
        }
        b'8' if session.offset > 0 => session.offset -= PAGE_SIZE,
        b'9' if (session.offset + PAGE_SIZE) < session.view.len() as i32 => {
            session.offset += PAGE_SIZE;
        }
        b'1'..=b'7' => {
            let row = session.offset as usize + usize::from(digit - b'1');
            if row >= session.view.len() {
                state.menus.sessions.insert(slot, session);
                return false;
            }
            if session.view.item(row, session.zh, session.close).1 == sdk::MenuItemStyle::Disabled {
                state.menus.sessions.insert(slot, session);
                return true;
            }
            select(state, slot, session, row);
            return true;
        }
        _ => {
            state.menus.sessions.insert(slot, session);
            return false;
        }
    }
    if session.display_chat(slot) {
        state.menus.sessions.insert(slot, session);
    }
    true
}

fn action_view(slot: i32, category: Category) -> View {
    let mut allows = grants(slot);
    View::Actions(
        category,
        category
            .actions()
            .iter()
            .filter(|action| action.command(false).permitted_by(&mut allows))
            .collect(),
    )
}

fn target_rows(
    state: &State,
    actor: Actor,
    action: &AdminAction,
) -> Result<Vec<Option<TargetRow>>> {
    let mut rows = Vec::new();
    let cmd = action.command(false);
    for player in engine::players() {
        if player.steam_id.is_none()
            && (!player.bot || player.user_id < 0 || !dispatch::online_punishments(cmd).is_empty())
        {
            continue;
        }
        if !engine::can_affect(actor, player.steam_id, player.bot) {
            continue;
        }
        let active = action.active(state, &player)?;
        if actor != Actor::Player(player.slot)
            || (cmd.name != "goto" && dispatch::allows_self(state, action.command(active), false))
        {
            rows.push(Some(TargetRow {
                player,
                was_active: active,
                enabled: true,
            }));
        }
    }
    Ok(rows)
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
    // SDK callbacks can be synchronous. Dispatch outside that call stack.
    if action != sdk::MenuAction::Start {
        MENU_EVENTS.with_borrow_mut(|events| {
            events.push(MenuEvent {
                id,
                action,
                slot,
                param,
            })
        });
    }
}

fn show_parent(state: &mut State, slot: i32, mut session: Session) {
    match session.view {
        View::Categories(_) => {
            session.close(slot, true);
            return;
        }
        View::Actions(..) => {}
        View::Targets(category, ..) => {
            let view = action_view(slot, category);
            if view.len() > 0 {
                let offset = session.parent_action_offset;
                replace_view(state, slot, session, view, offset);
                return;
            }
        }
    }
    let categories = categories(slot);
    if categories.is_empty() {
        session.close(slot, true);
        state.reply(Actor::Player(slot), "denied", "");
    } else {
        replace_view(state, slot, session, View::Categories(categories), 0);
    }
}

fn replace_view(state: &mut State, slot: i32, mut session: Session, view: View, offset: i32) {
    session.destroy_hud();
    session.offset = offset.min(view.len().saturating_sub(1) as i32 / PAGE_SIZE * PAGE_SIZE);
    session.view = view;
    state.menus.display(slot, session);
}

fn select(state: &mut State, slot: i32, mut session: Session, row: usize) {
    let actor = Actor::Player(slot);
    let mut close = session.closes_after_action();
    let mut changed_row = None;
    match &mut session.view {
        View::Categories(categories) => {
            if let Some(&category) = categories.get(row) {
                let view = action_view(slot, category);
                if view.len() != 0 {
                    replace_view(state, slot, session, view, 0);
                    return;
                }
                state.reply(actor, "denied", "");
            } else {
                session.close = !session.close;
                if let Some(key) = session.connection {
                    state.menus.close_preferences.insert(key, session.close);
                }
                changed_row = Some(row);
            }
        }
        View::Actions(Category::Server, actions) => {
            dispatch::run(state, actor, actions[row].command(false), &[]);
        }
        View::Actions(category, actions) => {
            let action = actions[row];
            if !dispatch::authorized(actor, action.command(false)) {
                state.reply(actor, "denied", "");
            } else {
                match target_rows(state, actor, action) {
                    Ok(rows) if rows.is_empty() => state.reply(actor, "not_found", ""),
                    Ok(rows) => {
                        let view = View::Targets(*category, action, rows);
                        session.parent_action_offset = row as i32 / PAGE_SIZE * PAGE_SIZE;
                        replace_view(state, slot, session, view, 0);
                        return;
                    }
                    Err(error) => status_error(state, actor, action, &*error),
                }
            }
        }
        View::Targets(_, action, rows) => {
            match select_target(state, actor, action, &mut rows[row], close) {
                TargetPick::Close => close = true,
                TargetPick::Stay => close = false,
                TargetPick::Stale if session.hud => {
                    // NativeBase reuses a HUD on same-page refresh. Retire
                    // this handle so a delayed click cannot use the new label.
                    session.destroy_hud();
                    state.menus.display(slot, session);
                    return;
                }
                TargetPick::Stale | TargetPick::Refresh => {
                    close = false;
                    changed_row = Some(row);
                }
            }
        }
    }

    if close || (session.hud && sdk::GetClientMenu(slot) != session.id) {
        session.close(slot, true);
        return;
    }
    let keep = if session.hud && state.config.admin.menu.backend == MenuBackend::Chat {
        // Reload may have switched the backend while this session was out of the map.
        session.use_chat(slot)
    } else {
        let redraw = changed_row.is_some() || session.view.executes_action();
        session.refresh(slot, changed_row, redraw)
    };
    if keep {
        state.menus.sessions.insert(slot, session);
    }
}

enum TargetPick {
    Close,
    Stay,
    Refresh,
    Stale,
}

fn select_target(
    state: &mut State,
    actor: Actor,
    action: &AdminAction,
    row: &mut Option<TargetRow>,
    close: bool,
) -> TargetPick {
    let after_action = if close {
        TargetPick::Close
    } else {
        TargetPick::Stay
    };
    let Some(target) = row else {
        state.reply(actor, "not_found", "");
        return after_action;
    };
    if !dispatch::authorized(actor, action.command(target.was_active)) {
        state.reply(actor, "denied", "");
        return after_action;
    }

    if action.toggle.is_some() {
        let Some(player) = engine::selected_player(&target.player) else {
            state.reply(actor, "not_found", "");
            *row = None;
            return TargetPick::Refresh;
        };
        match action.active(state, &player) {
            Ok(active) if active != target.was_active => {
                let zh = is_chinese(engine::phrase_language(actor).as_str());
                engine::send(
                    actor,
                    text(
                        zh,
                        (
                            "目标状态已改变，请重新选择。",
                            "Target state changed. Select again.",
                        ),
                    ),
                );
                *target = target_row(state, actor, action, player, active);
                return TargetPick::Stale;
            }
            Ok(_) => {}
            Err(error) => {
                status_error(state, actor, action, &*error);
                return after_action;
            }
        }
    }

    dispatch::run_menu(
        state,
        actor,
        action.command(target.was_active),
        &target.player,
    );
    if close {
        return TargetPick::Close;
    }

    let updated = engine::selected_player(&target.player)
        .map(|player| {
            action
                .active(state, &player)
                .map(|active| target_row(state, actor, action, player, active))
        })
        .transpose();
    match updated {
        Ok(updated) => {
            *row = updated;
            TargetPick::Refresh
        }
        Err(error) => {
            status_error(state, actor, action, &*error);
            TargetPick::Stay
        }
    }
}

fn target_row(
    state: &State,
    actor: Actor,
    action: &AdminAction,
    player: Player,
    active: bool,
) -> TargetRow {
    TargetRow {
        enabled: dispatch::menu_target_allowed(state, actor, action.command(active), &player),
        player,
        was_active: active,
    }
}

fn status_error(state: &State, actor: Actor, action: &AdminAction, error: &dyn std::error::Error) {
    plugify::error!(
        "imomoe_admin menu {} for {:?}: {}",
        action.name,
        actor,
        error
    );
    state.reply(actor, "failed", "");
}

pub fn frame(state: &mut State) {
    let mut toggle_picks = HashSet::new();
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
            .is_some_and(|session| session.hud && session.id == id)
        {
            continue;
        }
        let current = sdk::GetClientMenu(slot);
        let session = &state.menus.sessions[&slot];
        if action == sdk::MenuAction::Select
            && !(current == id || (current == 0 && session.sdk_auto_closes()))
        {
            // A later Cancel/End still owns cleanup and can carry ExitBack.
            continue;
        }
        // This batch was queued before any label refreshes below. Only the
        // first click on a given toggle row saw the state we're about to change.
        if action == sdk::MenuAction::Select
            && session.view.is_toggle()
            && !toggle_picks.insert((id, param))
        {
            continue;
        }
        let mut session = state.menus.sessions.remove(&slot).unwrap();
        if !engine::online(slot) {
            session.destroy_hud();
            continue;
        }
        if current == id {
            session.offset = sdk::GetClientMenuOffset(slot);
        }
        match action {
            sdk::MenuAction::Select if (0..session.view.len() as i32).contains(&param) => {
                select(state, slot, session, param as usize);
            }
            sdk::MenuAction::Cancel if current == 0 && param == EXIT_BACK => {
                show_parent(state, slot, session);
            }
            sdk::MenuAction::Cancel if current == 0 && session.hud && param == INTERRUPTED => {
                if session.use_chat(slot) {
                    state.menus.sessions.insert(slot, session);
                }
            }
            _ => session.destroy_hud(),
        }
    }

    for (&slot, session) in &mut state.menus.sessions {
        if session.hud && sdk::GetClientMenu(slot) == session.id {
            // Retain the last page if the next native redraw fails.
            session.offset = sdk::GetClientMenuOffset(slot);
        }
    }
}
