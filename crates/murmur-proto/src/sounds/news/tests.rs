use super::{super::SoundChange, *};

#[test]
fn each_type_has_one_name_which_is_the_one_in_the_files() {
    for news in NewsKind::ALL {
        let written = serde_json::to_string(&news).unwrap();
        assert_eq!(written, format!("\"{news}\""));
        assert_eq!(NewsKind::from_name(news.as_str()), Some(news));
        assert!(news.has_popup() || news.has_sound(), "{news}");
    }
    let all: BTreeSet<_> = NewsKind::ALL.into_iter().collect();
    assert_eq!(all.len(), NewsKind::ALL.len());
    let grouped = SoundKind::ALL.into_iter().flat_map(NewsKind::of_group);
    assert_eq!(grouped.collect::<Vec<_>>(), NewsKind::ALL);
}

#[test]
fn a_type_has_its_own_sound_until_its_whole_group_is_set() {
    let mut settings = SoundSettings::default();
    let soft = NewsKind::DiskFull;
    settings.change(SoundChange::Type {
        news: NewsKind::TooHot,
        sound: None,
    });
    assert_eq!(settings.of_news(NewsKind::TooHot), None);
    assert_eq!(settings.of_news(soft), Some(Sound::Soft));
    settings.change(SoundChange::Kind {
        kind: SoundKind::Machines,
        sound: Some(Sound::Call),
    });
    assert_eq!(settings.of_news(NewsKind::TooHot), Some(Sound::Call));
    // As its group: nothing to keep.
    settings.change(SoundChange::Type {
        news: soft,
        sound: Some(Sound::Call),
    });
    assert!(settings.types.is_empty());
}

#[test]
fn popups_go_off_one_by_one_or_by_group() {
    let mut settings = SoundSettings::default();
    let (hot, full) = (NewsKind::TooHot, NewsKind::DiskFull);
    settings.change(SoundChange::Popup {
        news: hot,
        on: false,
    });
    assert!(!settings.pops_up(hot) && settings.pops_up(full));
    settings.change(SoundChange::Popups {
        kind: SoundKind::Machines,
        on: false,
    });
    assert!(!settings.pops_up(full) && settings.pops_up(NewsKind::Message));
    settings.change(SoundChange::Popups {
        kind: SoundKind::Machines,
        on: true,
    });
    assert!(settings.pops_up(hot) && settings.hidden.is_empty());
    assert!(!settings.pops_up(NewsKind::TurnEnded), "it has none");
}

#[test]
fn what_a_later_version_knows_is_left_out() {
    let said = r#"{"types":{"too_hot":null,"storm":"soft"},"hidden":["storm","sent"]}"#;
    let settings: SoundSettings = serde_json::from_str(said).unwrap();
    assert_eq!(settings.types.len(), 1);
    assert_eq!(settings.hidden, BTreeSet::from([NewsKind::Sent]));
}
