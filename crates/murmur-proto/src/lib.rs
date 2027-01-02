//! Every message murmur stores, sends to peers or accepts from clients.
//!
//! - `event`: contents of the replicated log.
//! - `wire`: machine to machine, encoded with postcard.
//! - `request`, `reply`: CLI, MCP server, hooks and window to the daemon, encoded as JSON.

mod around;
mod asked;
mod asks;
mod attachment;
mod backup;
mod backup_words;
mod change;
mod claude;
mod claudes;
mod clip;
mod clock;
mod codes;
mod concepts;
mod context;
mod control;
mod dialog;
mod disk;
mod drive;
mod ends;
mod event;
mod explained;
mod facts;
mod failure;
mod find;
mod flow;
mod gate;
mod guide;
mod held;
mod help;
mod holds;
mod hue;
mod inbox;
mod invitation;
mod item;
mod leading;
mod lend;
mod level;
mod limit;
mod limit_refused;
mod local;
mod log;
mod machine;
mod messages;
mod moving;
mod net;
mod net_list;
mod net_move;
mod no_answer;
mod old;
mod on_screen;
mod own;
mod pace;
mod packed;
mod page;
mod paste;
mod people;
mod people_ask;
mod permit;
mod person;
mod plan;
mod plan_use;
mod plane;
mod plane_rules;
mod points;
mod priority;
mod proof;
mod proposal;
mod reach;
mod record;
mod refused;
mod reply;
mod request;
mod roles;
mod room;
mod route;
mod router;
mod rules;
mod scope;
mod share;
mod signs;
mod skips;
mod sounds;
mod ssh;
mod ssh_problem;
mod start;
mod start_here;
mod start_windows;
mod storage;
mod stream;
mod subagents;
mod talk;
mod task;
mod task_shown;
mod template;
mod terminal;
mod title;
mod transfer;
mod trust;
mod turn;
mod typed;
mod updates;
mod used;
mod verdict;
mod versions;
mod warnings;
mod wire;
mod work;

