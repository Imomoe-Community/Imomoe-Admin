use crate::{
    engine, imomoe_native_base as native, s2sdk as sdk,
    state::{self, Result, State},
};
use imomoe_admin_core::{
    command::{Command, lookup},
    punishment::{Duration, Kind},
    target::{self, Actor, Player, Policy, TargetError, Team},
};
use plugify::{Str, Vec3};

pub(crate) fn online_punishments(cmd: &Command) -> &'static [Kind] {
    match cmd.name {
        "ban" => &[Kind::Ban],
        "mute" | "unmute" => &[Kind::Mute],
        "gag" | "ungag" => &[Kind::Gag],
        "silence" | "unsilence" => &[Kind::Mute, Kind::Gag],
        _ => &[],
    }
}

pub fn authorized(actor: Actor, cmd: &Command) -> bool {
    cmd.permitted_by(|node| engine::allowed(actor, node))
}

enum Input {
    Console,
    Chat,
}

pub fn run(state: &mut State, actor: Actor, cmd: &Command, args: &[String]) {
    run_command(state, actor, cmd, args, Input::Console);
}

pub fn run_chat(state: &mut State, actor: Actor, cmd: &Command, args: &[String]) {
    run_command(state, actor, cmd, args, Input::Chat);
}

/// Execute a menu click after the handler verifies command access and row identity.
pub fn run_menu(state: &mut State, actor: Actor, cmd: &Command, target: &Player) {
    if !menu_target_allowed(state, actor, cmd, target) {
        state.reply(actor, "blocked", &target.name);
        return;
    }
    let result = dispatch_targets(state, actor, cmd, std::iter::once(target), &[], None);
    report_failure(state, actor, cmd, result);
}

fn run_command(state: &mut State, actor: Actor, cmd: &Command, args: &[String], input: Input) {
    if !authorized(actor, cmd) {
        state.reply(actor, "denied", "");
        return;
    }
    let args = selector_args(cmd, args);
    let result = dispatch(state, actor, cmd, &args, input);
    report_failure(state, actor, cmd, result);
}

fn report_failure(state: &State, actor: Actor, cmd: &Command, result: Result<()>) {
    if let Err(error) = result {
        plugify::error!("imomoe_admin {}: {}", cmd.name, error);
        state.reply(actor, "failed", "");
    }
}

/// Valve command tokenization can split unquoted #userid:N and #slot:N at the
/// colon. Repair only target arguments; reasons and private chat stay as sent.
fn selector_args<'a>(cmd: &Command, args: &'a [String]) -> std::borrow::Cow<'a, [String]> {
    fn split(args: &[String], at: usize) -> Option<String> {
        let [selector, colon, id, ..] = args.get(at..)? else {
            return None;
        };
        if (selector.eq_ignore_ascii_case("#userid") || selector.eq_ignore_ascii_case("#slot"))
            && colon == ":"
            && !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
        {
            Some(format!("{selector}:{id}"))
        } else {
            None
        }
    }

    let mut out = std::borrow::Cow::Borrowed(args);
    if (cmd.usage.starts_with("<target>") || cmd.name == "goto")
        && let Some(selector) = split(&out, 0)
    {
        out.to_mut().splice(0..3, [selector]);
    }
    if cmd.name == "tp"
        && let Some(selector) = split(&out, 1)
    {
        out.to_mut().splice(1..4, [selector]);
    }
    out
}

