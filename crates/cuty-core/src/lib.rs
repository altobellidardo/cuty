pub mod calc;
pub mod clipboard;
pub mod color;
pub mod config;
pub mod currency;
pub mod input;
pub mod instant;
pub mod notes;
pub mod quicklinks;
pub mod search;
pub mod symbols;
pub mod timer;
pub mod translate;

pub use config::{BackdropMode, Config, HomeMode, SizePreset, ThemePreset};
pub use notes::{Note, TextArea, resolve_note_query};
pub use quicklinks::{
    Quicklink, QuicklinkKind, default_name_for_target, expand_quicklink_url, format_aliases,
    link_subtitle, next_quicklink_id, normalize_target, normalize_url, parse_aliases,
    quicklink_home_url,
};
pub use search::{MatchResult, UsageStats, fuzzy_search, percent_encode, resolve_query};

/// Action executed when the user presses `Enter` on a launcher item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemAction {
    Launch(String),
    OpenUrl(String),
    CopyToClipboard(String),
    ToggleBluetooth,
    ToggleMute,
    PickScreenColor,
    ScanScreenQr,
    CaptureScreenshot,
    OpenSystemMonitor,
    OpenClipboard,
    OpenNotes,
    CreateQuickNote(String),
    OpenTimer,
    StartTimer {
        seconds: u64,
        label: Option<String>,
    },
    OpenStopwatch,
    CreateQuicklink,
    ManageQuicklinks,
    PromptQuicklinkQuery {
        id: String,
        name: String,
        template: String,
    },
    OpenSettings,
    OpenConfig,
    ReloadApps,
}

/// A searchable entry displayed in the launcher results list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub aliases: Vec<String>,
    pub action: ItemAction,
}

