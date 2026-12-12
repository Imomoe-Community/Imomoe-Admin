use super::{ACCOUNT, PLAYER_BINDINGS, copy_config, not_in_game};
use crate::{self as admin, engine, permissions as perm, s2sdk as sdk, state::State};
use imomoe_admin_core::{command::words, punishment::Kind, target::Actor};
use plugify::{Str, Vec3, string};
use std::{
    collections::HashSet,
    fs,
    sync::{Mutex, MutexGuard, Once},
    time::{Duration as Elapsed, Instant},
};

use sdk::{CSTeam, ListenOverride, MoveType, NetworkDisconnectionReason as Reason};

mod menu_cases;

const OP: &str = "Lead Admin";
const DEPUTY: &str = "Deputy Admin";
const PLAYER: &str = "Player With Spaces";
const PAWN: i32 = 0x10042;
const CLIENTS: i32 = 4;
const ROSTER_CLIENTS: usize = 11;

struct World {
    messages: Vec<(i32, String)>,
    permission_reads: Vec<(u64, String)>,
    name_reads: Vec<i32>,
    accounts: [u64; 4],
    authorization_lost: Option<i32>,
    zh_slot: Option<i32>,
    revoked_mute: Option<u64>,
    slapped: Vec<i32>,
    names: [String; 4],
    health: [i32; 4],
    deputy_slap: bool,
    blocked_target: Option<u64>,
    kicks: Vec<(i32, Reason, String)>,
    voice: [[ListenOverride; ROSTER_CLIENTS]; ROSTER_CLIENTS],
    voice_reads: Vec<(i32, i32)>,
    cvar_flag_checks: Vec<u64>,
    cvar_reads: Vec<u64>,
    cvar_writes: Vec<(u64, String)>,
    freezetime: String,
    movement: MoveType,
    teams: [CSTeam; 4],
    alive: [bool; 4],
    origin: [Vec3; 4],
    respawned: Vec<i32>,
    commands: Vec<String>,
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn world<T>(run: impl FnOnce(&mut World) -> T) -> T {
    run(WORLD.lock().unwrap().as_mut().unwrap())
}

// The Plugify string imports use a C-layout (data, size, capacity) token.
// In tests the token owns a Rust boxed byte slice rather than a foreign allocation.
unsafe extern "C" fn construct(data: *const u8, len: usize) -> Str {
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    let ptr = Box::into_raw(Box::<[u8]>::from(bytes));
    unsafe { std::mem::transmute::<[usize; 3], Str>([ptr.cast::<u8>() as usize, len, len]) }
}

unsafe fn raw(s: *const Str) -> [usize; 3] {
    unsafe { s.cast::<[usize; 3]>().read() }
}

unsafe extern "C" fn data(s: *const Str) -> *mut u8 {
    unsafe { raw(s)[0] as *mut u8 }
}

unsafe extern "C" fn len(s: *const Str) -> usize {
    unsafe { raw(s)[1] }
}

unsafe extern "C" fn destroy(s: *mut Str) {
    let [ptr, len, _] = unsafe { raw(s) };
    unsafe {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            ptr as *mut u8,
            len,
        )))
    };
}

