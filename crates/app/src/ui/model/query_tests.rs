use super::*;
fn chart(root:&str,pack:&str,song:&str,id:&str,msd:f32)->ChartEntry{
    ChartEntry{root:root.into(),pack:pack.into(),song:song.into(),simfile:PathBuf::from(root).join(pack).join(song).join("test.sm"),chart_index:0,chart_id:id.into(),title:song.into(),subtitle:String::new(),artist:"Example Artist".into(),description:String::new(),credit:"Charter".into(),difficulty:"Hard".into(),meter:"8".into(),music:None,banner:None,background:None,preview_start:None,preview_length:None,bpm_min:Some(120.0),bpm_max:Some(120.0),note_count:100,duration_us:60_000_000,msd:Some(quatrill_content::difficulty::MsdTable{rates:[[msd;8];14]}),root_available:true}
}
#[test]fn group_filter_and_scope(){let c=vec![chart("/a","Pack","Morning Light","a",8.0),chart("/a","Pack","Morning Light","b",12.0),chart("/b","Pack","Morning Light","c",9.0),chart("/a","Other","Night","d",7.0)];let h=haystacks(&c);let mut f=Filter::default();let mut p=Preferences::default();assert_eq!(query(&c,&h,&f,&p).len(),3);f.text="mrng charter".into();f.limit=true;f.min=7.5;f.max=10.0;let r=query(&c,&h,&f,&p);assert_eq!(r.len(),2);assert_eq!(r.iter().map(|r|r.charts.len()).sum::<usize>(),2);p.root=Some("/a".into());p.pack="Pack".into();assert_eq!(query(&c,&h,&f,&p).len(),2);p.scope="favorites".into();assert!(query(&c,&h,&f,&p).is_empty());p.favorites.insert("a".into());assert_eq!(query(&c,&h,&f,&p).len(),1);}
#[test]fn cross_pack_search_preserves_browse_scope_and_song_identity(){
    let c=vec![chart("/a","Pack A","Morning Light","a",8.0),chart("/a","Pack B","Morning Light","b",9.0),chart("/b","Pack A","Morning Light","c",10.0),chart("/a","Pack A","Night","d",6.0)];
    let h=haystacks(&c);let mut f=Filter::default();let p=Preferences{pack:"Pack A".into(),root:Some("/a".into()),..Default::default()};
    let original=query(&c,&h,&f,&p).into_iter().map(|r|r.key).collect::<Vec<_>>();
    assert_eq!(original.len(),2);assert_eq!(browse_label(&p),"Pack A");
    // Keep a fuzzy omission in each token, but require an o: the Night
    // control haystack has no o. Shorter tokens can match across metadata.
    f.text="mornng lght".into();assert_eq!(SearchScope::of(&f,&p),Some(SearchScope::AllPacks));
    let rows=query(&c,&h,&f,&p);assert_eq!(rows.len(),3);
    for entry in &c[..3]{assert!(rows.iter().any(|r|r.key==SongKey::of(entry)));}
    assert_eq!(p.pack,"Pack A");assert_eq!(p.root.as_deref(),Some(Path::new("/a")));
    f.text="zzzzzzzz".into();assert!(query(&c,&h,&f,&p).is_empty());
    for text in ["", "  \t "]{f.text=text.into();assert_eq!(SearchScope::of(&f,&p),None);assert_eq!(query(&c,&h,&f,&p).into_iter().map(|r|r.key).collect::<Vec<_>>(),original);}
}
#[test]fn collection_search_stays_within_membership_across_roots(){
    let c=vec![chart("/a","A","Light","a",8.0),chart("/b","B","Light","b",9.0),chart("/b","B","Light","c",10.0)];let h=haystacks(&c);
    let f=Filter{text:"light".into(),sort:Sort::Recent,..Default::default()};
    let mut p=Preferences{scope:"favorites".into(),favorites:BTreeSet::from(["a".into(),"c".into()]),recent:vec!["b".into(),"a".into()],..Default::default()};
    assert_eq!(SearchScope::of(&f,&p),Some(SearchScope::Favorites));assert_eq!(browse_label(&p),"Favorites");
    let indices=|p:&Preferences|query(&c,&h,&f,p).into_iter().flat_map(|r|r.charts).collect::<Vec<_>>();
    assert_eq!(indices(&p),vec![0,2]);
    p.scope="recent".into();assert_eq!(SearchScope::of(&f,&p),Some(SearchScope::Recent));assert_eq!(browse_label(&p),"Recently played");assert_eq!(indices(&p),vec![1,0]);
    p.recent.clear();assert!(indices(&p).is_empty());
}
#[test]fn cross_pack_search_keeps_msd_and_sort_filters(){
    let mut c=vec![chart("/a","A","Light Z","a",8.0),chart("/b","B","Light A","b",9.0),chart("/b","B","Light B","c",12.0)];
    // The first chart passes at 1.0x but exceeds the range at 1.2x.
    c[0].msd.as_mut().unwrap().rates[4..].fill([20.0;8]);
    let h=haystacks(&c);let p=Preferences{pack:"A".into(),root:Some("/a".into()),..Default::default()};
    let mut f=Filter{text:"light".into(),limit:true,min:7.0,max:10.0,rate:1.2,sort:Sort::Title};
    assert_eq!(query(&c,&h,&f,&p)[0].charts,vec![1]);assert_eq!(query(&c,&h,&f,&p).len(),1);
    f.rate=1.0;assert_eq!(query(&c,&h,&f,&p).len(),2);f.rate=1.2;
    f.limit=false;assert_eq!(query(&c,&h,&f,&p).into_iter().map(|r|r.charts[0]).collect::<Vec<_>>(),vec![1,2,0]);
    f.sort=Sort::Msd;assert_eq!(query(&c,&h,&f,&p).into_iter().map(|r|r.charts[0]).collect::<Vec<_>>(),vec![1,2,0]);
}
#[test]fn song_offset_preferences_are_isolated_and_resettable(){
    let mut prefs:Preferences=toml::from_str("[gameplay]\noffset_ms = -12.5").unwrap();
    assert_eq!(prefs.gameplay.offset_ms,-12.5);assert_eq!(prefs.gameplay.visual_offset_ms,0.0);
    assert_eq!(prefs.song_correction("song1:a"),0.0);
    prefs.set_song_correction("song1:a".into(),-35.4);
    prefs.set_song_correction("song1:b".into(),700.0);
    let raw=toml::to_string(&prefs).unwrap();
    let mut next:Preferences=toml::from_str(&raw).unwrap();
    assert_eq!(next.song_correction("song1:a"),-35.4);assert_eq!(next.song_correction("song1:b"),500.0);
    assert_eq!(next.song_correction("song1:c"),0.0);
    next.set_song_correction("song1:a".into(),0.0);assert!(!next.song_offsets.contains_key("song1:a"));
    next.set_song_correction("song1:b".into(),f64::NAN);assert!(next.song_offsets.is_empty());
}
#[test]fn calibration_apply_and_gameplay_reset_preserve_other_offsets(){
    use crate::calibration::Mode;
    let mut p=Preferences::default();
    p.gameplay.offset_ms=-12.5;p.gameplay.visual_offset_ms=6.0;
    p.gameplay.speed=800.0;
    p.set_song_correction("song1:a".into(),-35.4);
    let mut expected=p.gameplay.clone();expected.offset_ms=-18.2;
    p.gameplay.apply_calibration(Mode::Audio,-18.2);assert_eq!(p.gameplay,expected);
    expected.visual_offset_ms=25.3;
    p.gameplay.apply_calibration(Mode::Visual,25.3);assert_eq!(p.gameplay,expected);
    let saved=toml::to_string(&p).unwrap();
    let mut next:Preferences=toml::from_str(&saved).unwrap();
    assert_eq!(next.gameplay,expected);assert_eq!(next.song_correction("song1:a"),-35.4);
    next.gameplay.reset_gameplay();
    let mut defaults=super::super::gameplay::Options::default();defaults.offset_ms=-18.2;defaults.visual_offset_ms=25.3;
    assert_eq!(next.gameplay,defaults);assert_eq!(next.song_correction("song1:a"),-35.4);
}
#[test]fn preference_roundtrip(){let mut p=Preferences::default();p.theme="matcha".into();p.favorites.insert("q1:test".into());p.root=Some("/tmp/Songs".into());let raw=toml::to_string(&p).unwrap();let out:Preferences=toml::from_str(&raw).unwrap();assert_eq!(out.theme,p.theme);assert_eq!(out.favorites,p.favorites);assert_eq!(out.root,p.root);}

#[test]fn bottom_line_counts_the_filtered_rows_only(){
    let rows=[SongRow{key:SongKey("/a".into(),"pack".into(),"a".into()),charts:vec![1,4],score:0},SongRow{key:SongKey("/a".into(),"pack".into(),"b".into()),charts:vec![7],score:0}];
    assert_eq!(visible_counts(&rows),(2,3));assert_eq!(visible_counts(&rows[1..]),(1,1));assert_eq!(visible_counts(&[]),(0,0));
}