/// A resolved row ready to display in the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEntry {
    pub item: LauncherItem,
    pub matched_indices: Vec<usize>,
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::DollarRates;

    fn sample_items() -> Vec<LauncherItem> {
        vec![
            LauncherItem {
                id: "vscode".into(),
                title: "Visual Studio Code".into(),
                subtitle: "Application".into(),
                aliases: Vec::new(),
                action: ItemAction::Launch("vscode".into()),
            },
            LauncherItem {
                id: "terminal".into(),
                title: "Windows Terminal".into(),
                subtitle: "Application".into(),
                aliases: Vec::new(),
                action: ItemAction::Launch("terminal".into()),
            },
            LauncherItem {
                id: "calc".into(),
                title: "Calculator".into(),
                subtitle: "Application".into(),
                aliases: Vec::new(),
                action: ItemAction::Launch("calc".into()),
            },
            LauncherItem {
                id: "chrome".into(),
                title: "Google Chrome".into(),
                subtitle: "Application".into(),
                aliases: Vec::new(),
                action: ItemAction::Launch("chrome".into()),
            },
        ]
    }

    #[test]
    fn returns_all_items_when_query_is_empty() {
        let items = sample_items();
        let results = fuzzy_search(&items, "   ", &UsageStats::default());
        assert_eq!(results.len(), items.len());
    }

    #[test]
    fn frequently_used_items_rank_first_when_query_is_empty() {
        let items = sample_items();
        let mut usage = UsageStats::default();
        usage.record_launch("terminal");
        usage.record_launch("terminal");
        usage.record_launch("vscode");

        let results = fuzzy_search(&items, "", &usage);
        assert_eq!(results[0].item.id, "terminal");
        assert_eq!(results[1].item.id, "vscode");
    }

    #[test]
    fn usage_stats_roundtrip_tsv() {
        let mut usage = UsageStats::default();
        usage.record_launch("C:\\Apps\\Brave.lnk");
        usage.record_launch("C:\\Apps\\Brave.lnk");
        usage.record_launch("C:\\Apps\\Code.lnk");

        let parsed = UsageStats::from_tsv(&usage.to_tsv());
        assert_eq!(parsed, usage);
    }

    #[test]
    fn matches_initials_as_fuzzy_subsequence() {
        let items = sample_items();
        let results = fuzzy_search(&items, "vsc", &UsageStats::default());
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].item.id, "vscode");
        assert_eq!(results[0].matched_indices, vec![0, 2, 14]);
    }

    #[test]
    fn ranks_prefix_match_higher_than_loose_match() {
        let items = vec![
            LauncherItem {
                id: "loose".into(),
                title: "Cloud One Drive Editor".into(),
                subtitle: "Application".into(),
                aliases: Vec::new(),
                action: ItemAction::Launch("loose".into()),
            },
            LauncherItem {
                id: "prefix".into(),
                title: "Code".into(),
                subtitle: "Application".into(),
                aliases: Vec::new(),
                action: ItemAction::Launch("prefix".into()),
            },
        ];

        let results = fuzzy_search(&items, "code", &UsageStats::default());
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].item.id, "prefix");
    }

    #[test]
    fn returns_empty_when_nothing_matches() {
        let items = sample_items();
        let results = fuzzy_search(&items, "zzzzz", &UsageStats::default());
        assert!(results.is_empty());
    }

    #[test]
    fn handles_unicode_titles_safely() {
        let items = vec![LauncherItem {
            id: "config".into(),
            title: "Configuración".into(),
            subtitle: "System".into(),
            aliases: Vec::new(),
            action: ItemAction::Launch("config".into()),
        }];

        let empty = UsageStats::default();
        assert_eq!(fuzzy_search(&items, "cón", &empty).len(), 1);
        assert_eq!(fuzzy_search(&items, "ción", &empty).len(), 1);
        assert_eq!(fuzzy_search(&items, "cion", &empty).len(), 0);
    }

    #[test]
    fn matches_quicklinks_by_alias_without_leaking_indices() {
        let ql = Quicklink {
            id: "ql:1".into(),
            kind: QuicklinkKind::Folder,
            name: "Projects".into(),
            target: r"C:\Users\Dardo\Documents\projects".into(),
            aliases: vec!["repo".into(), "codigo".into()],
        };
        let items = vec![ql.to_launcher_item()];
        let empty = UsageStats::default();

        let by_alias = resolve_query(&items, "repo", &empty, None);
        assert_eq!(by_alias[0].item.id, "ql:1");
        assert!(by_alias[0].matched_indices.is_empty());

        let by_title = resolve_query(&items, "proj", &empty, None);
        assert_eq!(by_title[0].item.id, "ql:1");
        assert_eq!(by_title[0].matched_indices, vec![0, 1, 2, 3]);
    }

    #[test]
    fn resolves_dynamic_query_quicklinks_inline_and_standalone() {
        let ql = Quicklink {
            id: "ql:yt".into(),
            kind: QuicklinkKind::Link,
            name: "YouTube".into(),
            target: "https://www.youtube.com/results?search_query={query}".into(),
            aliases: vec!["yt".into()],
        };
        let items = vec![ql.to_launcher_item()];
        let empty = UsageStats::default();

        let inline = resolve_query(&items, "yt lofi hip hop", &empty, None);
        assert_eq!(inline[0].item.id, "ql:yt");
        assert_eq!(
            inline[0].item.action,
            ItemAction::OpenUrl(
                "https://www.youtube.com/results?search_query=lofi+hip+hop".into()
            )
        );

        let standalone = resolve_query(&items, "yt", &empty, None);
        assert_eq!(standalone[0].item.id, "ql:yt");
        assert!(matches!(
            standalone[0].item.action,
            ItemAction::PromptQuicklinkQuery { .. }
        ));
    }

    #[test]
    fn config_roundtrip_toml() {
        let cfg = Config {
            hotkey: "Ctrl+Space".to_owned(),
            launch_at_login: true,
            theme: ThemePreset::Nord,
            size: SizePreset::Large,
            backdrop: BackdropMode::Strong,
            home_mode: HomeMode::Zen,
            opacity_percent: 65,
            hidden_apps: vec!["calc".to_owned(), "notepad".to_owned()],
            quicklinks: vec![
                Quicklink {
                    id: "ql:1".to_owned(),
                    kind: QuicklinkKind::Folder,
                    name: "Projects".to_owned(),
                    target: "C:\\Users\\Dardo\\Documents\\projects".to_owned(),
                    aliases: vec!["proj".to_owned(), "dev".to_owned()],
                },
                Quicklink {
                    id: "ql:2".to_owned(),
                    kind: QuicklinkKind::Link,
                    name: "GitHub".to_owned(),
                    target: "https://github.com".to_owned(),
                    aliases: vec!["gh".to_owned()],
                },
            ],
        };
        let parsed = Config::from_toml(&cfg.to_toml());
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn config_migrates_legacy_folders_section() {
        let legacy = "\
hotkey = \"Alt+Space\"\n\
[folders]\n\
Projects = 'C:\\Users\\Dardo\\Documents\\projects'\n\
\"My Docs\" = 'C:\\Users\\Dardo\\Documents'\n";
        let parsed = Config::from_toml(legacy);
        assert_eq!(parsed.quicklinks.len(), 2);
        assert_eq!(parsed.quicklinks[0].kind, QuicklinkKind::Folder);
        assert_eq!(parsed.quicklinks[0].name, "Projects");
        assert_eq!(
            parsed.quicklinks[0].target,
            "C:\\Users\\Dardo\\Documents\\projects"
        );
        assert_eq!(parsed.quicklinks[1].name, "My Docs");
    }

    #[test]
    fn config_uses_defaults_on_invalid_or_empty_toml() {
        let parsed = Config::from_toml("# comment only\nunknown = 123\n");
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn resolves_symbols_commands_and_calculator_directly_without_slash() {
        let items = sample_items();
        let empty = UsageStats::default();

        let sym = resolve_query(&items, "ohm", &empty, None);
        assert_eq!(sym[0].item.action, ItemAction::CopyToClipboard("Ω".into()));

        let cmd = resolve_query(&items, "reload", &empty, None);
        assert_eq!(cmd[0].item.action, ItemAction::ReloadApps);

        let calc = resolve_query(&items, "25 * 4", &empty, None);
        assert_eq!(calc[0].item.title, "= 100");
        assert_eq!(
            calc[0].item.action,
            ItemAction::CopyToClipboard("100".into())
        );

        let rates = DollarRates {
            blue: currency::RatePair {
                compra: 1280.0,
                venta: 1300.0,
            },
            oficial: currency::RatePair {
                compra: 1100.0,
                venta: 1150.0,
            },
            cripto: currency::RatePair {
                compra: 1290.0,
                venta: 1315.0,
            },
            updated_at_epoch: 1,
        };
        let fx = resolve_query(&items, "100 usd", &empty, Some(&rates));
        assert_eq!(fx[0].item.title, "$ 115.000");

        let bt = resolve_query(&items, "bluetooth", &empty, None);
        assert_eq!(bt[0].item.action, ItemAction::ToggleBluetooth);
        let shot = resolve_query(&items, "shot", &empty, None);
        assert_eq!(shot[0].item.action, ItemAction::CaptureScreenshot);

        let mute = resolve_query(&items, "mute", &empty, None);
        assert_eq!(mute[0].item.action, ItemAction::ToggleMute);

        let web_fallback = resolve_query(&items, "rust ownership guide", &empty, None);
        assert_eq!(
            web_fallback[0].item.action,
            ItemAction::OpenUrl("https://www.google.com/search?q=rust+ownership+guide".into())
        );

        let explicit_web = resolve_query(&items, "g brave & rust", &empty, None);
        assert_eq!(
            explicit_web[0].item.action,
            ItemAction::OpenUrl("https://www.google.com/search?q=brave+%26+rust".into())
        );
    }

    #[test]
    fn percent_encodes_reserved_and_unicode_characters() {
        assert_eq!(percent_encode("a + b & c"), "a+%2B+b+%26+c");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
    }

    #[test]
    fn exact_alias_match_outranks_frequently_used_partial_match() {
        let items = vec![
            LauncherItem {
                id: "antigravity".into(),
                title: "Antigravity".into(),
                subtitle: "Application".into(),
                aliases: Vec::new(),
                action: ItemAction::Launch("antigravity".into()),
            },
            LauncherItem {
                id: "ql:yt".into(),
                title: "YouTube".into(),
                subtitle: "youtube.com".into(),
                aliases: vec!["yt".into(), "y".into()],
                action: ItemAction::OpenUrl("https://youtube.com".into()),
            },
        ];
        let mut usage = UsageStats::default();
        for _ in 0..20 {
            usage.record_launch("antigravity");
        }
        let results = fuzzy_search(&items, "y", &usage);
        assert_eq!(results[0].item.id, "ql:yt");
    }
}
