use crate::{
    config::is_chinese,
    dispatch, engine, imomoe_native_base as native, s2sdk as sdk,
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
};

const HUD: &str = "custom_hud";
const PAGE_SIZE: i32 = 7;
const SECONDS: i32 = 20;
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
            Self::Categories(categories) => categories.len(),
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

    fn item(&self, row: usize, zh: bool) -> (Cow<'_, str>, sdk::MenuItemStyle) {
        use sdk::MenuItemStyle::{Default, Disabled};
        let label = match self {
            Self::Categories(categories) => categories[row].label(),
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
    account: u64,
    id: sdk::MenuId,
    zh: bool,
}

impl Session {
    fn new(view: View, close: bool, zh: bool, account: u64) -> Self {
        Self {
            view,
            offset: 0,
            parent_action_offset: 0,
            close,
            account,
            id: 0,
            zh,
        }
    }

    fn closes_after_action(&self, prefer_close: bool) -> bool {
        prefer_close && self.view.executes_action()
    }

    fn sdk_auto_closes(&self, prefer_close: bool) -> bool {
        // The SDK closes before Select. A toggle needs to validate its label
        // first so a stale click can redraw even in single-shot mode.
        self.closes_after_action(prefer_close) && !self.view.is_toggle()
    }

    fn display(&mut self, slot: i32) -> bool {
        let Some(hud) = engine::custom_hud_menu() else {
            return false;
        };
        if !sdk::IsMenuTypeRegistered(&Str::from_str(HUD)) {
            return false;
        }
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
            && sdk::SetMenuCloseOnSelect(id, self.sdk_auto_closes(self.close))
            && (0..self.view.len()).all(|row| {
                let (label, style) = self.view.item(row, self.zh);
                sdk::AddMenuItem(id, &info, &Str::from_str(&label), style) == row as i32
            });
        // DisplayMenuAtItem would start with an empty prevOffsets stack.
        if built
            && self.set_footer(hud)
            && sdk::DisplayMenu(id, slot, SECONDS)
            && sdk::GetClientMenu(slot) == id
            && (0..self.offset / PAGE_SIZE)
                .all(|_| sdk::MenuNextPage(slot) && sdk::GetClientMenu(slot) == id)
        {
            return true;
        }
        self.destroy();
        false
    }

    fn set_footer(&self, hud: engine::CustomHudMenu) -> bool {
        let label = text(self.zh, ("选择后关闭", "Close after action"));
        unsafe { (hud.set_toggle)(self.id, &Str::from_str(label), self.close, Some(on_toggle)) }
    }

    fn destroy(&mut self) {
        if self.id != 0 {
            if let Some(hud) = engine::custom_hud_menu() {
                // Also clear a configured toggle when display failed before NativeBase opened a HUD.
                unsafe { (hud.set_toggle)(self.id, &Str::new(), false, None) };
            }
            sdk::DestroyMenu(std::mem::take(&mut self.id));
        }
    }

    fn write_row(&self, row: usize) -> bool {
        let (label, style) = self.view.item(row, self.zh);
        sdk::SetMenuItemStyle(self.id, row as i32, style)
            && sdk::SetMenuItemDisplay(self.id, row as i32, &Str::from_str(&label))
    }

    fn refresh(&self, slot: i32) -> bool {
        engine::custom_hud_menu().is_some_and(|hud| unsafe { (hud.refresh)(slot, self.id) })
    }
}

#[derive(Default)]
pub struct Menus {
    sessions: HashMap<i32, Session>,
    close_preferences: HashMap<u64, bool>,
    account_locations: HashMap<u64, AccountLocation>,
}

impl Menus {
    pub fn disconnect(&mut self, slot: i32) -> Vec<i32> {
        self.close(slot);
        let mut unavailable = Vec::new();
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
            if sdk::GetClientMenu(viewer) != session.id {
                return true;
            }
            let offset = sdk::GetClientMenuOffset(viewer);
            let visible = (offset..offset + PAGE_SIZE).contains(&(row as i32));
            if session.write_row(row) && (!visible || session.refresh(viewer)) {
                return true;
            }
            session.destroy();
            unavailable.push(viewer);
            false
        });
        unavailable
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
        if let Some(account) = live.account {
            self.close_preferences.remove(&account);
        }

        self.account_locations.retain(|&account, location| {
            let ended = live.account == Some(account)
                || match (live.userid, location.userid) {
                    (Some(live), Some(remembered)) => live == remembered,
                    _ => live.account.is_none() && location.slot == Some(slot),
                };
            if ended {
                self.close_preferences.remove(&account);
            }
            !ended
        });
    }

    pub fn clear(&mut self) {
        for (_, mut session) in self.sessions.drain() {
            session.destroy();
        }
        MENU_EVENTS.take();
    }

    fn close(&mut self, slot: i32) {
        if let Some(mut session) = self.sessions.remove(&slot) {
            session.destroy();
        }
    }
}