pub use around::{
    AGENT_KNOCK_MILLIS, ALL_KNOCKS_A_DAY, AroundAsk, AroundReply, BlockedSource, KNOCK_MILLIS,
    KNOCKS_A_DAY, Knock, KnockInfo, KnockWant, MAX_ROOM_ABOUT, NetAnswer, NetAsked, NetPerson,
    NetQuestion, NetRoom, NetState, NetTimes, OPEN_KNOCKS,
};
pub use asked::{Asked, READS};
pub use asks::{
    AppAsk, ArrangeAsk, ChangeAsk, DefaultsAsk, FirstPin, PlaneAsk, RoomAsk, TaskAsk, UpdateAsk,
};
pub use attachment::Attachment;
pub use backup::{
    AutoBackup, BACKUP_ENDING, BACKUP_LATE_MILLIS, BACKUP_PART, BackupAgent, BackupAsk, BackupFile,
    BackupHas, BackupMade, BackupPiece, BackupReply, BackupRoom, BackupState, LostPreview,
    NOT_IN_BACKUP, RestoreHow, RestorePreview, Restored, RoomFate, StillThere, THIEF_READS,
};
pub use backup_words::{Forms, Sections, names_of};
pub use change::{
    ApprovalOf, Change, ChangeInfo, Flow, GuestWish, MAX_OPEN_CHANGES, MAX_PROGRAM,
    MAX_ROOM_CHANGES, MAX_WHY, NamedChange, Outcome, REFUSED_MILLIS,
};
pub use claude::{
    ClaudeChange, ClaudeHook, ClaudeParts, ClaudePlugin, ClaudeRefused, ClaudeRule, ClaudeScope,
    ClaudeScreen, HOOKS_NOTE, KEY_MASK, LOGIN_NOTE, LivePart, LiveParts, MAX_LISTED, MAX_MEMORY,
    MAX_SERVER_PARTS, MEMORY_NOTE, McpDraft, McpKind, McpServer, McpShown, McpState, McpValue,
    MemoryFile, MemoryInfo, NEXT_START, PluginState, RuleKind, SAVED_KEY, SERVERS_NOTE,
    SKILLS_NOTE, hide_keys, login_command, read_server, tools_key,
};
pub use claudes::{ElsewhereAgent, FoundClaude};
pub use clip::ClipAsk;
pub use clock::{
    CheckRun, FlowTime, Loss, MAX_CHECK_RUNS, MAX_EXPECT_MILLIS, STALE_MILLIS, Spent, SpentOn,
    TaskTime, day_end, day_of, is_commit, length_of, length_typed, long, still_valid,
};
pub use codes::Codes;
pub use concepts::CONCEPTS;
pub use context::{
    CONTEXT_BUDGET, CONTEXT_TOLD_MILLIS, CONTEXT_WISHES_PER_DAY, ContextAnswer, ContextAsk,
    ContextEnd, ContextEntry, ContextEvent, ContextInfo, ContextOf, ContextPart, ContextProposal,
    ContextRead, ContextRefused, ContextReply, ContextTexts, ContextVersion, ContextWay,
    ContextWish, KEPT_CONTEXTS, MAX_CONTEXT, MAX_CONTEXT_NOTE, check_context, context_gone,
    room_texts,
};
pub use control::{
    Allowed, ControlAsk, ControlKind, ControlReply, ControlRoom, Errand, MAX_WAITING,
    MachineSettings, PeerControl, Sealed, TRY_SECONDS, WAITS_MILLIS, WaitingChange,
};
pub use dialog::{
    Ask, Choice, Closed, Dialog, DialogReply, MAX_CHOICES, MAX_DETAIL, MAX_DIALOG, MAX_OFFERS,
    MAX_PICK, Offer, Permission, Pick,
};
pub use disk::{
    DiskAsk, DiskScan, Found, Group, GroupKind, MAX_LEVELS, MAX_PARTS, Measure, Part, Progress,
};
pub use drive::{
    AgentCommand, AgentState, CommandRun, CommandSource, DriveAsk, DriveOrder, DriveReply,
    DriveWay, Effort, FOOTER_NOTE, FoundCommand, FreshAsk, KEPT_RUNS, MAX_COMMANDS, MAX_RUN_TEXT,
    MAX_RUN_WORDS, MODEL_NOTE, MODELS, ROUTER_NOTE, RunAsk, RunEnd, RunState, SetAsk, Told, Tune,
    TuneOf, Tunes, Typed, Usable, main_name, typed, usable,
};
pub use ends::{
    Ends, MAX_RULE_MILLIS, NamedRule, RULE_ENDED_MILLIS, RULE_SOON_MILLIS, RuleNotice, TimedRule,
    length, read_length, rule_words,
};
pub use event::{
    Answer, Delivery, EntryId, Event, HumanId, MAX_HOPS, Message, Order, Question, Reason, Sender,
};
pub use explained::{Explained, explain_with, explained};
pub use facts::{ChosenAgent, Facts, LastTurn, Tuned, Update};
pub use failure::Failure;
pub use find::{
    FOUND_AT_ONCE, FindAsk, Findings, MAX_FIND, MIN_FIND, Past, PastBy, PastKind, PastLine,
};
pub use flow::{
    FLOW_DAYS, FLOW_ENOUGH, FlowAgent, FlowGoal, FlowStage, FlowTask, ForYou, MAX_FLOW_TASKS,
    ProjectFlow, Stage, Stuck, StuckWhy, TaskFlows, Trend, Turn, Wanted,
};
pub use gate::{Gate, GateSet};
pub use guide::{
    ADD_OPEN, ASK, AUTO, CREATE, ClaudeThere, GUIDE, Guide, GuideFacts, GuideLine, GuideMark,
    GuideStep, INSTALL, INSTALL_WINDOWS, JOIN, LOG_IN, SETUP_LOG, START, SetupState, SetupWords,
    Step, Tools,
};
pub use held::Held;
pub use help::{
    HELP_SECONDS, HelpAsk, HelpText, HelpTurn, MAX_HELP_TURNS, MAX_HELP_WISH, PeerHelp,
};
pub use holds::Hold;
pub use hue::{HUES, give_hues, pick_hue, usual_hue};
pub use inbox::{INBOX_ITEMS, InboxItem, MAX_READ, Waiting};
pub use invitation::{InvalidInvitation, Invitation};
pub use item::Item;
pub use leading::{
    LEAD_BEGIN, LeadAsk, LeadChange, LeadGone, LeadLack, LeadNotes, LeadStep, MAX_LEAD_NOTES,
    NextLead, ShownNotes,
};
pub use lend::{LendAnswer, Loan, OPEN_WISHES, WISH_MILLIS, WISHES_A_DAY, WishInfo, WishState};
pub use level::{Check, FlowCheck, FlowRules, Level, Preset, ProjectLevel, ProjectLevels};
pub use limit::{
    AtLimit, Counting, LimitAsk, LimitFacts, LimitKind, LimitNotice, LimitOf, LimitRow, LimitUse,
    PlanWindow, WorkLimits, counting,
};
pub use limit_refused::{EndProblem, LimitRefused};
pub use local::{
    AtLogin, LocalAsk, LocalCheck, LocalKey, LocalKeys, LocalPlace, LocalReply, MAX_KEY_TEST,
};
pub use log::{
    ClipboardUse, LOG_AGENTS, LOG_OPEN_SECONDS, LogAsk, LogLevel, LogPart, LogRecord, LogWanted,
    MAX_LOG, MachineLog,
};
pub use machine::{
    AgentLoad, Battery, Charging, Cpu, Disk, DiskKind, Family, Gpu, Heat, Known, LIVE_EVERY_MILLIS,
    LIVE_WAIT_MILLIS, Live, MAX_POINTS, MachineAsk, MachineReply, MachineTopic, Memory, Missing,
    Net as NetLoad, POINT_EVERY_MILLIS, Point, Pressure, Process, Specs, Speed, Swap, SwapKind,
    SwapPlace,
};
pub use messages::MessageAsk;
pub use moving::{Moved, MovedStep, StepButton, StepState, UpdateStep, is_before_0_9, plane_ends};
pub use net::{FoundNet, NetChange, NetId, NetInfo, Nets};
pub use net_list::{
    GuestNet, MAX_SIGNED_IN, NEVER_ACTIVE, NetCondition, NetLine, NetList, NetMachine, NetsRoom,
    NewNet, OwnNets, PeerNet, RoomNet, SignedIn,
};
pub use net_move::{MoveFate, MoveMachine, MovePreview, MoveState, MoveStep, RoomMove};
pub use no_answer::{Cause, NoAnswer, Words, YOU};
pub use old::{MemberRoles, OldApprovalOf, OldChange, TeamPatch};
pub use on_screen::{
    BoxStyle, LocalScreen, MAX_EDGE, OnMonitor, ScreenChange, ScreenPart, ScreenPlace,
    ScreenSettings, Spot,
};
pub use own::{
    FORGOTTEN_MILLIS, Forgotten, ForgottenInfo, FoundHuman, Guessed, LoginAsk, LoginInfo,
    LoginReply, MAX_OWN_MACHINES, OwnFacts, OwnMachine, OwnRoom, OwnRooms, PasswordChange, PeerOwn,
    PeerOwnAnswer, RoomState, RoomThere, TICKET_MILLIS, Ticket,
};
pub use pace::{MAX_AT_ONCE, MayTest, PaceRule, PaceSet, Paces, ProjectPace, WorkPhase};
pub use packed::{NotUnderstood, Packed};
pub use page::{
    MAX_SIGN_INS, MAX_TRIES, NEW_SIGN_IN_MILLIS, PageAsk, PageChoice, PageFacts, PageInfo,
    PageMachine, PageRank, PageTry, SIGNED_IN_MILLIS, SignIn,
};
pub use paste::{PasteInfo, PasteState, Pasted};
pub use people::{HumanInfo, InvitationInfo, RoomAgent, RoomBrief, RoomInfo, RoomMachine};
pub use people_ask::{PERSON_LINES, PeopleAsk, PeopleReply};
pub use permit::{Permit, Permits, Permitted, permit_terms};
pub use person::{PersonBond, PersonChat, PersonLine, PersonNote, PersonState};
pub use plan::{
    LOOSE_TASKS, MAX_AFTER, MAX_GOAL_TASKS, MAX_TASK_QUESTIONS, Planned, Risk, TaskAnswer,
    TaskPlace, TaskPlan, TaskQuestion,
};
pub use plan_use::{
    AccountKind, AccountTold, AgentAbout, Fill, NEARLY, NO_WINDOW, NoPlan, OLD_PLAN, OLD_PLAN_NOTE,
    PLAN_NOTE, PLAN_WINDOWS, PlanUse, WindowNow, plan_of,
};
pub use plane::{
    AccountId, AccountInfo, PlaneAccount, PlaneCheck, PlaneId, PlaneInfo, PlaneKey, PlaneLack,
    PlanePerson, PlaneProject, PlaneSeat, PlaneState, SharedAccounts, SharedTasks,
};
pub use plane_rules::{PlanePart, plane_for_agents};
pub use points::{
    DONE_WHEN, MAX_TRIED, MIN_TRIED, MOST_POINTS, NOT_PART, TaskProof, TriedPoint, as_done_when,
    points,
};
pub use priority::{Estimate, Priority};
pub use proof::{Area, Knows, Opening, PeerAnswer, PeerAsked, PinMark, ProofProblem, ProofStep};
pub use proposal::{Judged, MAX_PROPOSALS, Proposal, ProposalAnswer};
pub use reach::{
    AWAY_FIX, CANNOT_TELL, CANNOT_TELL_FIX, IDLE_FIX, KEEP_ANDROID, KEEP_IOS, NO_PHONE,
    NO_PHONE_FIX, NearPhone, PageReach, PhoneState, PhoneSystem, Reach, ReachLine, ReachTone,
};
pub use record::{MONTH_MINUTES, PlaceWhy, Record, Span, Unready, WEEK_MINUTES};
pub use refused::Refused;
pub use reply::{Activity, AgentInfo, AgentStatus, FoundRoom, MachineInfo, Reply, Sent, Status};
pub use request::Request;
pub use roles::{
    CONTEXT_MARKS, EndedRequest, Holder, Holding, Leading, MAX_HANDOVER, OWN_PROMPT, Pass, PhoneId,
    Role, RoleEnd, RoleFacts, RoleRequest, Roles, START_KEY, SeenGone, Start,
};
pub use room::{
    AgentRef, AgentRoles, Author, Finisher, Lack, Language, MAX_DONE, MAX_PROJECTS, MAX_PURPOSE,
    MAX_RULES, ProjectInfo, ProjectRef, RoomPatch, RoomSettings, Work, WorkRole, Written, group_of,
};
pub use route::{HandedOn, MAX_PLACES, RouteAsk, RoutePlace, Routed};
pub use router::{
    HandOn, Handed, MAX_ROUTER_NOTE, Quick, ROUTER, RouteTarget, RouterInfo, RouterSet,
    RouterState, RouterStep,
};
pub use rules::{Needs, Rule};
pub use scope::{Scope, Secret};
pub use share::{
    Danger, GuestAct, GuestAgent, GuestAnswer, GuestAsk, GuestDone, GuestView, SHARE_MILLIS, Share,
    ShareAsk, ShareInfo, ShareLevel, ShareRefusal, ShareReply, ShareVerdict, SharedState,
    SharedView,
};
pub use signs::{
    Gone, LogLook, LookNote, MachineLook, ReachCell, ReachRow, Reached, Signs, SignsGap,
    SignsPoint, SignsTold, WhyGone,
};
pub use sounds::{
    ACTIVE_MILLIS, DAY_MINUTES, DIALOG_MILLIS, IN_FRONT_MILLIS, LastSound, NewsKind, PeerSounds,
    PeerSoundsReply, ProblemKind, QuietHours, Silence, SoundAsk, SoundCall, SoundChange, SoundKind,
    SoundMachine, SoundPlace, SoundRank, SoundReply, SoundSettings, SoundState, SoundWhy,
    USUAL_VOLUME, tomorrow,
};
pub use ssh::{
    PeerSsh, PeerSshReply, RUN_BYTES, RUN_SECONDS, RUN_WAIT_MILLIS, Ran, RunResult, SSH_SECONDS,
    SshAccess, SshAsk, SshInfo,
};
pub use ssh_problem::{SshProblem, server_steps};
pub use start::{
    AskedFor, MAX_FOLDERS, MAX_MODEL, NewAgent, StartAsk, StartFolder, StartFolders, StartInfo,
    StartList, StartPlace, StartReply, StartRun, StartStep, StartWish, StartedAgent, Starts,
    WishAnswer, start_terms,
};
pub use start_here::{ADD_CLAUDE, NEW_AGENT, StartLack};
pub use start_windows::{START_WINDOWS, StartWindows};
pub use storage::{FileLimits, Limits, Picture, Storage};
pub use stream::{KeyAct, Pressed, StreamOf};
pub use subagents::{
    EndedSubagent, MAX_SUBAGENT_TEXT, NamedSubagent, SUBAGENT_LINE, Subagent, SubagentAsk,
    SubagentEnd,
};
pub use talk::{RemovedTalk, Talk};
pub use task::{
    MAX_TASK_NOTE, MAX_TASK_TEXT, MAX_TASKS, MAX_TITLE, MIN_TITLE, NamedAct, REVIEW_ROUNDS,
    TASKS_PER_HOUR, TaskAct, TaskDraft, TaskEntry, TaskId, TaskPart, TaskState,
};
pub use task_shown::{COMMENTED, Mark, Task, TaskInfo, TaskList, TaskProgram, TaskStep, TaskWish};
pub use template::{
    MAX_TEMPLATE, MAX_TEMPLATES, Place, Template, TemplateFrom, TemplateInfo, Wishes,
};
pub use terminal::{
    TERMINAL_BYTES, TERMINAL_IDLE_SECONDS, TERMINAL_TYPED, TERMINAL_WAIT_MILLIS, TerminalAsk,
    TerminalReply, TerminalSaid,
};
pub use title::TitleAsk;
pub use transfer::{Device, Direction, Moving, Transfer, TransferAsk, TransferSet, Visit};
pub use trust::{PageAuthority, SignedFor, TrustFacts};
pub use turn::TurnEnd;
pub use typed::{MAX_OPEN_TYPED, MAX_TYPED_AN_HOUR, TYPED_MILLIS};
pub use updates::{
    MAX_RELEASE_NOTES, Release, UPDATE_CHECK_MILLIS, UPDATE_LATER_MILLIS, UpdateAnswer,
    UpdateNotice,
};
pub use used::{
    AgentSpent, AgentUsed, ContextUse, CostTold, MONEY_NOTE, NO_MONEY, Spending, Tokens, TurnUsed,
    USED_SOURCE, Used, UsedFacts, dollars, short,
};
pub use verdict::{Altered, AlteredRequest, Settled, Verdict};
pub use versions::{MachineVersion, Passage, Versions, is_same_version};
pub use warnings::{Warning, WarningKind, WarningLimits, degrees, hot_part};
pub use wire::{
    FACTS_PROTOCOL, FileAnswer, FileRequest, GUESTS_PROTOCOL, Greeting, HostMessage, JoinerMessage,
    OLDEST_PROTOCOL, Outdated, PROTOCOL, PeerAsk, PeerMessage, TASKS_PROTOCOL, WORK_PROTOCOL,
    WireEntry, WireError, WorkAnswer, WorkRefusal, decode, encode, signing_bytes,
};

pub use work::{
    Actor, At, BLOCK_BYTES, BlockAsk, BlockText, Cursor, PeerWork, PeerWorkReply, WORK_BYTES,
    WORK_ENTRIES, WORK_TEXT, WORK_WAIT_MILLIS, WorkAsk, WorkEntry, WorkKind, WorkPage, WorkState,
};

/// What `Request::SetFastSending` does, for every interface that offers it.
pub const FAST_SENDING: &str = "Files leave this machine much faster over Wi-Fi or mobile networks \
     that lose packets. It can slow down other traffic on the same connection, and the method is \
     not proven yet. Connections open again when you change it.";