fn slap_chat_args(
    args: &[String],
    players: &[Player],
) -> std::result::Result<Option<Vec<String>>, Vec<String>> {
    let Some((last, prefix)) = args.split_last() else {
        return Ok(None);
    };
    let Some(first) = prefix.first() else {
        return Ok(None);
    };
    if first.starts_with(['@', '#'])
        || first.starts_with("!@")
        || target::steam_id(first).is_some()
        || args
            .iter()
            .any(|word| word.is_empty() || word.contains(char::is_whitespace))
    {
        return Ok(None);
    }

    // Try only slap's two legal shapes: an exact full nickname alone, or a
    // nickname followed by one damage token. Other chat grammars are unchanged.
    let whole = args.join(" ").to_lowercase();
    let without_damage: Vec<_> = players
        .iter()
        .filter(|p| chat_nickname(&p.name) == whole)
        .collect();
    if prefix.len() == 1 && without_damage.is_empty() {
        return Ok(None);
    }
    let with_damage: Vec<_> = if slap_damage(last).is_some() {
        let nickname = prefix.join(" ").to_lowercase();
        players
            .iter()
            .filter(|p| {
                let name = chat_nickname(&p.name);
                if prefix.len() == 1 {
                    // Retain the existing single-token fuzzy interpretation.
                    name.contains(&nickname)
                } else {
                    name == nickname
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut matches: Vec<_> = without_damage.iter().chain(&with_damage).copied().collect();
    matches.sort_unstable_by_key(|p| p.slot);
    matches.dedup_by_key(|p| p.slot);
    if matches.len() > 1 {
        let mut choices: Vec<_> = matches
            .into_iter()
            .map(|p| format!("{} (#userid:{})", p.name, p.user_id))
            .collect();
        choices.sort_unstable();
        return Err(choices);
    }
    // The exact full name wins when both parses identify the same player.
    if let Some(p) = without_damage.first() {
        return Ok(Some(vec![format!("#userid:{}", p.user_id)]));
    }
    if let Some(p) = with_damage.first()
        && prefix.len() > 1
    {
        return Ok(Some(vec![format!("#userid:{}", p.user_id), last.clone()]));
    }
    Ok(None)
}

fn chat_nickname(name: &str) -> String {
    // An unquoted name's original whitespace isn't preserved by the tokenizer.
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn slap_damage(input: &str) -> Option<i32> {
    input.parse().ok().filter(|&d| (0..=1000).contains(&d))
}

fn dispatch(
    state: &mut State,
    actor: Actor,
    cmd: &Command,
    args: &[String],
    input: Input,
) -> Result<()> {
    let arg = |index: usize| args.get(index).map(String::as_str);
    let player_slot = match actor {
        Actor::Player(slot) => Some(slot),
        Actor::Console => None,
    };
    let exact_count = match cmd.name {
        "comms" | "who" | "hide" | "pause" | "unpause" | "reload" | "admins" | "rules" | "help" => {
            Some(0)
        }
        "unban" | "unmute" | "ungag" | "unsilence" | "slay" | "swap" | "respawn" | "bring"
        | "goto" | "freeze" | "unfreeze" | "noclip" => Some(1),
        "team" | "tp" => Some(2),
        _ => None,
    };
    if exact_count.is_some_and(|count| args.len() != count) {
        usage(state, actor, cmd);
        return Ok(());
    }
    match cmd.name {
        "adminchat" | "report" => {
            let message = engine::clean(&args.join(" "));
            if message.trim().is_empty() {
                usage(state, actor, cmd);
            } else if cmd.name == "adminchat" {
                let who = player_slot.map_or_else(|| "Console".into(), engine::player_name);
                state.notify("admin_prefix", &format!("{who}: {message}"));
                if actor == Actor::Console {
                    state.reply(actor, "sent", "");
                }
            } else if let Some(slot) = player_slot {
                let sent = state.report(slot, &message, std::time::Instant::now())?;
                state.reply(actor, if sent { "sent" } else { "report_cooldown" }, "");
            } else {
                state.reply(actor, "player_only", "");
            }
            return Ok(());
        }
        "admins" | "who" => {
            let privileged = cmd.name == "who";
            let mut count = 0;
            for slot in 0..sdk::GetMaxClients() {
                let Some(id) = engine::account(slot) else {
                    continue;
                };
                let hidden = state.hidden_preference(slot, id);
                if !privileged && hidden {
                    continue;
                }
                let mut nodes = engine::admin_permissions(id).peekable();
                if nodes.peek().is_none() {
                    continue;
                }
                let name = engine::player_name(slot);
                count += 1;
                if privileged {
                    let badge = if hidden { " [hidden]" } else { "" };
                    let nodes = nodes.collect::<Vec<_>>().join(", ");
                    engine::send(actor, &format!("{name}{badge}: {nodes}"));
                } else {
                    engine::send(actor, &name);
                }
            }
            if count == 0 {
                state.reply(actor, "no_admins", "");
            }
            return Ok(());
        }
        "hide" => {
            if let Some(slot) = player_slot {
                let hidden = state.toggle_hidden(slot);
                state.reply(actor, if hidden { "hide_on" } else { "hide_off" }, "");
            } else {
                state.reply(actor, "player_only", "");
            }
            return Ok(());
        }
        "rules" | "help" => {
            let messages = if cmd.name == "rules" {
                &state.config.announcements.rules
            } else {
                &state.config.announcements.help
            };
            for line in messages {
                engine::community_send(actor, line);
            }
            return Ok(());
        }
        "reload" => {
            state.reload()?;
            state.reply(actor, "reloaded", "");
            state.audit(actor, cmd.name, "");
            return Ok(());
        }
        "comms" => {
            let Some(id) = engine::actor_id(actor) else {
                state.reply(actor, "player_only", "");
                return Ok(());
            };
            let time = state::now();
            let mut has = false;
            for row in state
                .store
                .active(id, time)?
                .into_iter()
                .filter(|p| p.kind != Kind::Ban)
            {
                has = true;
                let remaining = row.expires_at.map_or_else(
                    || {
                        state
                            .config
                            .phrase(engine::phrase_language(actor).as_str(), "permanent")
                            .to_owned()
                    },
                    |end| format!("{}s", end - time),
                );
                state.reply(
                    actor,
                    row.kind.key(),
                    &format!("{remaining} · {}", row.reason),
                );
            }
            if !has {
                state.reply(actor, "no_comms", "");
            }
            return Ok(());
        }
        "banlist" => {
            let page = match arg(0) {
                None => Some(1_usize),
                Some(value) => value
                    .parse::<u32>()
                    .ok()
                    .filter(|page| *page > 0)
                    .map(|page| page as usize),
            };
            let Some(offset) = page
                .and_then(|p| (p - 1).checked_mul(8))
                .filter(|_| args.len() <= 1)
            else {
                usage(state, actor, cmd);
                return Ok(());
            };
            let rows = state.store.list_bans(state::now(), offset, 8)?;
            state.reply(
                actor,
                if rows.is_empty() {
                    "no_bans"
                } else {
                    "ban_page"
                },
                &page.unwrap().to_string(),
            );
            for row in rows {
                let expiry = row.expires_at.map_or_else(
                    || {
                        state
                            .config
                            .phrase(engine::phrase_language(actor).as_str(), "permanent")
                            .to_owned()
                    },
                    |end| end.to_string(),
                );
                engine::send(
                    actor,
                    &format!("{} · {expiry} · {}", row.steam_id, row.reason),
                );
            }
            return Ok(());
        }
        "pause" | "unpause" | "restart" => {
            let instruction = match cmd.name {
                "pause" => "mp_pause_match".to_owned(),
                "unpause" => "mp_unpause_match".to_owned(),
                _ => {
                    let delay = arg(0).map_or(Some(1), |arg| {
                        arg.parse::<u8>()
                            .ok()
                            .filter(|delay| (1..=60).contains(delay))
                    });
                    let Some(delay) = delay.filter(|_| args.len() <= 1) else {
                        usage(state, actor, cmd);
                        return Ok(());
                    };
                    format!("mp_restartgame {delay}")
                }
            };
            sdk::ServerCommand(&Str::from_str(&instruction));
            state.audit(actor, cmd.name, "");
            state.reply(actor, "queued", "");
            return Ok(());
        }
        "cvar" => {
            if args.is_empty() || args.len() > 2 {
                usage(state, actor, cmd);
                return Ok(());
            }
            let name = args[0].to_ascii_lowercase();
            if !state.config.admin.cvar_allowlist.contains(&name) || sensitive_cvar(&name) {
                state.reply(actor, "cvar_denied", "");
                return Ok(());
            }
            let handle = sdk::FindConVar(&Str::from_str(&name));
            // SourceSDK ConVarRef stores its access index in the low 16 bits.
            if (handle as u16) == u16::MAX
                || [
                    sdk::ConVarFlag::Protected,
                    sdk::ConVarFlag::Unlogged,
                    sdk::ConVarFlag::Cheat,
                ]
                .into_iter()
                .any(|flag| sdk::IsConVarFlagSet(handle, flag as i64))
            {
                state.reply(actor, "cvar_denied", "");
                return Ok(());
            }
            if let Some(value) = arg(1) {
                if value.chars().any(char::is_control) {
                    state.reply(actor, "cvar_denied", "");
                    return Ok(());
                }
                sdk::SetConVarValue(handle, &Str::from_str(value), true, false);
                state.audit(actor, cmd.name, &name);
            }
            let value = sdk::GetConVarValue(handle);
            engine::send(
                actor,
                &format!("{name} = {}", engine::clean(value.as_str())),
            );
            return Ok(());
        }
        "addban" | "unban" => {
            let Some(id) = arg(0).and_then(target::steam_id) else {
                usage(state, actor, cmd);
                return Ok(());
            };
            if engine::actor_id(actor) == Some(id)
                && !state.config.admin.allow_self.contains(cmd.name)
            {
                state.reply(actor, "blocked", &id.to_string());
                return Ok(());
            }
            match engine::offline_access(actor, id) {
                Ok(true) => {}
                Ok(false) => {
                    state.reply(actor, "blocked", &id.to_string());
                    return Ok(());
                }
                Err(phrase) => {
                    state.reply(actor, phrase, "");
                    return Ok(());
                }
            }
            if cmd.name == "unban" {
                let changed = state.revoke(actor, id, &[Kind::Ban])?;
                if changed == 0 {
                    state.reply(actor, "no_change", "");
                    return Ok(());
                }
            } else {
                let Some((duration, reason)) = punishment_args(state, actor, Kind::Ban, &args[1..])
                else {
                    return Ok(());
                };
                let rows = state.apply(actor, id, &[Kind::Ban], duration, &reason)?;
                if let Some(slot) = engine::connected_slot(id) {
                    state.disconnect_banned(slot, &rows[0]);
                }
            }
            success(state, actor, cmd.name, &id.to_string());
            return Ok(());
        }
        _ => {}
    }

    if args.is_empty() {
        usage(state, actor, cmd);
        return Ok(());
    }
    let players = engine::players();
    let normalized = if matches!(input, Input::Chat) && cmd.name == "slap" {
        match slap_chat_args(args, &players) {
            Ok(value) => value,
            Err(choices) => {
                state.reply(actor, "ambiguous", &choices.join(", "));
                state.reply(actor, "usage", "!slap #userid:<N> [damage]");
                return Ok(());
            }
        }
    } else {
        None
    };
    let args = normalized.as_deref().unwrap_or(args);
    let query = &args[0];
    let targets = select(
        state,
        actor,
        cmd,
        query,
        &players,
        cmd.multi,
        cmd.name == "goto",
    );
    let destination = if cmd.name == "tp" {
        let Some(target) = select(state, actor, cmd, &args[1], &players, false, true)
            .into_iter()
            .next()
        else {
            return Ok(());
        };
        Some(target.slot)
    } else {
        None
    };
    let connected = targets.into_iter().filter(|p| {
        engine::online(p.slot)
            && p.steam_id
                .is_none_or(|id| engine::account(p.slot) == Some(id))
    });
    dispatch_targets(state, actor, cmd, connected, &args[1..], destination)
}

fn usage(state: &State, actor: Actor, cmd: &Command) {
    state.reply(
        actor,
        "usage",
        &format!("imomoe_{} {}", cmd.name, cmd.usage),
    );
}

fn dispatch_targets<'a>(
    state: &mut State,
    actor: Actor,
    cmd: &Command,
    targets: impl Iterator<Item = &'a Player>,
    args: &[String],
    destination: Option<i32>,
) -> Result<()> {
    let player_slot = match actor {
        Actor::Player(slot) => Some(slot),
        Actor::Console if matches!(cmd.name, "goto" | "bring") => {
            state.reply(actor, "player_only", "");
            return Ok(());
        }
        Actor::Console => None,
    };
    let kinds = online_punishments(cmd);
    if !kinds.is_empty() {
        return dispatch_punishments(state, actor, cmd, targets, args, kinds);
    }
    let arg = args.first().map(String::as_str);
    let damage = if cmd.name == "slap" {
        match arg.map_or(Some(0), slap_damage) {
            Some(damage) if args.len() <= 1 => damage,
            _ => {
                usage(state, actor, cmd);
                return Ok(());
            }
        }
    } else {
        0
    };
    let team = if cmd.name == "team" {
        match arg.map(str::to_ascii_lowercase).as_deref() {
            Some("t" | "2") => Some(sdk::CSTeam::T),
            Some("ct" | "3") => Some(sdk::CSTeam::CT),
            Some("spec" | "1") => Some(sdk::CSTeam::Spectator),
            _ => {
                usage(state, actor, cmd);
                return Ok(());
            }
        }
    } else {
        None
    };
    for p in targets {
        let changed = match cmd.name {
            "kick" => {
                let reason = engine::clean(&args.join(" "));
                state.cleanup_slot(p.slot);
                engine::kick(
                    p.slot,
                    if reason.is_empty() {
                        state
                            .config
                            .phrase(sdk::GetClientLanguageCode(p.slot).as_str(), "kick_reason")
                    } else {
                        &reason
                    },
                );
                true
            }
            "slay" if p.alive => {
                state.restore_movement(p.slot);
                sdk::ForcePlayerSuicide(p.slot, false, true);
                true
            }
            "slap" if p.alive => {
                if damage != 0 && damage >= sdk::GetClientHealth(p.slot) {
                    state.restore_movement(p.slot);
                    sdk::ForcePlayerSuicide(p.slot, false, true);
                } else {
                    if damage != 0 {
                        sdk::SetClientHealth(p.slot, sdk::GetClientHealth(p.slot) - damage);
                    }
                    let push = if p.slot % 2 == 0 { 180.0 } else { -180.0 };
                    sdk::ApplyAbsVelocityImpulseToClient(p.slot, &Vec3::new(push, -push, 280.0));
                }
                true
            }
            "team" => {
                state.restore_movement(p.slot);
                sdk::ChangeClientTeam(p.slot, team.expect("parsed team"));
                true
            }
            "swap" => match p.team {
                Team::Terrorist | Team::CounterTerrorist => {
                    state.restore_movement(p.slot);
                    sdk::SwitchClientTeam(
                        p.slot,
                        if p.team == Team::Terrorist {
                            sdk::CSTeam::CT
                        } else {
                            sdk::CSTeam::T
                        },
                    );
                    true
                }
                _ => false,
            },
            "respawn" if !p.alive && matches!(p.team, Team::Terrorist | Team::CounterTerrorist) => {
                state.restore_movement(p.slot);
                native::ForceRespawnClient(p.slot);
                true
            }
            "tp" => teleport(p.slot, destination.expect("checked destination")),
            "bring" => teleport(p.slot, player_slot.expect("checked player")),
            "goto" => teleport(player_slot.expect("checked player"), p.slot),
            "freeze" if p.alive => state.set_movement(p.slot, sdk::MoveType::None),
            "unfreeze" => state.unfreeze(p.slot),
            "noclip" if p.alive => state.toggle_noclip(p.slot),
            _ => false,
        };
        if changed {
            if cmd.name == "respawn" {
                state.reply(actor, "respawn_requested", &p.name);
                state.audit(actor, "respawn_requested", &p.name);
            } else {
                success(state, actor, cmd.name, &p.name);
            }
        } else {
            state.reply(actor, "no_change", &p.name);
        }
    }
    Ok(())
}

fn dispatch_punishments<'a>(
    state: &mut State,
    actor: Actor,
    cmd: &Command,
    mut targets: impl Iterator<Item = &'a Player>,
    args: &[String],
    kinds: &[Kind],
) -> Result<()> {
    let rule = if cmd.name.starts_with("un") {
        None
    } else {
        let Some(rule) = punishment_args(state, actor, kinds[0], args) else {
            return Ok(());
        };
        Some(rule)
    };
    let mut outcomes = Vec::new();
    let result: Result<()> = targets.try_for_each(|p| {
        let Some(id) = p.steam_id else {
            state.reply(actor, "needs_steam", &p.name);
            return Ok(());
        };
        let changed = if let Some((duration, reason)) = &rule {
            let rows = state.apply(actor, id, kinds, *duration, reason)?;
            if cmd.name == "ban" {
                state.disconnect_banned(p.slot, &rows[0]);
            }
            true
        } else {
            state.revoke(actor, id, kinds)? != 0
        };
        outcomes.push((p, changed));
        Ok(())
    });
    // A failed write for a later player doesn't roll back an earlier player.
    if !outcomes.is_empty()
        && kinds.contains(&Kind::Mute)
        && let Err(error) = state.sync_voice()
    {
        if result.is_err() {
            plugify::error!("imomoe_admin {} voice refresh: {}", cmd.name, error);
        }
        return result.and(Err(error));
    }
    for (p, changed) in outcomes {
        if changed {
            success(state, actor, cmd.name, &p.name);
        } else {
            state.reply(actor, "no_change", &p.name);
        }
    }
    result
}

fn teleport(from: i32, to: i32) -> bool {
    if from == to
        || !sdk::IsClientAlive(from)
        || !sdk::IsClientAlive(to)
        || engine::pawn(from).is_none()
        || engine::pawn(to).is_none()
    {
        return false;
    }
    let mut pos = sdk::GetClientAbsOrigin(to);
    pos.z += 80.0;
    sdk::SetClientAbsOrigin(from, &pos);
    true
}

pub fn allows_self(state: &State, cmd: &Command, destination: bool) -> bool {
    destination || state.config.admin.allow_self.contains(cmd.name)
}

pub fn menu_target_allowed(state: &State, actor: Actor, cmd: &Command, player: &Player) -> bool {
    (actor != Actor::Player(player.slot) || (cmd.name != "goto" && allows_self(state, cmd, false)))
        && engine::can_affect(actor, player.steam_id, player.bot)
}

fn select<'a>(
    state: &State,
    actor: Actor,
    cmd: &Command,
    query: &str,
    players: &'a [Player],
    multi: bool,
    allow_self: bool,
) -> Vec<&'a Player> {
    let policy = Policy {
        allow_many: multi,
        allow_self: allows_self(state, cmd, allow_self),
    };
    match target::select(query, actor, players, policy, |p| {
        engine::can_affect(actor, p.steam_id, p.bot)
    }) {
        Ok(selected) => {
            if !selected.blocked.is_empty() {
                let blocked = selected
                    .blocked
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                state.reply(actor, "blocked", &blocked);
            }
            selected.allowed
        }
        Err(error) => {
            match error {
                TargetError::NotFound => state.reply(actor, "not_found", ""),
                TargetError::UnknownSelector => state.reply(actor, "unknown_selector", ""),
                TargetError::GroupForbidden => state.reply(actor, "group_forbidden", ""),
                TargetError::Ambiguous(names) => state.reply(actor, "ambiguous", &names.join(", ")),
            }
            Vec::new()
        }
    }
}

fn punishment_args(
    state: &State,
    actor: Actor,
    kind: Kind,
    args: &[String],
) -> Option<(Duration, String)> {
    let default = if kind == Kind::Ban {
        state.config.default_ban
    } else {
        state.config.default_comms
    };
    let (duration, remaining) = match args.split_first() {
        Some((first, rest)) => match Duration::parse(first) {
            Some(duration) => (duration, rest),
            None if first.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') => {
                state.reply(actor, "bad_duration", "");
                return None;
            }
            None => (default, args),
        },
        None => (default, args),
    };
    let reason = engine::clean(&remaining.join(" "));
    let reason = if reason.is_empty() {
        state
            .config
            .phrase(engine::phrase_language(actor).as_str(), "default_reason")
            .to_owned()
    } else {
        reason
    };
    Some((duration, reason))
}

