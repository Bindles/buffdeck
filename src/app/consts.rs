pub const TOPBAR_H: f32 = 54.0;
pub const RAIL_W: f32 = 62.0;
pub const TABBAR_H: f32 = 48.0;
pub const OUTER_PAD: f32 = 14.0;
pub const INPUT_IDS: [&str; 84] = [
    "studio",
    "buildtitle",
    "buildfolder",
    "cwd",
    "codepath",
    "codecmd",
    "codewt",
    "search",
    "peer",
    "nudge",
    "machine",
    "profile0",
    "profile1",
    "profile2",
    "profile3",
    "port",
    "pairpc",
    "paircode",
    "msg",
    "queue",
    "fleetprompt",
    "fleetwake",
    "msgq",
    "msgwho",
    "msgreply",
    "msgnewto",
    "msgnewtext",
    "histnote",
    "histtag",
    "histexport",
    "tplname",
    "tpltext",
    "tplfill",
    "tplimport",
    "rulename",
    "ruletarget",
    "ruletext",
    "ruletime",
    "rulecool",
    "budgetdaily",
    "budgetacct",
    "budgetmonth",
    "resetconfirm",
    "termsearch",
    "backuppath",
    "newprojname",
    "newprojidea",
    "braintell",
    "chat",
    "promptsearch",
    "taskadd",
    "a2ato",
    "a2asubject",
    "a2atext",
    "a2areply",
    "wbsearch",
    "wbprompt",
    "wbflow",
    "slot0",
    "slot1",
    "slot2",
    "slot3",
    "slot4",
    "slot5",
    "slot6",
    "slot7",
    "mcpname",
    "mcpcmd",
    "codesearch",
    "codeedit",
    "codefile",
    "codepreview",
    "autolimpar",
    "autolimdaily",
    "autonomy-goal-name",
    "autonomy-goal-text",
    "pctask",
    "onedir",
    "oneidea",
    "onefind",
    "oneask",
    "onecompose",
    "avsend",
    "avneed",
];

/// Inputs that hold prompts or notes and are autosaved to drafts.json on every
/// change. A draft is cleared only after its action succeeds.
pub fn is_draft_input(id: &str) -> bool {
    matches!(
        id,
        "studio"
            | "wbprompt"
            | "buildtitle"
            | "buildfolder"
            | "chat"
            | "queue"
            | "msg"
            | "msgq"
            | "msgnewtext"
            | "fleetprompt"
            | "taskadd"
            | "a2asubject"
            | "a2atext"
            | "a2areply"
            | "newprojname"
            | "newprojidea"
            | "braintell"
            | "tpltext"
            | "pctask"
    )
}