fn display(state: &mut State, slot: i32, mut session: Session) {
    if session.display(slot) {
        state.menus.sessions.insert(slot, session);
    } else {
        state.reply(Actor::Player(slot), "menu_unavailable", "");
    }
}

fn grants(account: u64) -> impl FnMut(&'static str) -> bool {
    let mut cache = HashMap::new();
    move |node| {
        *cache
            .entry(node)
            .or_insert_with(|| engine::account_allowed(account, node))
    }
}

fn categories(account: u64) -> Vec<Category> {
    let mut allows = grants(account);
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

pub fn open(state: &mut State, actor: Actor, has_args: bool) {
    let Actor::Player(slot) = actor else {
        state.reply(actor, "player_only", "");
        return;
    };
    if has_args {
        state.reply(actor, "usage", "!admin");
        return;
    }
    state.menus.close(slot);
    let Some(account) = engine::account(slot) else {
        state.reply(actor, "denied", "");
        return;
    };
    let categories = categories(account);
    if categories.is_empty() {
        state.reply(actor, "denied", "");
        return;
    }
    state
        .menus
        .observe_connection(slot, ConnectionSnapshot::with_account(slot, Some(account)));
    let close = state
        .menus
        .close_preferences
        .get(&account)
        .copied()
        .unwrap_or(state.config.admin.menu.close_on_select);
    let zh = is_chinese(engine::phrase_language(actor).as_str());
    display(
        state,
        slot,
        Session::new(View::Categories(categories), close, zh, account),
    );
}

fn action_view(account: u64, category: Category) -> View {
    let mut allows = grants(account);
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
    close_at_selection: Option<bool>,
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
                close_at_selection: None,
            })
        });
    }
}

unsafe extern "C" fn on_toggle(slot: i32, id: sdk::MenuId) {
    // Update the SDK policy before the next click can select an action.
    crate::boundary("menu footer", (), || {
        crate::with_state(|state| {
            let Some(session) = state.menus.sessions.get_mut(&slot) else {
                return;
            };
            if session.id != id
                || sdk::GetClientMenu(slot) != id
                || engine::account(slot) != Some(session.account)
            {
                return;
            }
            // Pending selections arrived before this footer click. Keep their
            // original policy while updating the SDK for the next selection.
            MENU_EVENTS.with_borrow_mut(|events| {
                for event in events {
                    if event.id == id
                        && event.slot == slot
                        && event.action == sdk::MenuAction::Select
                    {
                        event.close_at_selection.get_or_insert(session.close);
                    }
                }
            });
            session.close = !session.close;
            state
                .menus
                .close_preferences
                .insert(session.account, session.close);
            if !sdk::SetMenuCloseOnSelect(id, session.sdk_auto_closes(session.close))
                || !engine::custom_hud_menu().is_some_and(|hud| {
                    session.set_footer(hud) && unsafe { (hud.refresh)(slot, id) }
                })
            {
                state.menus.close(slot);
                state.reply(Actor::Player(slot), "menu_unavailable", "");
            }
        });
    });
}