unsafe extern "C" fn max_clients() -> i32 {
    CLIENTS
}
unsafe extern "C" fn present(slot: i32) -> bool {
    (0..CLIENTS).contains(&slot)
}
unsafe extern "C" fn authorized(slot: i32) -> bool {
    (0..CLIENTS).contains(&slot) && world(|w| w.authorization_lost != Some(slot))
}
unsafe extern "C" fn user_id(slot: i32) -> i32 {
    slot + 10
}
unsafe extern "C" fn account(slot: i32) -> u64 {
    world(|w| w.accounts[slot as usize])
}
unsafe extern "C" fn name(slot: i32) -> Str {
    world(|w| {
        w.name_reads.push(slot);
        Str::from_str(&w.names[slot as usize])
    })
}
unsafe extern "C" fn team(slot: i32) -> CSTeam {
    world(|w| w.teams[slot as usize])
}
unsafe extern "C" fn set_team(slot: i32, team: CSTeam) {
    world(|w| w.teams[slot as usize] = team);
}
unsafe extern "C" fn alive(slot: i32) -> bool {
    world(|w| w.alive[slot as usize])
}
unsafe extern "C" fn fake(slot: i32) -> bool {
    slot == 3
}
unsafe extern "C" fn language(slot: i32) -> Str {
    Str::from_str(if world(|w| w.zh_slot == Some(slot)) {
        "zh-Hans"
    } else {
        "en"
    })
}
unsafe extern "C" fn push(slot: i32, _: &Vec3) {
    world(|w| w.slapped.push(slot));
}
unsafe extern "C" fn get_health(slot: i32) -> i32 {
    world(|w| w.health[slot as usize])
}
unsafe extern "C" fn set_health(slot: i32, health: i32) {
    world(|w| w.health[slot as usize] = health);
}
unsafe extern "C" fn chat(slot: i32, message: &Str) {
    world(|w| w.messages.push((slot, message.as_str().into())));
}
unsafe extern "C" fn console(message: &Str) {
    unsafe { chat(-1, message) };
}
unsafe extern "C" fn log(_: plugify::StrView, _: plugify::Severity, _: &plugify::SourceLocation) {}
unsafe extern "C" fn kick(slot: i32, reason: Reason, message: &Str) {
    world(|w| w.kicks.push((slot, reason, message.as_str().into())));
}
unsafe extern "C" fn listen(receiver: i32, sender: i32) -> ListenOverride {
    world(|w| {
        w.voice_reads.push((receiver, sender));
        w.voice[receiver as usize][sender as usize]
    })
}
unsafe extern "C" fn set_listen(receiver: i32, sender: i32, value: ListenOverride) {
    world(|w| w.voice[receiver as usize][sender as usize] = value);
}
unsafe extern "C" fn permission(id: u64, node: &Str) -> perm::Status {
    let node = node.as_str();
    world(|w| w.permission_reads.push((id, node.into())));
    if node == "imomoe.admin.mute" && world(|w| w.revoked_mute == Some(id)) {
        return perm::Status::Disallow;
    }
    if id == ACCOUNT + 1 && node == "imomoe.admin.slay" && world(|w| w.deputy_slap) {
        return perm::Status::Allow;
    }
    match id - ACCOUNT {
        0 => perm::Status::Allow,
        1 if matches!(
            node,
            "imomoe.admin.ban" | "imomoe.admin.mute" | "imomoe.admin.chat"
        ) =>
        {
            perm::Status::Allow
        }
        _ => perm::Status::Disallow,
    }
}
unsafe extern "C" fn immunity(actor: u64, target: u64) -> perm::Status {
    if actor <= target && world(|w| w.blocked_target != Some(target)) {
        perm::Status::Allow
    } else {
        perm::Status::Disallow
    }
}
unsafe extern "C" fn find_cvar(name: &Str) -> u64 {
    match name.as_str() {
        "mp_freezetime" => 0,
        "example_cheat" => 2,
        "mp_roundtime" => 3,
        _ => u64::from(u16::MAX),
    }
}
unsafe extern "C" fn cvar_flag(handle: u64, flag: i64) -> bool {
    world(|w| w.cvar_flag_checks.push(handle));
    handle == 2 && flag == sdk::ConVarFlag::Cheat as i64
}
unsafe extern "C" fn get_cvar(handle: u64) -> Str {
    world(|w| {
        w.cvar_reads.push(handle);
        Str::from_str(&w.freezetime)
    })
}
unsafe extern "C" fn set_cvar(handle: u64, value: &Str, _: bool, _: bool) {
    world(|w| {
        w.cvar_writes.push((handle, value.as_str().into()));
        w.freezetime = value.as_str().into();
    });
}
unsafe extern "C" fn pawn(slot: i32) -> usize {
    if (0..CLIENTS).contains(&slot) {
        (PAWN + slot) as usize
    } else {
        0
    }
}
unsafe extern "C" fn handle(pointer: usize) -> i32 {
    pointer as i32
}
unsafe extern "C" fn valid(handle: i32) -> bool {
    (PAWN..PAWN + CLIENTS).contains(&handle)
}
unsafe extern "C" fn movement(_: i32) -> MoveType {
    world(|w| w.movement)
}
unsafe extern "C" fn set_movement(_: i32, mode: MoveType) {
    world(|w| w.movement = mode);
}
unsafe extern "C" fn origin(slot: i32) -> Vec3 {
    world(|w| w.origin[slot as usize])
}
unsafe extern "C" fn set_origin(slot: i32, pos: &Vec3) {
    world(|w| w.origin[slot as usize] = *pos);
}
unsafe extern "C" fn respawn(slot: i32) {
    world(|w| w.respawned.push(slot));
}
unsafe extern "C" fn respawn_noop(_: i32) {}
unsafe extern "C" fn server_command(command: &Str) {
    world(|w| w.commands.push(command.as_str().into()));
}

struct Session {
    dir: tempfile::TempDir,
    _bindings: MutexGuard<'static, ()>,
}

