use serde_json::json;
use std::collections::HashSet;
use zalo_rust::chat::{
    is_clear_reaction, reaction_code_and_type, ChatMessage, CLEAR_REACTION_CODE,
    VANISH_EXPIRED_TEXT,
};
use zalo_rust::gui::{is_copy_to_composer_allowed, rect_covers_monitor_fullscreen};
use zalo_rust::reactions::{
    emoji_for_type, parse_reaction_events, parse_reactions, reaction_label_for, reaction_wire_for,
    ZALO_REACTIONS,
};
use zalo_rust::updater::select_platform_asset_score;

#[test]
fn zalo_reaction_catalog_has_unique_types_icons_and_roundtrips() {
    assert!(ZALO_REACTIONS.len() >= 54);
    let mut seen_types = HashSet::new();
    let mut seen_icons = HashSet::new();
    let mut seen_emojis = HashSet::new();
    for spec in ZALO_REACTIONS {
        assert!(
            seen_types.insert(spec.r_type),
            "duplicate r_type {}",
            spec.r_type
        );
        assert!(
            seen_icons.insert(spec.r_icon),
            "duplicate r_icon {}",
            spec.r_icon
        );
        assert!(
            seen_emojis.insert(spec.emoji),
            "duplicate emoji {}",
            spec.emoji
        );
        assert!(!spec.label.is_empty());
        assert_eq!(emoji_for_type(spec.r_type), spec.emoji);
        assert_eq!(reaction_wire_for(spec.emoji), Some((spec.r_icon, spec.r_type)));
        assert_eq!(reaction_wire_for(spec.r_icon), Some((spec.r_icon, spec.r_type)));
        assert_eq!(reaction_code_and_type(spec.emoji), (spec.r_icon, spec.r_type));
        assert_eq!(reaction_code_and_type(spec.r_icon), (spec.r_icon, spec.r_type));
        assert_eq!(reaction_label_for(spec.emoji), Some(spec.label));
    }
    assert!(is_clear_reaction(CLEAR_REACTION_CODE));
    assert_eq!(reaction_code_and_type(CLEAR_REACTION_CODE), ("", -1));
}

#[test]
fn extended_zalo_reactions_parse_from_snapshots_and_live_events() {
    let snapshot = json!({
        "reactions": {
            "user_a": { "99": 2, "120": 1 },
            "user_b": { "46": 1, "7": 3 }
        }
    });
    let summaries = parse_reactions(&snapshot);
    let find = |rt: i32| summaries.iter().find(|s| s.r_type == Some(rt));
    assert_eq!(find(99).map(|s| (s.emoji.as_str(), s.count)), Some(("🍺", 2)));
    assert_eq!(find(120).map(|s| (s.emoji.as_str(), s.count)), Some(("🌹", 1)));
    assert_eq!(find(46).map(|s| (s.emoji.as_str(), s.count)), Some(("👏", 1)));
    assert_eq!(find(7).map(|s| (s.emoji.as_str(), s.count)), Some(("😂", 3)));
    assert_eq!(find(99).unwrap().reactor_ids, vec!["user_a".to_string()]);

    let live = json!({
        "uidFrom": "424242",
        "idTo": "999999",
        "msgId": "777",
        "cliMsgId": "778",
        "ts": "1795000000000",
        "content": {
            "rType": 73,
            "rMsg": [{ "gMsgID": "1001", "cMsgID": "1002", "msgType": 1 }]
        }
    });
    let events = parse_reaction_events(&live);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].r_type, 73);
    assert_eq!(events[0].emoji, "🙏");
    assert_eq!(events[0].sender_id, "424242");
}

#[test]
fn copy_to_composer_allows_normal_text_and_blocks_tombstones() {
    let normal = ChatMessage {
        text: "Hẹn 8h tối nay nhé".to_string(),
        ..Default::default()
    };
    assert!(is_copy_to_composer_allowed(&normal));

    for blocked in [
        "",
        "   ",
        VANISH_EXPIRED_TEXT,
        "[Tin nhắn đã thu hồi]",
        "[Đã thu hồi] nội dung cũ",
    ] {
        let msg = ChatMessage {
            text: blocked.to_string(),
            ..Default::default()
        };
        assert!(
            !is_copy_to_composer_allowed(&msg),
            "expected CopyToComposer blocked for {blocked:?}"
        );
    }
}

#[test]
fn fullscreen_monitor_rect_detection_distinguishes_games_from_maximized_windows() {
    assert!(rect_covers_monitor_fullscreen(
        0, 0, 1920, 1080, 0, 0, 1920, 1080, false
    ));
    assert!(rect_covers_monitor_fullscreen(
        1920, 0, 3840, 1080, 1920, 0, 3840, 1080, false
    ));
    assert!(!rect_covers_monitor_fullscreen(
        0, 0, 1920, 1080, 0, 0, 1920, 1080, true
    ));
    assert!(!rect_covers_monitor_fullscreen(
        100, 100, 1380, 820, 0, 0, 1920, 1080, false
    ));
    assert!(!rect_covers_monitor_fullscreen(
        0, 0, 1920, 1040, 0, 0, 1920, 1080, false
    ));
    assert!(!rect_covers_monitor_fullscreen(
        0, 0, 0, 0, 0, 0, 0, 0, false
    ));
}

#[test]
fn macos_catalina_legacy_dmg_deprioritized_below_standard_intel_dmg() {
    let std_intel =
        select_platform_asset_score("zglass-0.3.16-macos-x86_64.dmg", "macos", "x86_64");
    let catalina = select_platform_asset_score(
        "zglass-0.3.16-macos-legacy-10.15-catalina-x86_64.dmg",
        "macos",
        "x86_64",
    );
    let universal = select_platform_asset_score("zglass-0.3.16-macos.dmg", "macos", "x86_64");
    assert!(std_intel > universal);
    assert!(universal > catalina);
    assert!(catalina > 0);
    assert_eq!(
        select_platform_asset_score(
            "zglass-0.3.16-macos-legacy-10.15-catalina-x86_64.dmg",
            "windows",
            "x86_64"
        ),
        0
    );
    assert_eq!(
        select_platform_asset_score(
            "zglass-0.3.16-macos-legacy-10.15-catalina-x86_64.dmg",
            "linux",
            "x86_64"
        ),
        0
    );
}
