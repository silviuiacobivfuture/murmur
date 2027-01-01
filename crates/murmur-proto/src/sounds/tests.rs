use super::*;

#[test]
fn quiet_hours_can_go_over_midnight() {
    let night = QuietHours::parse("22:00-07:30").unwrap();
    assert_eq!(night.to_string(), "22:00-07:30");
    for (minute, is_quiet) in [
        (1319, false),
        (1320, true),
        (0, true),
        (449, true),
        (450, false),
    ] {
        assert_eq!(night.cover(minute), is_quiet, "{minute}");
    }
    let noon = QuietHours::parse("12-13").unwrap();
    assert!(noon.cover(12 * 60) && !noon.cover(13 * 60) && !noon.cover(0));
    for wrong in [
        "",
        "22:00",
        "24:00-07:00",
        "22:60-07:00",
        "7-7",
        "+7-8",
        "a-b",
        "7:-8",
    ] {
        assert_eq!(QuietHours::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn what_a_later_version_added_costs_only_itself() {
    let said = r#"{"on":true,"chosen":{"needs":null,"weather":"thunder","done":"harp",
        "files":"soft"},"dance":1}"#;
    let settings: SoundSettings = serde_json::from_str(said).unwrap();
    assert_eq!(settings.of(SoundKind::Needs), None);
    assert_eq!(settings.of(SoundKind::Files), Some(Sound::Soft));
    assert_eq!(settings.of(SoundKind::Done), SoundKind::Done.usual());
}

#[test]
fn only_what_differs_from_the_usual_is_kept() {
    let mut settings = SoundSettings::default();
    let set = |kind, sound| SoundChange::Kind { kind, sound };
    settings.change(set(SoundKind::Needs, None));
    assert_eq!(settings.of(SoundKind::Needs), None);
    settings.change(set(SoundKind::Needs, Some(Sound::Call)));
    assert_eq!(settings, SoundSettings::default());
}

#[test]
fn each_kind_can_be_off_and_changes_no_other() {
    for kind in SoundKind::ALL {
        let mut settings = SoundSettings::default();
        settings.change(SoundChange::Kind { kind, sound: None });
        for other in SoundKind::ALL {
            let expected = other.usual().filter(|_| other != kind);
            assert_eq!(settings.of(other), expected, "{kind:?} {other:?}");
        }
    }
}

#[test]
fn off_comes_before_a_pause_and_that_before_the_night() {
    let mut settings = SoundSettings {
        quiet: QuietHours::parse("22-7"),
        paused_until: 100,
        ..SoundSettings::default()
    };
    assert_eq!(settings.silence(99, 0), Some(Silence::Paused));
    assert_eq!(settings.silence(100, 0), Some(Silence::QuietHours));
    assert_eq!(settings.silence(100, 720), None);
    settings.on = false;
    assert_eq!(settings.silence(99, 0), Some(Silence::Off));
}

#[test]
fn a_pause_until_tomorrow_lasts_over_the_night() {
    let hours = |hour: u16| tomorrow(0, hour * 60) / 3_600_000;
    assert_eq!([hours(9), hours(23), hours(1)], [23, 9, 7]);
    assert_eq!([hours(5), hours(7), hours(8)], [27, 25, 24]);
}