impl Session {
    fn start() -> Self {
        let bindings = PLAYER_BINDINGS.lock().unwrap();
        static HOST: Once = Once::new();
        HOST.call_once(|| {
            string::init_construct_string(construct as *const () as usize);
            string::init_destroy_string(destroy as *const () as usize);
            string::init_get_string_data(data as *const () as usize);
            string::init_get_string_length(len as *const () as usize);
            plugify::init_log(log as *const () as usize);
            plugify::PLUGIN.get_or_init(|| plugify::PluginInfo {
                id: 0,
                name: "imomoe_admin".into(),
                description: String::new(),
                version: String::new(),
                author: String::new(),
                website: String::new(),
                license: String::new(),
                location: String::new(),
                dependencies: Vec::new(),
            });
        });
        *WORLD.lock().unwrap() = Some(World {
            messages: Vec::new(),
            permission_reads: Vec::new(),
            name_reads: Vec::new(),
            accounts: [ACCOUNT, ACCOUNT + 1, ACCOUNT + 2, ACCOUNT + 3],
            authorization_lost: None,
            zh_slot: None,
            revoked_mute: None,
            slapped: Vec::new(),
            names: [OP, DEPUTY, PLAYER, "Training Bot"].map(str::to_owned),
            health: [100; 4],
            deputy_slap: false,
            blocked_target: None,
            kicks: Vec::new(),
            voice: [[ListenOverride::Default; ROSTER_CLIENTS]; ROSTER_CLIENTS],
            voice_reads: Vec::new(),
            cvar_flag_checks: Vec::new(),
            cvar_reads: Vec::new(),
            cvar_writes: Vec::new(),
            freezetime: "5".into(),
            movement: MoveType::Walk,
            teams: [CSTeam::CT, CSTeam::T, CSTeam::T, CSTeam::CT],
            alive: [true, true, true, true],
            origin: [Vec3::new(0.0, 0.0, 0.0); 4],
            respawned: Vec::new(),
            commands: Vec::new(),
        });
        unsafe {
            sdk::__s2sdk_GetMaxClients = Some(max_clients);
            sdk::__s2sdk_IsClientConnected = Some(present);
            sdk::__s2sdk_IsClientInGame = Some(present);
            sdk::__s2sdk_IsClientAuthorized = Some(authorized);
            sdk::__s2sdk_IsClientSourceTV = Some(not_in_game);
            sdk::__s2sdk_IsFakeClient = Some(fake);
            sdk::__s2sdk_GetClientSteamID64 = Some(account);
            admin::imomoe_native_base::__imomoe_native_base_GetClientUserID = Some(user_id);
            admin::imomoe_native_base::__imomoe_native_base_ForceRespawnClient = Some(respawn);
            sdk::__s2sdk_GetClientName = Some(name);
            sdk::__s2sdk_GetClientTeam = Some(team);
            sdk::__s2sdk_IsClientAlive = Some(alive);
            sdk::__s2sdk_GetClientHealth = Some(get_health);
            sdk::__s2sdk_SetClientHealth = Some(set_health);
            sdk::__s2sdk_GetClientLanguageCode = Some(language);
            sdk::__s2sdk_PrintToChat = Some(chat);
            sdk::__s2sdk_PrintToServer = Some(console);
            sdk::__s2sdk_ApplyAbsVelocityImpulseToClient = Some(push);
            sdk::__s2sdk_KickClient = Some(kick);
            sdk::__s2sdk_GetClientListening = Some(listen);
            sdk::__s2sdk_SetClientListening = Some(set_listen);
            sdk::__s2sdk_FindConVar = Some(find_cvar);
            sdk::__s2sdk_IsConVarFlagSet = Some(cvar_flag);
            sdk::__s2sdk_GetConVarValue = Some(get_cvar);
            sdk::__s2sdk_SetConVarValue = Some(set_cvar);
            sdk::__s2sdk_GetClientPawn = Some(pawn);
            sdk::__s2sdk_EntPointerToEntHandle = Some(handle);
            sdk::__s2sdk_IsValidEntHandle = Some(valid);
            sdk::__s2sdk_GetEntityMoveType = Some(movement);
            sdk::__s2sdk_SetEntityMoveType = Some(set_movement);
            sdk::__s2sdk_GetClientAbsOrigin = Some(origin);
            sdk::__s2sdk_SetClientAbsOrigin = Some(set_origin);
            sdk::__s2sdk_ChangeClientTeam = Some(set_team);
            sdk::__s2sdk_SwitchClientTeam = Some(set_team);
            sdk::__s2sdk_ServerCommand = Some(server_command);
            perm::__permissions_HasPermission = Some(permission);
            perm::__permissions_CanAffectUser = Some(immunity);
        }
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        copy_config(&config);
        admin::STATE.set(Some(State::new(config, dir.path().into()).unwrap()));
        Self {
            dir,
            _bindings: bindings,
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { admin::__imomoe_chat_prefix_GetChatPrefix = None };
        admin::STATE.set(None);
        *WORLD.lock().unwrap() = None;
    }
}

#[test]
fn each_community_broadcast_uses_one_prefix_for_all_recipients() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static DRAW: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn prefix(out: &mut Str) -> bool {
        let n = DRAW.fetch_add(1, Ordering::Relaxed) + 1;
        *out = Str::from_str(&format!(" \x0a[{n}]\x01 "));
        true
    }

    let _session = Session::start();
    unsafe {
        admin::__imomoe_chat_prefix_GetChatPrefix = Some(prefix);
        sdk::__s2sdk_PrintToChatColored = Some(chat);
    }
    engine::community_send(Actor::Console, "Rules");
    assert_eq!(messages(), [(-1, "Rules".into())]);
    for (message, expected) in [
        ("First", "{bluegrey}[1]\x01 First"),
        ("Second", "{bluegrey}[2]\x01 Second"),
    ] {
        engine::community_broadcast(message);
        assert_eq!(
            messages(),
            (0..3)
                .map(|slot| (slot, expected.to_owned()))
                .collect::<Vec<_>>()
        );
    }
    unsafe { admin::__imomoe_chat_prefix_GetChatPrefix = None };
    engine::community_broadcast("First");
    assert_eq!(
        messages(),
        (0..3)
            .map(|slot| (slot, "First".into()))
            .collect::<Vec<_>>()
    );
}

