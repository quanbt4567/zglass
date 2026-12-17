use serde_json::json;
use zalo_rust::call::decode_polled_control_events;
use zalo_rust::chat::{
    build_group_text_send_request, build_outgoing_mentions, build_voice_async_upload_params,
    extract_async_upload_controls, extract_status_seen_and_self_clear_unreads,
    merge_previews_for_account, AsyncUploadDone, ChatMessage, OutgoingMention, Thread,
};
use zalo_rust::gui::{parse_inline_md_runs_for_message, InlineMdRun};
use zalo_rust::message_model::{DeliveryState, WireMessageRef};
use zalo_rust::store::{persist_threads, MessageStore};
use zalo_rust::unread::{extract_clear_unreads_with_default, ClearUnreadEvent};

#[test]
fn outgoing_mentions_compute_utf16_offsets_and_word_boundaries() {
    let candidates = vec![
        ("1001".to_string(), "An".to_string()),
        ("1002".to_string(), "Anh Minh".to_string()),
    ];
    let text = "😀 @Anh Minh và @An cùng @All xem nhé, email a@An.com";
    let mentions = build_outgoing_mentions(text, &candidates);
    assert_eq!(
        mentions,
        vec![
            OutgoingMention {
                pos: 3,
                uid: "1002".into(),
                len: 9,
                mention_type: 0,
            },
            OutgoingMention {
                pos: 16,
                uid: "1001".into(),
                len: 3,
                mention_type: 0,
            },
            OutgoingMention {
                pos: 25,
                uid: "-1".into(),
                len: 4,
                mention_type: 1,
            },
        ]
    );
}

#[test]
fn group_text_send_request_routes_to_mention_endpoint_when_mentions_present() {
    let mentions = vec![OutgoingMention {
        pos: 5,
        uid: "555001".into(),
        len: 4,
        mention_type: 0,
    }];
    let (path, body) =
        build_group_text_send_request("g998877", "Chào @Nam", &mentions, 12345, "imei-x");
    assert_eq!(path, "/api/group/mention");
    assert_eq!(body["grid"], "998877");
    assert_eq!(body["message"], "Chào @Nam");
    let info: serde_json::Value =
        serde_json::from_str(body["mentionInfo"].as_str().unwrap_or("")).expect("valid mentionInfo");
    assert_eq!(info[0]["uid"], "555001");
    assert_eq!(info[0]["pos"], 5);
    assert_eq!(info[0]["len"], 4);
    assert_eq!(info[0]["type"], 0);

    let (plain_path, plain_body) =
        build_group_text_send_request("g998877", "Chào nhóm", &[], 12346, "imei-x");
    assert_eq!(plain_path, "/api/group/sendmsg");
    assert!(plain_body.get("mentionInfo").is_none());
}

#[test]
fn empty_wire_mentions_array_still_highlights_mentions_via_fallback() {
    let mut msg = ChatMessage {
        id: "m-empty-mentions".into(),
        text: "Chào @Minh Quân nhé".into(),
        ..Default::default()
    };
    msg.wire_ref.fields.insert("mentions".into(), json!([]));
    let runs = parse_inline_md_runs_for_message(&msg, &msg.text, false);
    assert_eq!(
        runs,
        vec![
            InlineMdRun::Plain("Chào ".into()),
            InlineMdRun::Mention("@Minh Quân".into()),
            InlineMdRun::Plain(" nhé".into()),
        ]
    );
}

#[test]
fn status_seen_separates_self_read_from_peer_read_and_captures_msg_id() {
    let payload_522_self_only = json!({
        "groupSeens": [
            {
                "groupId": "g900123",
                "msgId": "8800112233",
                "seenUids": ["111222333"]
            }
        ]
    });
    let (peer_seen, self_clears) =
        extract_status_seen_and_self_clear_unreads(&payload_522_self_only, true, Some("111222333"));
    assert!(peer_seen.is_empty());
    assert_eq!(
        self_clears,
        vec![ClearUnreadEvent {
            thread_id: "900123".into(),
            is_group: true,
            last_msg_id: "8800112233".into(),
        }]
    );

    let payload_522_both = json!({
        "groupSeens": [
            {
                "groupId": "900123",
                "msgId": "8800112244",
                "seenUids": ["111222333", "444555666"]
            }
        ]
    });
    let (peer_seen_both, self_clears_both) =
        extract_status_seen_and_self_clear_unreads(&payload_522_both, true, Some("111222333"));
    assert_eq!(peer_seen_both.len(), 1);
    assert_eq!(peer_seen_both[0].thread_id, "900123");
    assert_eq!(peer_seen_both[0].uid, "444555666");
    assert_eq!(
        peer_seen_both[0].seen_msg_id.as_deref(),
        Some("8800112244")
    );
    assert_eq!(self_clears_both.len(), 1);

    let payload_502_peer = json!({
        "seens": [
            {
                "idTo": "777888999",
                "msgId": "990011",
                "realMsgId": "990012"
            }
        ]
    });
    let (peer_dm, self_dm) =
        extract_status_seen_and_self_clear_unreads(&payload_502_peer, false, Some("111222333"));
    assert!(self_dm.is_empty());
    assert_eq!(peer_dm.len(), 1);
    assert_eq!(peer_dm[0].thread_id, "777888999");
    assert_eq!(peer_dm[0].seen_msg_id.as_deref(), Some("990012"));
}

