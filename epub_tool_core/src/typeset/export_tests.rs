use super::*;

#[test]
fn retries_reuse_unillustrated_pages_and_rebuild_image_references() {
    use crate::epub::MemberStorage;
    let book = Book {
        title: "测试".into(),
        chapters: vec![
            Chapter {
                title: "一".into(),
                text: "甲".into(),
                ..Default::default()
            },
            Chapter {
                title: "二".into(),
                text: "乙".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let options = TypesetOptions::default();
    let artwork = [Artwork {
        chapters: "2".into(),
        ..image("inline")
    }];
    let mut first = EpubWorkspace::empty(None);
    let mut retry = EpubWorkspace::empty(None);
    let fonts = fonts::Fonts::default();
    build(
        &mut first,
        &book,
        &options,
        &artwork,
        |_| Some(0),
        &fonts,
        None,
    )
    .unwrap();
    first.spool_resident_members().unwrap();
    build(
        &mut retry,
        &book,
        &options,
        &artwork,
        |_| Some(1),
        &fonts,
        Some(&first),
    )
    .unwrap();
    assert!(matches!(
        retry.member_storage_for_test("c1.xhtml"),
        Some(MemberStorage::Spool { .. })
    ));
    assert!(matches!(
        retry.member_storage_for_test("c2.xhtml"),
        Some(MemberStorage::Memory(_))
    ));
    assert_eq!(xml(&retry, "c1.xhtml"), xml(&first, "c1.xhtml"));
    assert!(xml(&retry, "c2.xhtml").contains("img0.png"));
    assert!(xml(&retry, "book.opf")
        .contains(r#"<itemref idref="c1.xhtml"/><itemref idref="c2.xhtml"/>"#));
}

#[test]
fn mixed_trial_copies_selected_images_without_reopening_sources() {
    use crate::epub::MemberStorage;
    let book = Book {
        title: "测试".into(),
        chapters: vec![Chapter {
            title: "章节".into(),
            text: "正文".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let options = TypesetOptions::default();
    let mut artwork = [image("cover"), image("inline")];
    let mut first = EpubWorkspace::empty(None);
    let fonts = fonts::Fonts::default();
    build(
        &mut first,
        &book,
        &options,
        &artwork,
        |_| Some(0),
        &fonts,
        None,
    )
    .unwrap();
    let mut mixed = EpubWorkspace::empty(None);
    artwork[0].path.clear();
    build(
        &mut mixed,
        &book,
        &options,
        &artwork,
        |i| (i == 1).then_some(2),
        &fonts,
        Some(&first),
    )
    .unwrap();
    assert!(matches!(
        mixed.member_storage_for_test("img0.png"),
        Some(MemberStorage::Spool { .. })
    ));
    assert_eq!(
        mixed.read_member("img0.png").unwrap(),
        first.read_member("img0.png").unwrap()
    );
    assert!(xml(&mixed, "book.opf")
        .contains(r#"href="img0.png" media-type="image/png" properties="cover-image""#));
    assert!(xml(&mixed, "book.opf").contains(r#"<meta name="cover" content="img0.png"/>"#));
    assert!(xml(&mixed, "cover.xhtml").contains("img0.png"));
}

#[test]
fn retries_stream_assets_and_spool_large_pages() {
    use crate::epub::MemberStorage;
    let mut ws = export(TypesetOptions::default(), &[image("header")]);
    let size = 3 * 1024 * 1024 + 17;
    ws.stage_asset("test.ttf".into(), &mut std::io::repeat(42), size)
        .unwrap();
    ws.insert_member("large.xhtml".into(), vec![0; size as usize])
        .unwrap();
    let mut retry = EpubWorkspace::empty(None);
    for name in ["img0.png", "large.xhtml", "test.ttf"] {
        assert!(matches!(
            ws.member_storage_for_test(name),
            Some(MemberStorage::Spool { .. })
        ));
        retry.copy_asset_from(&ws, name).unwrap();
        assert!(matches!(
            retry.member_storage_for_test(name),
            Some(MemberStorage::Spool { .. })
        ));
    }
    drop(ws);
    let data = retry.read_member("test.ttf").unwrap();
    assert_eq!(data.len() as u64, size);
    assert!(data.iter().all(|b| *b == 42));
}

fn export(o: TypesetOptions, artwork: &[Artwork]) -> EpubWorkspace {
    let mut ws = EpubWorkspace::empty(None);
    let book = Book {
        title: "甲 & 乙".into(),
        isbn: "1234567890".into(),
        chapters: (1..=6)
            .map(|i| Chapter {
                title: format!("章 <{i}>"),
                volume: if i <= 3 {
                    "卷 & 一".into()
                } else {
                    String::new()
                },
                text: "开头\n正文".into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    build(
        &mut ws,
        &book,
        &o,
        artwork,
        |_| Some(0),
        &fonts::Fonts::default(),
        None,
    )
    .unwrap();
    ws
}

fn image(role: &str) -> Artwork {
    Artwork {
        role: role.into(),
        path: concat!(env!("CARGO_MANIFEST_DIR"), "/assets/typeset-icons/书.png").into(),
        ..Default::default()
    }
}

fn xml(ws: &EpubWorkspace, name: &str) -> String {
    let text = String::from_utf8(ws.read_member(name).unwrap()).unwrap();
    roxmltree::Document::parse(text.strip_prefix(XHTML_PROLOG).unwrap_or(&text)).unwrap();
    text
}

#[test]
fn only_header_positions_affect_the_mask_and_rotation_reuses_it() {
    let make = |images: &[Artwork]| {
        export(
            TypesetOptions {
                edge: "晕染".into(),
                header_rotation: 1,
                ..Default::default()
            },
            images,
        )
    };
    let first = make(&[image("header"), image("header")]);
    let second = make(&[
        image("cover"),
        image("header"),
        image("inline"),
        image("header"),
    ]);
    let asset = |ws: &EpubWorkspace, i| ws.read_member(&format!("img{i}.png")).unwrap();
    assert_ne!(asset(&first, 0), asset(&first, 1));
    assert_eq!(asset(&first, 0), asset(&second, 1));
    assert_eq!(asset(&first, 1), asset(&second, 3));
    for (chapter, i) in [(1, 1), (2, 3), (3, 1)] {
        assert!(xml(&second, &format!("c{chapter}.xhtml"))
            .contains(&format!(r#"class="header" src="img{i}.png""#)));
    }
}

#[test]
fn default_omits_directory_pages_and_never_opens_unused_backgrounds() {
    let missing = Artwork {
        role: "toc".into(),
        path: "missing-background.png".into(),
        ..Default::default()
    };
    let ws = export(TypesetOptions::default(), std::slice::from_ref(&missing));
    assert!(!ws.contains_member("toc1.xhtml"));
    assert!(!xml(&ws, "book.opf").contains("img0"));
    assert!(xml(&ws, "nav.xhtml").contains(r#"<a href="c1.xhtml">卷 &amp; 一</a><ol>"#));
    assert!(xml(&ws, "toc.ncx").contains("c6.xhtml"));
    let enabled = export(
        TypesetOptions {
            toc_page_size: 2,
            toc_background_interval: 3,
            ..Default::default()
        },
        &[image("toc"), missing],
    );
    assert!(xml(&enabled, "toc3.xhtml").contains("img0.png"));
    assert!(!xml(&enabled, "book.opf").contains("img1"));
}

#[test]
fn navigation_is_complete_while_spine_toc_is_paginated() {
    let ws = export(
        TypesetOptions {
            toc_page_size: 2,
            toc_background_interval: 2,
            ..Default::default()
        },
        &[image("toc"), image("toc")],
    );
    let opf = xml(&ws, "book.opf");
    assert!(opf.contains(r#"<spine toc="toc.ncx">"#));
    assert!(opf.contains(r#"media-type="application/x-dtbncx+xml""#));
    assert!(!opf.contains(r#"idref="nav.xhtml""#));
    assert!(opf.contains(r#"idref="toc3.xhtml"/><itemref idref="c1.xhtml""#));
    let ncx = xml(&ws, "toc.ncx");
    let doc = roxmltree::Document::parse(&ncx).unwrap();
    assert!(ncx.contains("urn:isbn:1234567890"));
    let volume = doc
        .descendants()
        .find(|n| n.attribute("id") == Some("v1"))
        .unwrap();
    assert_eq!(
        volume
            .children()
            .filter(|n| n.has_tag_name("navPoint"))
            .count(),
        3
    );
    let nav = xml(&ws, "nav.xhtml");
    assert_eq!(nav.matches("<a ").count(), 7);
    let link = r#"<a href="c1.xhtml">卷 &amp; 一</a><ol>"#;
    assert!(nav.contains(link));
    for (i, bg) in ["img0.png", "img0.png", "img1.png"].iter().enumerate() {
        let page = xml(&ws, &format!("toc{}.xhtml", i + 1));
        assert!(page.contains(bg));
        assert_eq!(page.matches("<a ").count(), if i < 2 { 3 } else { 2 });
        assert_eq!(page.contains(link), i < 2);
        assert!(page.contains(&format!("c{}.xhtml", i * 2 + 1)));
    }
}

#[test]
fn placement_overrides_can_surround_one_chapter_and_paragraph() {
    let placed = |role: &str, placement: &str| Artwork {
        placement: placement.into(),
        ..image(role)
    };
    let ws = export(
        TypesetOptions::default(),
        &[
            placed("full", "after"),
            placed("full", "before"),
            placed("inline", "after"),
            placed("inline", "before"),
        ],
    );
    let opf = xml(&ws, "book.opf");
    assert!(opf.contains(r#"<itemref idref="plate1-0.xhtml"/><itemref idref="c1.xhtml"/><itemref idref="plate1-1.xhtml"/>"#));
    assert!(xml(&ws, "plate1-0.xhtml").contains("img1.png"));
    assert!(xml(&ws, "plate1-1.xhtml").contains("img0.png"));
    let page = xml(&ws, "c1.xhtml");
    let start = page.find("开头").unwrap();
    assert!(page.find("img3.png").unwrap() < start && page.find("img2.png").unwrap() > start);
}

#[test]
fn plates_rotate_on_eligible_chapters_and_inline_images_follow_position() {
    for after in [false, true] {
        let plate = Artwork {
            every: 2,
            ..image("full")
        };
        let ws = export(
            TypesetOptions {
                full_page_after: after,
                inline_before: !after,
                ..Default::default()
            },
            &[
                plate.clone(),
                plate,
                Artwork {
                    paragraph: 2,
                    ..image("inline")
                },
            ],
        );
        let opf = xml(&ws, "book.opf");
        assert!(!opf.contains("toc1.xhtml"));
        assert!(!opf.contains("plate1-") && !opf.contains("plate2-1"));
        for (n, bg) in [(2, "img0.png"), (4, "img1.png"), (6, "img0.png")] {
            let plate = format!("plate{n}-0.xhtml");
            assert!(xml(&ws, &plate).contains(bg));
            let chapter = format!("c{n}.xhtml");
            let pos = |file: &str| opf.find(&format!(r#"idref="{file}""#)).unwrap();
            assert_eq!(pos(&chapter) < pos(&plate), after);
            let html = xml(&ws, &chapter);
            assert_eq!(
                html.find("正文").unwrap() < html.find("img2.png").unwrap(),
                after
            );
        }
    }
}

#[test]
fn chapter_preview_matches_export_styles_and_rotating_artwork() {
    let plate = Artwork {
        every: 2,
        chapters: "1-8,2-4".into(),
        ..image("full")
    };
    let chapter = Chapter {
        title: "<第四章>".into(),
        text: "正文{{注:说明}}\n第二段".into(),
        ..Default::default()
    };
    let options = TypesetOptions {
        note_icon: "书".into(),
        drop_size: 3.,
        initial_raised: true,
        initial_indent: 1.5,
        css: "p{line-height:2}".into(),
        header_rotation: 1,
        edge: "云边".into(),
        ..Default::default()
    };
    let mut artwork = vec![
        Artwork {
            chapters: "1-3".into(),
            ..image("header")
        },
        image("header"),
        image("header"),
        plate.clone(),
        plate,
        Artwork {
            paragraph: 2,
            ..image("inline")
        },
        image("cover"),
    ];
    let book = Book {
        title: "测试".into(),
        languages: vec!["zh-Hant".into()],
        chapters: vec![chapter.clone(); 4],
        ..Default::default()
    };
    let mut ws = EpubWorkspace::empty(None);
    build(
        &mut ws,
        &book,
        &options,
        &artwork,
        |_| Some(0),
        &fonts::Fonts::default(),
        None,
    )
    .unwrap();

    // Preview must not read the cover or other chapters.
    artwork.last_mut().unwrap().path.clear();
    artwork[0].source_key = "1-00000000".into();
    for (role, chapters) in [("toc", ""), ("inline", "5")] {
        artwork.push(Artwork {
            role: role.into(),
            chapters: chapters.into(),
            source_key: "1-00000000".into(),
            ..Default::default()
        });
    }
    let preview = crate::preview_chapter(
        ChapterPreviewRequest {
            source_path: String::new(),
            index: 3,
            chapter,
            language: "zh-Hant".into(),
            options,
            artwork,
        },
        None,
    )
    .unwrap();
    assert_eq!(preview.language, "zh-Hant");
    assert_eq!(preview.css.as_bytes(), ws.read_member("book.css").unwrap());
    let content = |file| {
        let page = xml(&ws, file);
        page.split_once("<body>")
            .unwrap()
            .1
            .split_once("</body>")
            .unwrap()
            .0
            .to_owned()
    };
    assert_eq!(
        preview.html,
        content("plate4-0.xhtml") + &content("c4.xhtml")
    );
    let chapter = content("c4.xhtml");
    assert!(chapter.starts_with(r#"<img class="header""#));
    assert!(chapter.contains(r#"/><div class="chapter"><h1>&lt;第四章&gt;</h1>"#));
    assert!(chapter.ends_with("</div>"));
    assert!(content("plate4-0.xhtml").starts_with(r#"<div class="full">"#));
    assert!(preview.html.contains(r#"class="initial""#));
    assert!(preview.css.contains("p.opening{text-indent:1.5em}"));
    assert!(preview
        .css
        .contains(".initial{vertical-align:text-bottom;line-height:1}"));
    assert!(!preview.css.contains("p.opening:before"));
    assert!(!preview.css.contains("p.opening:after"));
    assert!(!preview.css.contains(".initial{float:"));
    let names: Vec<_> = preview
        .assets
        .iter()
        .map(|asset| asset.name.as_str())
        .collect();
    assert_eq!(names, ["img2.png", "img4.png", "img5.png", "note.png"]);
    assert_eq!(preview.omitted_assets, 0);
    for asset in preview.assets {
        assert_eq!(asset.data, ws.read_member(&asset.name).unwrap());
    }
}

#[test]
fn selection_prefers_the_matching_paragraph_then_falls_back_to_first_hit() {
    let book = Book {
        title: "定位".into(),
        chapters: vec![Chapter {
            title: "一".into(),
            text: "甲重复\n\n乙重复\n丙".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let anchored = |paragraph| Artwork {
        paragraph,
        anchor: "重复".into(),
        placement: "after".into(),
        ..image("inline")
    };
    let options = TypesetOptions::default();
    let artwork = [anchored(2), anchored(3), anchored(99)];
    let mut ws = EpubWorkspace::empty(None);
    build(
        &mut ws,
        &book,
        &options,
        &artwork,
        |_| Some(0),
        &fonts::Fonts::default(),
        None,
    )
    .unwrap();
    let page = xml(&ws, "c1.xhtml");
    let pos = |s: &str| page.find(s).unwrap();
    assert!(pos("甲重复") < pos("img1.png") && pos("img1.png") < pos("乙重复"));
    assert!(pos("甲重复") < pos("img2.png") && pos("img2.png") < pos("乙重复"));
    assert!(pos("乙重复") < pos("img0.png") && pos("img0.png") < pos("丙"));
    assert_eq!(page.matches("alt=\"插图\"").count(), 3);
}

#[test]
fn drop_cap_skips_dividers_and_note_only_paragraphs() {
    let mut ws = EpubWorkspace::empty(None);
    let book = Book {
        title: "题".into(),
        chapters: vec![Chapter {
            title: "序".into(),
            text: "-----\n{{注:说明}}\n— — —\n此開卷第一回也\n下文".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let options = TypesetOptions {
        drop_size: 3.,
        initial_indent: 2.,
        ..Default::default()
    };
    build(
        &mut ws,
        &book,
        &options,
        &[],
        |_| Some(0),
        &fonts::Fonts::default(),
        None,
    )
    .unwrap();
    let page = xml(&ws, "c1.xhtml");
    assert!(page.contains("-----") && page.contains("— — —"));
    assert!(page.contains(r##"href="#note1""##));
    assert!(page.contains(
        r#"<p class="opening"><span class="initial">此</span>開卷第一回也</p><p class="">下文</p>"#
    ));
    assert_eq!(page.matches("class=\"initial\"").count(), 1);
    let css = String::from_utf8(ws.read_member("book.css").unwrap()).unwrap();
    assert!(css.contains(".initial{float:left;line-height:1}"));
    assert!(css.contains(r#"p.opening:before{content:"";float:left;width:2em;height:1em}"#));
}

#[test]
fn short_opening_contains_drop_cap_without_clearing_left_artwork() {
    let ws = export(
        TypesetOptions {
            drop_size: 3.,
            ..Default::default()
        },
        &[Artwork {
            placement: "before".into(),
            align: "left".into(),
            paragraph: 1,
            ..image("inline")
        }],
    );
    let page = xml(&ws, "c1.xhtml");
    assert!(page.contains(
        r#"float:left"/></div><p class="opening"><span class="initial">开</span>头</p><p class="">正文</p>"#
    ));
    let css = String::from_utf8(ws.read_member("book.css").unwrap()).unwrap();
    assert!(css.contains("p.opening{display:flow-root;text-indent:0}"));
    assert!(!css.contains("clear:left"));
}