fn run(actor: Actor, command: &str) {
    if command.starts_with(['!', '/']) {
        let Actor::Player(slot) = actor else {
            panic!("chat fixture requires a player");
        };
        assert_eq!(say(slot, command), sdk::ResultType::Stop);
    } else {
        let args = words(command).unwrap();
        admin::handle_console(actor, args.iter().map(String::as_str));
    }
}

fn messages() -> Vec<(i32, String)> {
    world(|w| std::mem::take(&mut w.messages))
}

fn say(slot: i32, text: &str) -> sdk::ResultType {
    admin::handle_say(slot, "say", text)
}

#[test]
fn group_mutes_reconcile_voice_once_and_failed_silence_keeps_committed_targets() {
    let session = Session::start();
    let voice_reads = || {
        let mut reads = world(|w| std::mem::take(&mut w.voice_reads));
        reads.sort_unstable();
        reads
    };
    let human_pairs = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];

    run(Actor::Console, "imomoe_mute @humans 0");
    assert_eq!(voice_reads(), human_pairs);
    for slot in 0..3 {
        assert!(admin::IsClientMuted(slot) && !admin::IsClientGagged(slot));
    }
    assert!(world(|w| {
        human_pairs
            .iter()
            .all(|&(r, s)| w.voice[r as usize][s as usize] == ListenOverride::Mute)
    }));

    run(Actor::Console, "imomoe_unmute @humans");
    assert_eq!(voice_reads(), human_pairs);
    for slot in 0..3 {
        assert!(!admin::IsClientMuted(slot) && !admin::IsClientGagged(slot));
    }
    messages();

    // Fail after the second player's mute INSERT so SQLite must roll it back.
    let db = rusqlite::Connection::open(session.dir.path().join("data/imomoe_admin.db")).unwrap();
    db.execute_batch(&format!(
        "CREATE TRIGGER reject_gag BEFORE INSERT ON punishments
         WHEN NEW.kind = 'gag' AND NEW.steam_id = {}
         BEGIN SELECT RAISE(ABORT, 'test write failure'); END;",
        ACCOUNT + 1,
    ))
    .unwrap();
    run(Actor::Console, "imomoe_silence @humans 0");
    assert_eq!(voice_reads(), [(1, 0), (2, 0)]);
    assert!(admin::IsClientMuted(0) && admin::IsClientGagged(0));
    assert_eq!(world(|w| w.voice[1][0]), ListenOverride::Mute);
    for slot in [1, 2] {
        assert!(!admin::IsClientMuted(slot) && !admin::IsClientGagged(slot));
    }
    assert!(messages().contains(&(-1, "Operation failed. Check the server log.".into())));
}