#[test]
fn clear_unreads_supports_group_bucket_controls_and_lp_control_batch() {
    let payload = json!({
        "groupClearUnreads": [
            { "groupId": "g556677", "lastMsgId": "555000111" }
        ],
        "controls": [
            {
                "content": {
                    "act_type": "clear_unread",
                    "data": "{\"idTo\":\"223344\",\"lastMsgId\":\"555000222\"}"
                }
            }
        ]
    });
    let extracted = extract_clear_unreads_with_default(&payload, false);
    assert_eq!(
        extracted,
        vec![
            ClearUnreadEvent {
                thread_id: "556677".into(),
                is_group: true,
                last_msg_id: "555000111".into(),
            },
            ClearUnreadEvent {
                thread_id: "223344".into(),
                is_group: false,
                last_msg_id: "555000222".into(),
            },
        ]
    );

    let batch = decode_polled_control_events(&payload, false, 1_797_000_000);
    assert_eq!(batch.clear_unreads.len(), 2);

    let mut threads = vec![Thread {
        id: "223344".into(),
        name: "Partner".into(),
        ..Default::default()
    }];
    merge_previews_for_account(
        &mut threads,
        &json!({
            "data": {
                "clearUnreads": [
                    { "idTo": "223344", "lastMsgId": "555000333" }
                ]
            }
        }),
        Some("111222333"),
    );
    assert_eq!(
        threads[0].unread.last_seen_id.as_deref(),
        Some("555000333")
    );
}

#[test]
fn sqlite_roundtrip_preserves_delivery_read_and_mentions() {
    let mut store = MessageStore::open(":memory:").expect("open in-memory store");
    let mut wire_ref = WireMessageRef::default();
    wire_ref.fields.insert(
        "mentions".into(),
        json!([{ "pos": 0, "uid": "444", "len": 4, "type": 0 }]),
    );
    let msg = ChatMessage {
        id: "9911223344".into(),
        client_message_id: "1797355999000".into(),
        sender: "Tôi".into(),
        text: "@Nam alo".into(),
        time: "12:00".into(),
        is_outgoing: true,
        ts: 1_797_355_999_000,
        delivery: DeliveryState::Read,
        wire_ref,
        ..Default::default()
    };
    let thread = Thread {
        id: "900123".into(),
        name: "Nhóm test".into(),
        is_group: true,
        messages: vec![msg],
        ..Default::default()
    };
    persist_threads(&mut store, &[thread]).expect("persist thread");

    let mut hydrated = Vec::new();
    store
        .hydrate_threads(&mut hydrated, 20)
        .expect("hydrate thread");
    assert_eq!(hydrated.len(), 1);
    assert_eq!(hydrated[0].messages.len(), 1);
    let loaded = &hydrated[0].messages[0];
    assert_eq!(loaded.delivery, DeliveryState::Read);
    assert_eq!(
        loaded.wire_ref.fields.get("mentions"),
        Some(&json!([{ "pos": 0, "uid": "444", "len": 4, "type": 0 }]))
    );
}

#[test]
fn voice_asyncfile_upload_params_and_voice_done_controls_match_contract() {
    let dm = build_voice_async_upload_params(
        "123456",
        false,
        1_797_355_001_000,
        "ctdozlite_voice_1.mp3",
        8192,
        "imei-voice",
    );
    assert_eq!(dm["toid"], "123456");
    assert_eq!(dm["fileName"], "ctdozlite_voice_1.mp3");
    assert_eq!(dm["totalSize"], 8192);
    assert_eq!(dm["totalChunk"], 1);
    assert_eq!(dm["chunkId"], 1);
    assert_eq!(dm["jxl"], 0);

    let grp = build_voice_async_upload_params(
        "987654",
        true,
        1_797_355_002_000,
        "ctdozlite_voice_2.aac",
        4096,
        "imei-voice",
    );
    assert_eq!(grp["grid"], "987654");
    assert!(grp.get("toid").is_none());

    let ctrl_payload = json!({
        "controls": [
            {
                "content": {
                    "act": "voice_done",
                    "data": "{\"file_id\":\"556677\",\"aac\":\"https://cdn.zalo/v.aac\"}"
                }
            }
        ]
    });
    assert_eq!(
        extract_async_upload_controls(&ctrl_payload),
        vec![AsyncUploadDone {
            file_id: "556677".into(),
            primary_url: "https://cdn.zalo/v.aac".into(),
            aac_url: Some("https://cdn.zalo/v.aac".into()),
        }]
    );
}