fn success(state: &State, actor: Actor, command: &str, target: &str) {
    state.reply(actor, "done", &format!("{command} · {target}"));
    state.audit(actor, command, target);
    if matches!(
        command,
        "kick"
            | "ban"
            | "addban"
            | "unban"
            | "mute"
            | "unmute"
            | "gag"
            | "ungag"
            | "silence"
            | "unsilence"
    ) {
        let operator = match actor {
            Actor::Console => Some("Console".to_owned()),
            Actor::Player(slot) if !state.is_hidden(slot) => Some(engine::player_name(slot)),
            Actor::Player(_) => None,
        };
        let detail = format!("{command} · {target}");
        let detail = match operator {
            Some(name) => format!("{name}: {detail}"),
            None => detail,
        };
        for slot in 0..sdk::GetMaxClients() {
            if engine::account(slot).is_some() && actor != Actor::Player(slot) {
                state.reply(Actor::Player(slot), "moderation", &detail);
            }
        }
    }
}

fn sensitive_cvar(name: &str) -> bool {
    name == "sv_cheats"
        || name.contains("password")
        || name.contains("token")
        || name.contains("apikey")
        || name.contains("authkey")
}

pub fn imported_apply(
    state: &mut State,
    actor: Actor,
    slot: i32,
    minutes: i32,
    reason: &str,
    kind: Kind,
) -> bool {
    let Some(id) = engine::account(slot) else {
        return false;
    };
    let Some(duration) = Duration::from_minutes(minutes) else {
        return false;
    };
    let name = kind.key();
    let command = lookup(name, false).expect("punishment kind must name an online command");
    if !authorized(actor, command)
        || !engine::can_affect(actor, Some(id), false)
        || actor == Actor::Player(slot) && !state.config.admin.allow_self.contains(name)
    {
        return false;
    }
    let applied = state
        .apply(actor, id, &[kind], duration, &engine::clean(reason))
        .and_then(|rows| {
            if kind == Kind::Mute {
                state.sync_voice()?;
            }
            Ok(rows)
        });
    match applied {
        Ok(rows) => {
            let target = engine::player_name(slot);
            if kind == Kind::Ban {
                state.disconnect_banned(slot, &rows[0]);
            }
            success(state, actor, name, &target);
            true
        }
        Err(error) => {
            plugify::error!("imomoe_admin API {}: {}", name, error);
            false
        }
    }
}