fn show_parent(state: &mut State, slot: i32, mut session: Session) {
    match session.view {
        View::Categories(_) => {
            session.destroy();
            return;
        }
        View::Actions(..) => {}
        View::Targets(category, ..) => {
            let view = action_view(session.account, category);
            if view.len() > 0 {
                let offset = session.parent_action_offset;
                replace_view(state, slot, session, view, offset);
                return;
            }
        }
    }
    let categories = categories(session.account);
    if categories.is_empty() {
        session.destroy();
        state.reply(Actor::Player(slot), "denied", "");
    } else {
        replace_view(state, slot, session, View::Categories(categories), 0);
    }
}

fn replace_view(state: &mut State, slot: i32, mut session: Session, view: View, offset: i32) {
    session.destroy();
    session.offset = offset.min(view.len().saturating_sub(1) as i32 / PAGE_SIZE * PAGE_SIZE);
    session.view = view;
    display(state, slot, session);
}

fn select(
    state: &mut State,
    slot: i32,
    mut session: Session,
    row: usize,
    prefer_close: bool,
    closed_on_select: bool,
) {
    let actor = Actor::Player(slot);
    let mut close = session.closes_after_action(prefer_close);
    let mut changed_row = None;
    match &mut session.view {
        View::Categories(categories) => {
            let view = action_view(session.account, categories[row]);
            if view.len() != 0 {
                replace_view(state, slot, session, view, 0);
                return;
            }
            state.reply(actor, "denied", "");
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
                TargetPick::Stale => {
                    // NativeBase reuses a HUD on same-page refresh. Retire
                    // this handle so a delayed click cannot use the new label.
                    session.destroy();
                    display(state, slot, session);
                    return;
                }
                TargetPick::Refresh => {
                    close = false;
                    changed_row = Some(row);
                }
            }
        }
    }

    if close || (!closed_on_select && sdk::GetClientMenu(slot) != session.id) {
        session.destroy();
        return;
    }
    let redraw = changed_row.is_some() || session.view.executes_action();
    // The final queued selection already closed this display in the SDK. Keep
    // the session for that selection without writing to or refreshing the HUD.
    if closed_on_select
        || (changed_row.is_none_or(|row| session.write_row(row))
            && (!redraw || session.refresh(slot)))
    {
        state.menus.sessions.insert(slot, session);
    } else {
        session.destroy();
        state.reply(actor, "menu_unavailable", "");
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
    let events = MENU_EVENTS.take();
    // The SDK emits Select, End for auto-close and Cancel, End for other
    // closures. Only auto-close leaves earlier selections eligible to run.
    let auto_closed: HashSet<_> = events
        .iter()
        .zip(events.iter().skip(1))
        .filter_map(|(pick, end)| {
            (pick.action == sdk::MenuAction::Select
                && end.action == sdk::MenuAction::End
                && pick.id == end.id
                && pick.slot == end.slot)
                .then_some((pick.slot, pick.id))
        })
        .collect();
    let mut toggle_picks = HashSet::new();
    for MenuEvent {
        id,
        action,
        slot,
        param,
        close_at_selection,
    } in events
    {
        if !state
            .menus
            .sessions
            .get(&slot)
            .is_some_and(|session| session.id == id)
        {
            continue;
        }
        let current = sdk::GetClientMenu(slot);
        let session = &state.menus.sessions[&slot];
        let prefer_close = close_at_selection.unwrap_or(session.close);
        let closed_on_select = current == 0 && auto_closed.contains(&(slot, id));
        if action == sdk::MenuAction::Select && current != id && !closed_on_select {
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
        if engine::account(slot) != Some(session.account) {
            session.destroy();
            continue;
        }
        if current == id {
            session.offset = sdk::GetClientMenuOffset(slot);
        }
        match action {
            sdk::MenuAction::Select if (0..session.view.len() as i32).contains(&param) => {
                select(
                    state,
                    slot,
                    session,
                    param as usize,
                    prefer_close,
                    closed_on_select,
                );
            }
            sdk::MenuAction::Cancel if current == 0 && param == EXIT_BACK => {
                show_parent(state, slot, session);
            }
            sdk::MenuAction::Cancel if current == 0 && param == INTERRUPTED => {
                session.destroy();
                state.reply(Actor::Player(slot), "menu_unavailable", "");
            }
            _ => session.destroy(),
        }
    }
}