#[test]
fn native_voice_decoder_decodes_mp3_without_ffmpeg() {
    let pcm_16k: Vec<f32> = (0..16_000)
        .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 16_000.0).sin() * 0.4)
        .collect();
    let mp3 = zalo_rust::audio::encode_mono_mp3_16k(&pcm_16k).expect("encode test mp3");
    let dir = tempfile::tempdir().expect("tempdir");
    let mp3_path = dir.path().join("sample_voice.mp3");
    std::fs::write(&mp3_path, &mp3).expect("write test mp3");

    let decoded = zalo_rust::audio::decode_audio_file_to_pcm(&mp3_path, 48_000)
        .expect("decode mp3 natively without ffmpeg");
    assert!(
        decoded.len() >= 40_000 && decoded.len() <= 56_000,
        "expected ~1s at 48kHz, got {} samples",
        decoded.len()
    );
    let peak = decoded
        .iter()
        .fold(0.0_f32, |acc, &v| acc.max(v.abs()));
    assert!(peak > 0.1, "decoded PCM should contain audible tone, peak={peak}");
}

#[test]
fn preferred_mic_matching_handles_trimmed_and_case_insensitive_usb_devices() {
    let devices = vec![
        "Microphone Array (Realtek(R) Audio)".to_string(),
        "Microphone (USBZH11S)".to_string(),
    ];
    assert_eq!(
        zalo_rust::audio::match_preferred_mic_index(&devices, "Microphone (USBZH11S)"),
        Some(1)
    );
    assert_eq!(
        zalo_rust::audio::match_preferred_mic_index(&devices, "  microphone (usbzh11s)  "),
        Some(1)
    );
    assert_eq!(
        zalo_rust::audio::match_preferred_mic_index(&devices, ""),
        None
    );
    assert_eq!(
        zalo_rust::audio::match_preferred_mic_index(&devices, "Unplugged USB Mic"),
        None
    );
}

#[test]
fn mic_gain_scaling_mutes_amplifies_and_soft_limits_safely() {
    assert_eq!(zalo_rust::audio::apply_mic_gain(0.5, 0), 0.0);
    assert!((zalo_rust::audio::apply_mic_gain(0.4, 100) - 0.4).abs() < 1e-6);
    assert!((zalo_rust::audio::apply_mic_gain(0.2, 400) - 0.8).abs() < 1e-6);
    let boosted = zalo_rust::audio::apply_mic_gain(0.8, 400);
    assert!(boosted > 0.85 && boosted <= 1.0, "soft limit should compress above knee: {boosted}");
    let neg_boosted = zalo_rust::audio::apply_mic_gain(-0.8, 600);
    assert!(neg_boosted < -0.85 && neg_boosted >= -1.0, "negative soft limit: {neg_boosted}");
}

#[test]
fn mic_downmix_preserves_single_channel_and_phase_inverted_usb_mics() {
    let single_ch_stereo = vec![0.2, 0.0, -0.2, 0.0, 0.3, 0.0];
    let mono = zalo_rust::audio::downmix_mic_interleaved(&single_ch_stereo, 2, 100);
    assert_eq!(mono.len(), 3);
    assert!((mono[0] - 0.2).abs() < 1e-5);
    assert!((mono[1] + 0.2).abs() < 1e-5);
    assert!((mono[2] - 0.3).abs() < 1e-5);

    let inverted_stereo = vec![0.25, -0.25, -0.25, 0.25];
    let mono_inv = zalo_rust::audio::downmix_mic_interleaved(&inverted_stereo, 2, 100);
    assert_eq!(mono_inv.len(), 2);
    assert!((mono_inv[0].abs() - 0.25).abs() < 1e-5);
}

#[test]
fn voice_normalization_and_db_meter_boost_quiet_usb_mic_signal() {
    assert_eq!(zalo_rust::audio::peak_to_meter_level(0.0), 0.0);
    let meter_m20db = zalo_rust::audio::peak_to_meter_level(0.1);
    assert!((meter_m20db - 0.6).abs() < 0.02, "expected ~0.60 at -20dBFS, got {meter_m20db}");
    assert_eq!(zalo_rust::audio::peak_to_meter_level(1.0), 1.0);

    let mut quiet: Vec<f32> = (0..1600)
        .map(|i| 0.03 + (i as f32 * 440.0 * std::f32::consts::TAU / 16_000.0).sin() * 0.04)
        .collect();
    zalo_rust::audio::normalize_voice_pcm(&mut quiet);
    let mean = quiet.iter().copied().sum::<f32>() / quiet.len() as f32;
    let peak = quiet.iter().fold(0.0_f32, |acc, &v| acc.max(v.abs()));
    assert!(mean.abs() < 0.01, "DC offset should be removed, mean={mean}");
    assert!(peak > 0.20 && peak <= 1.0, "quiet recording should be boosted cleanly, peak={peak}");

    let mut silence = vec![0.0_f32; 400];
    zalo_rust::audio::normalize_voice_pcm(&mut silence);
    assert!(silence.iter().all(|&s| s == 0.0));
}