#[cfg(test)]
mod selector_arg_tests {
    use super::{Player, Team, selector_args, slap_chat_args, slap_damage};
    use imomoe_admin_core::command::lookup;

    #[test]
    fn restores_split_engine_selectors_only_in_target_positions() {
        let args = ["#userid", ":", "12", "#slot", ":", "4"].map(str::to_owned);
        assert_eq!(
            &*selector_args(lookup("tp", false).unwrap(), &args),
            ["#userid:12", "#slot:4"]
        );
        assert_eq!(
            &*selector_args(lookup("kick", false).unwrap(), &args),
            ["#userid:12", "#slot", ":", "4"]
        );
        assert_eq!(
            &*selector_args(lookup("report", false).unwrap(), &args),
            args
        );
        let args = ["#userid:12", "reason"].map(str::to_owned);
        assert_eq!(&*selector_args(lookup("kick", false).unwrap(), &args), args);
    }

    fn player(user_id: i32, name: &str) -> Player {
        Player {
            slot: user_id - 1,
            user_id,
            steam_id: None,
            name: name.into(),
            team: Team::CounterTerrorist,
            alive: true,
            bot: false,
        }
    }

    #[test]
    fn slap_prefers_the_exact_full_nickname_when_both_parses_match_one_player() {
        let args = ["Bob", "10"].map(str::to_owned);
        assert_eq!(
            slap_chat_args(&args, &[player(1, "Bob 10")]),
            Ok(Some(vec!["#userid:1".into()]))
        );
    }