#[test]
fn chat_slap_preserves_explicit_targets_and_resolves_full_unquoted_nicknames() {
    let session = Session::start();
    let actor = Actor::Player(0);
    for input in [
        "!slap Player With Spaces 0",
        "!slap Player With Spaces",
        r#"!slap "Player With Spaces" 0"#,
        "!slap With 0",
        "!slap #userid:12",
    ] {
        run(actor, input);
        assert!(
            messages().contains(&(0, format!("Applied: slap · {PLAYER}"))),
            "{input}"
        );
    }
    run(actor, "!slap Player With Spaces 9");
    run(actor, r#"ImOmOe_SlAp "Player With Spaces" 2"#);
    assert_eq!(world(|w| w.slapped.clone()), [2; 7]);
    assert_eq!(world(|w| w.health), [100, 100, 89, 100]);
    let log = fs::read_to_string(session.dir.path().join("data/audit.log")).unwrap();
    assert_eq!(log.lines().count(), 7);
    assert!(log.lines().all(|line| {
        let row: serde_json::Value = serde_json::from_str(line).unwrap();
        row["actor"] == ACCOUNT && row["command"] == "slap" && row["target"] == PLAYER
    }));
}

#[test]
fn chat_slap_refuses_ambiguous_boundaries_before_immunity_and_keeps_other_grammars() {
    let _session = Session::start();
    let actor = Actor::Player(0);
    world(|w| w.names[3] = format!("{PLAYER} 0"));
    run(actor, "!slap Player With Spaces 0");
    let output = messages();
    assert!(output[0].1.contains("#userid:12") && output[0].1.contains("#userid:13"));
    assert!(output[1].1.contains("!slap #userid:<N>"));
    world(|w| w.names[3] = "Player  With Spaces".into());
    run(actor, "!slap Player With Spaces");
    assert!(messages()[0].1.contains("More than one player matched"));
    world(|w| {
        w.names[3] = "Training Bot".into();
        w.deputy_slap = true;
    });
    run(actor, "!slap Player With Spaces 1001");
    assert!(
        messages()
            .iter()
            .any(|(_, text)| text.starts_with("Usage:"))
    );
    run(actor, r#"!slap "Player With Spaces"#);
    assert!(
        messages()
            .iter()
            .any(|(_, text)| text.starts_with("Usage:"))
    );
    run(Actor::Player(1), "!slap Lead Admin 0");
    assert!(messages().contains(&(1, format!("Not allowed to target: {OP}"))));
    assert!(world(|w| w.slapped.is_empty()));
    world(|w| w.names[2] = "Player  With Spaces".into());
    run(actor, "!slap Player With Spaces 0");
    assert!(messages().contains(&(0, "Applied: slap · Player  With Spaces".into())));
    world(|w| w.names[2] = PLAYER.to_owned());
    run(actor, r#"!kick "Player With Spaces" 0 keep this reason"#);
    assert_eq!(
        world(|w| w.kicks.clone()),
        [(2, Reason::Kicked, "0 keep this reason".into())]
    );
}

#[test]
fn kick_uses_the_targets_language_when_no_reason_is_given() {
    let _session = Session::start();
    world(|w| w.zh_slot = Some(2));
    run(Actor::Player(0), "!kick #userid:12");
    assert_eq!(
        world(|w| std::mem::take(&mut w.kicks)),
        [(2, Reason::Kicked, "你已被管理员踢出。".into())]
    );
}

#[test]
fn high_risk_commands_reject_groups_and_ambiguity_before_any_penalty() {
    let _session = Session::start();
    for cmd in ["imomoe_ban", "imomoe_kick", "imomoe_noclip"] {
        for selector in ["@all", "@t", "@ct", "@bots"] {
            run(Actor::Console, &format!("{cmd} {selector}"));
            assert_eq!(
                messages(),
                [(-1, "This command requires a single target.".into())]
            );
        }
    }
    run(Actor::Console, "imomoe_kick Admin");
    let output = messages();
    assert!(output[0].1.contains("Lead Admin (#userid:10)"));
    assert!(output[0].1.contains("Deputy Admin (#userid:11)"));
    world(|w| {
        assert!(w.kicks.is_empty());
        assert_eq!(w.movement, MoveType::Walk);
    });
    assert!(
        admin::with_state(|s| s.store.list_bans(crate::state::now(), 0, 8).unwrap())
            .unwrap()
            .is_empty()
    );
    run(
        Actor::Console,
        r#"imomoe_kick "Player With Spaces" quoted reason"#,
    );
    assert_eq!(
        world(|w| std::mem::take(&mut w.kicks)),
        [(2, Reason::Kicked, "quoted reason".into())]
    );
}

#[test]
fn command_permission_immunity_and_self_apply_before_group_penalties() {
    let _session = Session::start();
    run(Actor::Player(2), "!mute #slot:0 0");
    assert_eq!(messages(), [(2, "Permission denied.".into())]);
    run(Actor::Player(1), "!silence #slot:2 0"); // Mute but no gag permission.
    assert_eq!(messages(), [(1, "Permission denied.".into())]);
    assert!(!admin::IsClientMuted(2));
    assert!(!admin::IsClientGagged(2));
    run(Actor::Player(1), "!mute @humans 0");
    assert!(!admin::IsClientMuted(0)); // Higher immunity.
    assert!(!admin::IsClientMuted(1)); // Self.
    assert!(admin::IsClientMuted(2));
    let output = messages();
    assert!(output.iter().any(|(slot, text)| *slot == 1
        && text.starts_with("Not allowed to target:")
        && text.contains(OP)
        && text.contains(DEPUTY)));
}

#[test]
fn ban_list_pages_hide_expired_rows_and_require_the_ban_permission() {
    use imomoe_admin_core::punishment::{Mutation, Punishment};

    let _session = Session::start();
    let now = admin::state::now();
    let base = ACCOUNT + 100;
    admin::with_state(|state| {
        for (index, expires_at) in (0..10).map(|index| (index, (index == 9).then_some(now - 1))) {
            let row = Punishment {
                steam_id: base + index,
                kind: Kind::Ban,
                actor: None,
                reason: format!("ban {index}"),
                created_at: now - 60,
                expires_at,
            };
            state.store.mutate(Mutation::Apply(&[row]), now).unwrap();
        }
    })
    .unwrap();

    assert_eq!(say(2, "!banlist"), sdk::ResultType::Stop);
    assert_eq!(messages(), [(2, "Permission denied.".into())]);
    assert_eq!(say(1, "!banlist"), sdk::ResultType::Stop);
    let first = messages();
    assert_eq!(first[0], (1, "Active bans · page 1".into()));
    assert_eq!(
        first[1..]
            .iter()
            .map(|(slot, text)| (
                *slot,
                text.split(" · ").next().unwrap().parse::<u64>().unwrap()
            ))
            .collect::<Vec<_>>(),
        (1..=8)
            .rev()
            .map(|index| (1, base + index))
            .collect::<Vec<_>>()
    );
    run(Actor::Console, "imomoe_banlist 2");
    assert_eq!(
        messages(),
        [
            (-1, "Active bans · page 2".into()),
            (-1, format!("{base} · Permanent · ban 0")),
        ]
    );
}

#[test]
fn cvar_reads_writes_and_restore_are_limited_to_safe_allowlisted_handles() {
    let _session = Session::start();
    admin::with_state(|state| {
        state.config.admin.cvar_allowlist = ["mp_freezetime".into(), "example_cheat".into()].into();
    });
    for name in ["mp_roundtime", "example_cheat"] {
        run(Actor::Console, &format!("imomoe_cvar {name}"));
        run(Actor::Console, &format!("imomoe_cvar {name} 99"));
    }
    assert_eq!(
        messages(),
        vec![
            (
                -1,
                "That ConVar is not available through this command.".into()
            );
            4
        ]
    );
    world(|w| {
        assert!(w.cvar_reads.is_empty());
        assert!(w.cvar_writes.is_empty());
    });
    run(Actor::Console, "imomoe_cvar MP_FREEZETIME");
    run(Actor::Console, "imomoe_cvar mp_freezetime 11");
    run(Actor::Console, "imomoe_cvar mp_freezetime 5");
    assert_eq!(
        messages(),
        [
            (-1, "mp_freezetime = 5".into()),
            (-1, "mp_freezetime = 11".into()),
            (-1, "mp_freezetime = 5".into()),
        ]
    );
    world(|w| {
        assert_eq!(w.cvar_reads, [0, 0, 0]);
        assert_eq!(w.cvar_writes, [(0, "11".into()), (0, "5".into())]);
    });
}

#[test]
fn missing_allowlisted_cvar_is_denied_before_using_the_handle() {
    let _session = Session::start();
    admin::with_state(|state| {
        state
            .config
            .admin
            .cvar_allowlist
            .insert("missing_cvar".into());
    });
    run(Actor::Console, "imomoe_cvar missing_cvar");
    run(Actor::Console, "imomoe_cvar missing_cvar 99");
    assert_eq!(
        messages(),
        vec![
            (
                -1,
                "That ConVar is not available through this command.".into()
            );
            2
        ]
    );
    world(|w| {
        assert!(w.cvar_flag_checks.is_empty());
        assert!(w.cvar_reads.is_empty());
        assert!(w.cvar_writes.is_empty());
    });
}

#[test]
fn roster_checks_each_permission_once_and_uses_current_grants() {
    let _session = Session::start();
    run(Actor::Player(2), "!admins");
    assert_eq!(messages(), [(2, OP.into()), (2, DEPUTY.into())]);
    let public = world(|w| std::mem::take(&mut w.permission_reads));
    run(Actor::Console, "imomoe_who");
    let deputy = |slap: bool| {
        let extra = if slap { ", imomoe.admin.slay" } else { "" };
        format!("{DEPUTY}: imomoe.admin.ban, imomoe.admin.chat, imomoe.admin.mute{extra}")
    };
    assert!(messages().contains(&(-1, deputy(false))));
    let detailed = world(|w| std::mem::take(&mut w.permission_reads));
    world(|w| w.deputy_slap = true);
    run(Actor::Console, "imomoe_who");
    assert!(messages().contains(&(-1, deputy(true))));

    let unique = |calls: &[(u64, String)]| calls.iter().collect::<HashSet<_>>().len();
    assert_eq!(
        [public.len(), detailed.len()],
        [unique(&public), unique(&detailed)]
    );
}

#[test]
fn chat_report_reads_only_the_reporting_players_name() {
    let _session = Session::start();
    assert_eq!(say(2, "@round issue"), sdk::ResultType::Stop);
    let output = messages();
    let report = format!("[Report] {PLAYER}: round issue");
    assert!(output.contains(&(0, report.clone())) && output.contains(&(1, report)));
    assert_eq!(world(|w| w.name_reads.clone()), [2]);
}

#[test]
fn hidden_admin_leaves_public_list_and_attribution_but_stays_on_duty() {
    let _session = Session::start();
    run(Actor::Player(2), "!admins");
    assert_eq!(messages(), [(2, OP.into()), (2, DEPUTY.into())]);
    run(Actor::Player(0), "!kick #userid:12");
    assert!(messages().contains(&(1, format!("[Admin] {OP}: kick · {PLAYER}"))));
    run(Actor::Player(0), "!hide");
    assert!(admin::IsAdminHidden(0));
    messages();
    run(Actor::Player(2), "!admins");
    assert_eq!(messages(), [(2, DEPUTY.into())]);
    run(Actor::Player(0), "!who");
    assert!(
        messages()
            .iter()
            .any(|(_, text)| text.starts_with("Lead Admin [hidden]:"))
    );
    run(Actor::Player(0), "!kick #userid:12");
    assert!(messages().contains(&(1, format!("[Admin] kick · {PLAYER}"))));
    run(Actor::Player(0), "!hide");
    assert!(!admin::IsAdminHidden(0));
}

#[test]
fn private_team_chat_never_becomes_a_report_when_the_command_spelling_changes() {
    let session = Session::start();
    let reports = session.dir.path().join("data/reports.log");
    assert_eq!(
        admin::handle_say(1, "SaY_TeAm", "@ Keep My Case"),
        sdk::ResultType::Stop
    );
    let message = format!("[Admin chat] {DEPUTY}: Keep My Case");
    assert_eq!(messages(), [(0, message.clone()), (1, message)]);
    assert_eq!(
        admin::handle_say(2, "SAY_TEAM", "@ Private"),
        sdk::ResultType::Stop
    );
    assert_eq!(messages(), [(2, "Permission denied.".into())]);
    assert!(!reports.exists());

    assert_eq!(
        admin::handle_say(2, "SaY", "@ Report This"),
        sdk::ResultType::Stop
    );
    let entry: serde_json::Value = serde_json::from_slice(&fs::read(reports).unwrap()).unwrap();
    assert_eq!(entry["message"], "Report This");
}

#[test]
fn report_cooldown_is_per_account_and_only_accepted_reports_are_saved_and_forwarded() {
    let session = Session::start();
    run(Actor::Player(0), "!hide");
    messages();
    admin::with_state(|state| {
        let start = Instant::now();
        assert!(state.report(2, "first", start).unwrap());
        world(|w| {
            w.accounts.swap(1, 2);
            w.names.swap(1, 2);
        });
        assert!(
            !state
                .report(1, "spam", start + Elapsed::from_secs(59))
                .unwrap()
        );
        assert!(
            state
                .report(2, "another", start + Elapsed::from_secs(59))
                .unwrap()
        );
        assert!(
            state
                .report(1, "after", start + Elapsed::from_secs(60))
                .unwrap()
        );
        assert!(state.report(3, "bot", start).is_err());
    })
    .unwrap();
    let output = messages();
    assert_eq!(
        output,
        [
            (0, format!("[Report] {PLAYER}: first")),
            (1, format!("[Report] {PLAYER}: first")),
            (0, format!("[Report] {DEPUTY}: another")),
            (2, format!("[Report] {DEPUTY}: another")),
            (0, format!("[Report] {PLAYER}: after")),
            (2, format!("[Report] {PLAYER}: after")),
        ]
    );
    let logs = fs::read_to_string(session.dir.path().join("data/reports.log")).unwrap();
    let logged: Vec<serde_json::Value> = logs
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        logged
            .iter()
            .map(|entry| entry["message"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["first", "another", "after"]
    );
    assert_eq!(logged[0]["steam_id"].as_u64(), Some(ACCOUNT + 2));
}

#[test]
fn state_queries_and_exports_return_defaults_until_loaded() {
    let _session = Session::start();
    admin::STATE.set(None);
    let reason = Str::from_str("unloaded");
    assert!(!admin::IsClientMuted(0));
    assert!(!admin::IsClientGagged(0));
    assert!(!admin::IsAdminHidden(0));
    assert!(!admin::CanTarget(-1, 0));
    assert!(!admin::ApplyBan(-1, 0, 5, &reason));
    assert!(!admin::ApplyMute(-1, 0, 5, &reason));
    assert!(!admin::ApplyGag(-1, 0, 5, &reason));
    assert!(!admin::OwnsClientNoclip(0, PAWN));
    admin::KickClient(0, &reason);
    admin::NotifyAdmins(&reason);
    assert!(messages().is_empty());
    assert!(world(|w| w.kicks.is_empty()));
}

#[test]
fn exported_target_and_punishment_methods_enforce_actor_target_and_duration_boundaries() {
    let _session = Session::start();
    let reason = Str::from_str("test penalty");
    assert!(!admin::CanTarget(-2, 0));
    assert!(!admin::CanTarget(-1, CLIENTS));
    assert!(!admin::CanTarget(1, 0));
    assert!(admin::CanTarget(1, 2));
    assert!(admin::CanTarget(-1, 0));
    assert!(admin::CanTarget(-1, 3)); // Console can target a bot, but cannot persist a Steam punishment for it.
    for apply in [
        admin::ApplyBan as extern "C" fn(i32, i32, i32, &Str) -> bool,
        admin::ApplyMute,
        admin::ApplyGag,
    ] {
        for (actor, target, duration) in [
            (-2, 2, 1),
            (2, 0, 1),
            (1, 0, 1),
            (0, 0, 1),
            (-1, 2, -1),
            (-1, 3, 1),
        ] {
            assert!(
                !apply(actor, target, duration, &reason),
                "{actor}, {target}, {duration}"
            );
        }
    }
    assert!(world(|w| w.kicks.is_empty()));
    assert!(!admin::IsClientMuted(2));
    assert!(!admin::IsClientGagged(2));
    assert!(admin::ApplyMute(1, 2, 0, &reason));
    assert!(admin::IsClientMuted(2));
    assert!(!admin::IsClientMuted(CLIENTS));
    assert!(!admin::IsClientGagged(2));
    assert_eq!(world(|w| w.voice[0][2]), ListenOverride::Mute);
    // This deputy has mute, but not gag. The lead can gag without changing voice.
    assert!(!admin::ApplyGag(1, 2, 2, &reason));
    assert!(admin::ApplyGag(0, 2, 2, &reason));
    assert!(admin::IsClientGagged(2));
    assert_eq!(world(|w| w.voice[0][2]), ListenOverride::Mute);
    assert!(admin::ApplyBan(-1, 2, 2, &reason));
    let kicked = world(|w| std::mem::take(&mut w.kicks));
    assert_eq!(kicked.len(), 1);
    assert_eq!((kicked[0].0, kicked[0].1), (2, Reason::RejectBanned));
    assert!(kicked[0].2.contains("test penalty"));
    admin::with_state(|state| {
        let rows = state
            .store
            .active(ACCOUNT + 2, crate::state::now())
            .unwrap();
        let ban = rows.iter().find(|row| row.kind == Kind::Ban).unwrap();
        let mute = rows.iter().find(|row| row.kind == Kind::Mute).unwrap();
        let gag = rows.iter().find(|row| row.kind == Kind::Gag).unwrap();
        assert_eq!(ban.expires_at.unwrap() - ban.created_at, 120);
        assert_eq!(mute.expires_at, None);
        assert_eq!(mute.actor, Some(ACCOUNT + 1));
        assert_eq!(gag.expires_at.unwrap() - gag.created_at, 120);
        assert_eq!(gag.actor, Some(ACCOUNT));
    })
    .unwrap();
    assert!(admin::IsClientGagged(2));
    assert!(!admin::IsClientGagged(CLIENTS));
}

#[test]
fn exported_kick_notification_and_noclip_route_only_to_expected_recipients() {
    let _session = Session::start();
    assert!(!admin::OwnsClientNoclip(0, PAWN));
    run(Actor::Player(0), "!noclip @me");
    assert!(admin::OwnsClientNoclip(0, PAWN));
    assert!(!admin::OwnsClientNoclip(0, PAWN + 1));
    assert!(!admin::OwnsClientNoclip(1, PAWN));
    let reason = Str::from_str("test\nkick");
    admin::KickClient(CLIENTS, &reason);
    assert!(world(|w| w.kicks.is_empty()));
    admin::KickClient(0, &reason);
    assert_eq!(
        world(|w| std::mem::take(&mut w.kicks)),
        [(0, Reason::Kicked, "testkick".into())]
    );
    assert!(!admin::OwnsClientNoclip(0, PAWN));
    assert_eq!(world(|w| w.movement), MoveType::Walk);
    messages();
    admin::NotifyAdmins(&Str::from_str("hello\nadmins"));
    assert_eq!(
        messages(),
        [
            (0, "[Admin chat] helloadmins".into()),
            (1, "[Admin chat] helloadmins".into())
        ]
    );
}

#[test]
fn rescue_and_match_commands_check_player_state_and_deliver_fixed_engine_actions() {
    let session = Session::start();
    world(|w| {
        w.alive[1] = false;
        w.origin[2] = Vec3::new(10.0, 20.0, 30.0);
    });
    run(Actor::Console, "imomoe_tp #slot:0 #slot:1");
    assert_eq!(world(|w| w.origin[0].z), 0.0);
    run(Actor::Console, "imomoe_tp #slot:0 #slot:2");
    assert_eq!(
        world(|w| (w.origin[0].x, w.origin[0].y, w.origin[0].z)),
        (10.0, 20.0, 110.0)
    );
    run(Actor::Console, "imomoe_respawn #slot:2");
    run(Actor::Console, "imomoe_respawn #slot:1");
    assert_eq!(world(|w| std::mem::take(&mut w.respawned)), [1]);
    unsafe {
        admin::imomoe_native_base::__imomoe_native_base_ForceRespawnClient = Some(respawn_noop);
    }
    run(Actor::Console, "imomoe_respawn #slot:1");
    unsafe {
        admin::imomoe_native_base::__imomoe_native_base_ForceRespawnClient = Some(respawn);
    }
    let output = messages();
    assert!(
        output
            .iter()
            .any(|(_, message)| message == &format!("Respawn requested: {DEPUTY}")),
        "{}",
        output
            .iter()
            .map(|(_, message)| message.as_str())
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let audit = fs::read_to_string(session.dir.path().join("data/audit.log")).unwrap();
    assert!(audit.lines().any(|line| {
        let entry: serde_json::Value = serde_json::from_str(line).unwrap();
        entry["command"] == "respawn_requested" && entry["target"] == DEPUTY
    }));
    run(Actor::Console, "imomoe_team #slot:2 spec");
    run(Actor::Console, "imomoe_swap #slot:2");
    assert_eq!(world(|w| w.teams[2]), CSTeam::Spectator);
    run(Actor::Console, "imomoe_swap #slot:0");
    assert_eq!(world(|w| w.teams[0]), CSTeam::T);
    run(Actor::Player(2), "!pause");
    run(Actor::Console, "imomoe_restart 61");
    assert!(world(|w| w.commands.is_empty()));
    for command in ["imomoe_restart 2", "imomoe_pause", "imomoe_unpause"] {
        run(Actor::Console, command);
    }
    assert_eq!(
        world(|w| std::mem::take(&mut w.commands)),
        ["mp_restartgame 2", "mp_pause_match", "mp_unpause_match"]
    );
}