    #[test]
    fn slap_reports_ambiguity_only_between_distinct_players() {
        let args = ["Bob", "10"].map(str::to_owned);
        assert_eq!(
            slap_chat_args(&args, &[player(1, "Bob 10"), player(2, "Bob")]),
            Err(vec!["Bob (#userid:2)".into(), "Bob 10 (#userid:1)".into()])
        );
    }

    #[test]
    fn slap_normalizes_multi_token_nicknames_with_damage() {
        let args = ["Alice", "Smith", "25"].map(str::to_owned);
        assert_eq!(
            slap_chat_args(&args, &[player(1, "Alice Smith")]),
            Ok(Some(vec!["#userid:1".into(), "25".into()]))
        );

        let args = ["Alice", "25"].map(str::to_owned);
        assert_eq!(slap_chat_args(&args, &[player(1, "Alice")]), Ok(None));
        assert_eq!(slap_damage(&args[1]), Some(25));
    }

    #[test]
    fn slap_handles_missing_and_invalid_damage() {
        let players = [player(1, "Alice Smith")];
        assert_eq!(slap_chat_args(&[], &players), Ok(None));
        assert_eq!(
            slap_chat_args(&["Alice", "Smith"].map(str::to_owned), &players),
            Ok(Some(vec!["#userid:1".into()]))
        );
        for invalid in ["nope", "-1", "1001"] {
            let args = ["Alice", "Smith", invalid].map(str::to_owned);
            assert_eq!(slap_chat_args(&args, &players), Ok(None));
            assert_eq!(slap_damage(invalid), None);
        }

        let args = ["Bob", "1001"].map(str::to_owned);
        assert_eq!(
            slap_chat_args(&args, &[player(1, "Bob 1001"), player(2, "Bob")]),
            Ok(Some(vec!["#userid:1".into()]))
        );
    }
}
