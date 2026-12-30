use super::*;
use egui::pos2;
use image::Rgba;

fn editor() -> Editor {
    Editor::new(
        RgbaImage::from_pixel(400, 300, Rgba([255, 255, 255, 255])),
        Vec::new(),
    )
}

fn draw_line(editor: &mut Editor) {
    editor.tool = Tool::Line;
    let start = pos2(10.0, 10.0);
    editor.gesture = Some(Gesture::Drawing(editor.new_mark(start).unwrap(), start));
    editor.continue_gesture(pos2(100.0, 100.0), false, 2.0);
    editor.end_gesture();
}

/// A folder of this test's own, gone again when the test ends.
fn temp_folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn dragging_with_a_drawing_tool_adds_one_undoable_mark() {
    let mut e = editor();
    draw_line(&mut e);
    assert_eq!(e.doc.state.annotations.len(), 1);
    assert_eq!(
        e.doc.state.annotations[0].shape,
        Shape::Line(pos2(10.0, 10.0), pos2(100.0, 100.0))
    );
    e.undo();
    assert!(e.doc.state.annotations.is_empty());
    e.redo();
    assert_eq!(e.doc.state.annotations.len(), 1);
}

#[test]
fn a_stray_click_with_a_shape_tool_adds_nothing() {
    let mut e = editor();
    e.tool = Tool::Rectangle;
    let start = pos2(50.0, 50.0);
    e.gesture = Some(Gesture::Drawing(e.new_mark(start).unwrap(), start));
    e.end_gesture();
    assert!(e.doc.state.annotations.is_empty());
    assert!(!e.doc.can_undo());
}

#[test]
fn shift_makes_squares_and_straight_lines() {
    let square = constrain(pos2(0.0, 0.0), pos2(30.0, -10.0), Tool::Rectangle);
    assert_eq!(square, pos2(30.0, -30.0));
    let line = constrain(pos2(0.0, 0.0), pos2(100.0, 4.0), Tool::Line);
    assert!(line.y.abs() < 0.01 && line.x > 99.0);
}

#[test]
fn the_eraser_removes_touched_marks_in_one_undo_step() {
    let mut e = editor();
    draw_line(&mut e);
    draw_line(&mut e);
    e.tool = Tool::Eraser;
    e.doc.checkpoint();
    e.gesture = Some(Gesture::Erasing);
    e.continue_gesture(pos2(50.0, 50.0), false, 3.0);
    e.continue_gesture(pos2(50.0, 50.0), false, 3.0);
    e.end_gesture();
    assert!(e.doc.state.annotations.is_empty());
    e.undo();
    assert_eq!(e.doc.state.annotations.len(), 2);
}

#[test]
fn moving_a_mark_is_undoable() {
    let mut e = editor();
    draw_line(&mut e);
    let original = e.doc.state.annotations[0].clone();
    e.tool = Tool::Select;
    e.selected = Some(0);
    e.doc.checkpoint();
    e.gesture = Some(Gesture::Moving {
        index: 0,
        start: pos2(50.0, 50.0),
        original: original.clone(),
    });
    e.continue_gesture(pos2(60.0, 70.0), false, 2.0);
    e.end_gesture();
    assert_eq!(
        e.doc.state.annotations[0].shape,
        Shape::Line(pos2(20.0, 30.0), pos2(110.0, 120.0))
    );
    e.undo();
    assert_eq!(e.doc.state.annotations[0], original);
}

#[test]
fn typed_words_become_one_undoable_mark_and_empty_ones_vanish() {
    let mut e = editor();
    e.begin_typing_new(pos2(30.0, 30.0), None);
    e.typing.as_mut().unwrap().text = "hello".into();
    e.finish_typing();
    assert!(matches!(
        &e.doc.state.annotations[0].shape,
        Shape::Text { text, .. } if text == "hello"
    ));
    e.undo();
    assert!(e.doc.state.annotations.is_empty());

    e.begin_typing_new(pos2(30.0, 30.0), None);
    e.typing.as_mut().unwrap().text = "   ".into();
    e.finish_typing();
    assert!(e.doc.state.annotations.is_empty());
}

#[test]
fn editing_words_can_be_cancelled_or_changed_or_emptied() {
    let mut e = editor();
    e.begin_typing_new(pos2(30.0, 30.0), None);
    e.typing.as_mut().unwrap().text = "first".into();
    e.finish_typing();
    let original = e.doc.state.annotations[0].clone();

    e.begin_typing_existing(0);
    assert!(e.doc.state.annotations.is_empty(), "hidden while typing");
    e.typing.as_mut().unwrap().text = "changed".into();
    e.cancel_typing();
    assert_eq!(e.doc.state.annotations[0], original);

    e.begin_typing_existing(0);
    e.typing.as_mut().unwrap().text = "second".into();
    e.finish_typing();
    assert!(matches!(
        &e.doc.state.annotations[0].shape,
        Shape::Text { text, .. } if text == "second"
    ));
    e.undo();
    assert_eq!(e.doc.state.annotations[0], original);

    e.begin_typing_existing(0);
    e.typing.as_mut().unwrap().text.clear();
    e.finish_typing();
    assert!(e.doc.state.annotations.is_empty());
    e.undo();
    assert_eq!(e.doc.state.annotations[0], original);
}

#[test]
fn words_being_typed_stay_on_one_line() {
    let mut e = Editor::new(
        RgbaImage::from_pixel(1200, 700, Rgba([255, 255, 255, 255])),
        Vec::new(),
    );
    let ctx = egui::Context::default();
    let frame = |e: &mut Editor| {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 1000.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            e.ui(&ui.ctx().clone(), ui);
        });
        output.textures_delta.clear();
    };
    frame(&mut e);
    // The box opens empty, then the words arrive while it is already on screen.
    e.begin_typing_new(pos2(40.0, 40.0), None);
    frame(&mut e);
    let words = "Best month of the year so far!";
    e.typing.as_mut().unwrap().text = words.into();
    for _ in 0..3 {
        frame(&mut e);
    }
    let typed = ctx
        .memory(|memory| memory.area_rect(egui::Id::unique("shotcraft-typing")))
        .unwrap();
    let needed = crate::render::measure_text(words, e.text_size, None).x * e.zoom;
    assert!(
        typed.width() >= needed,
        "the box is {} wide, the words need {needed}",
        typed.width()
    );
}

#[test]
fn a_note_grows_to_fit_its_words() {
    let mut e = editor();
    let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(120.0, 40.0));
    e.begin_typing_new(rect.min, Some(rect));
    e.typing.as_mut().unwrap().text = "several words that need a lot more room than this".into();
    e.finish_typing();
    assert!(e.doc.state.annotations[0].bounds().height() > 40.0);
}

#[test]
fn cropping_can_be_applied_changed_and_undone() {
    let mut e = editor();
    e.crop = Some(CropEdit {
        rect: Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 50.0)),
        grab: None,
        before: Tool::Pen,
    });
    e.tool = Tool::Crop;
    e.apply_crop();
    assert_eq!(e.tool, Tool::Pen);
    assert_eq!(e.doc.flatten().dimensions(), (100, 50));
    e.undo();
    assert_eq!(e.doc.flatten().dimensions(), (400, 300));
}

#[test]
fn a_crop_covering_everything_means_no_crop() {
    let mut e = editor();
    e.crop = Some(CropEdit {
        rect: e.doc.full_rect(),
        grab: None,
        before: Tool::Pen,
    });
    e.apply_crop();
    assert_eq!(e.doc.state.crop, None);
    assert!(!e.doc.can_undo());
}

#[test]
fn a_vanishingly_small_crop_is_ignored() {
    let mut e = editor();
    e.crop = Some(CropEdit {
        rect: Rect::from_min_size(pos2(10.0, 10.0), vec2(2.0, 2.0)),
        grab: None,
        before: Tool::Pen,
    });
    e.apply_crop();
    assert_eq!(e.doc.state.crop, None);
}

#[test]
fn saving_writes_the_finished_picture_and_notes_and_clears_the_unsaved_mark() {
    let folder = temp_folder();
    let mut e = editor();
    draw_line(&mut e);
    e.doc.state.crop = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 120.0)));
    e.notes = "ask about this".into();
    assert!(e.modified());
    let path = folder.path().join("shot.png");
    e.save_to(path.clone());
    assert!(!e.modified(), "status: {}", e.status);

    let saved = image::open(&path).unwrap().to_rgba8();
    assert_eq!(saved.dimensions(), (120, 120));
    assert_eq!(
        saved.get_pixel(50, 50).0,
        [0xe0, 0x1b, 0x24, 0xff],
        "the line is burned in"
    );
    assert_eq!(
        std::fs::read_to_string(folder.path().join("shot.notes.txt")).unwrap(),
        "ask about this"
    );

    let reopened = Editor::open(&path).unwrap();
    assert_eq!(reopened.notes, "ask about this");
    assert!(!reopened.modified());
}

#[test]
fn saving_as_jpeg_works_despite_the_transparency_channel() {
    let folder = temp_folder();
    let mut e = editor();
    let path = folder.path().join("shot.jpg");
    e.save_to(path.clone());
    assert!(!e.modified(), "status: {}", e.status);
    assert_eq!(image::open(&path).unwrap().width(), 400);
}

#[test]
fn saving_without_notes_leaves_other_files_alone() {
    let folder = temp_folder();
    let unrelated = folder.path().join("shot.notes.txt");
    std::fs::write(&unrelated, "someone else's").unwrap();
    let mut e = editor();
    e.save_to(folder.path().join("shot.png"));
    assert_eq!(
        std::fs::read_to_string(&unrelated).unwrap(),
        "someone else's"
    );
}

#[test]
fn removing_all_notes_removes_their_file_on_the_next_save() {
    let folder = temp_folder();
    let path = folder.path().join("shot.png");
    let mut e = editor();
    e.notes = "temporary".into();
    e.save_to(path.clone());
    assert!(folder.path().join("shot.notes.txt").exists());
    e.notes.clear();
    e.save_to(path.clone());
    assert!(!folder.path().join("shot.notes.txt").exists());
}

#[test]
fn saving_somewhere_impossible_reports_it_and_stays_unsaved() {
    let folder = temp_folder();
    let blocker = folder.path().join("file");
    std::fs::write(&blocker, "x").unwrap();
    let mut e = editor();
    e.save_to(blocker.join("shot.png"));
    assert!(e.modified());
    assert!(e.status.starts_with("Could not save"));
}

#[test]
fn a_new_screenshot_counts_as_unsaved_and_an_opened_file_does_not() {
    assert!(editor().modified());
    let folder = temp_folder();
    let path = folder.path().join("picture.png");
    RgbaImage::from_pixel(5, 5, Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    assert!(!Editor::open(&path).unwrap().modified());
    assert!(Editor::open(&folder.path().join("missing.png")).is_err());
}

#[test]
fn view_conversions_are_inverse_even_when_cropped_and_zoomed() {
    let mut e = editor();
    e.doc.state.crop = Some(Rect::from_min_size(pos2(50.0, 40.0), vec2(100.0, 80.0)));
    e.zoom = 2.5;
    e.pan = vec2(13.0, -7.0);
    let canvas = Rect::from_min_size(pos2(5.0, 60.0), vec2(800.0, 600.0));
    let p = pos2(77.0, 91.0);
    let back = e.to_image(canvas, e.to_screen(canvas, p));
    assert!(back.distance(p) < 0.001);
}

#[test]
fn notes_files_sit_beside_their_picture() {
    assert_eq!(
        notes_path(Path::new("/a/Screenshot 1.png")),
        PathBuf::from("/a/Screenshot 1.notes.txt")
    );
}

#[test]
fn colour_changes_reach_the_selected_mark_as_one_undo_step() {
    let mut e = editor();
    draw_line(&mut e);
    e.tool = Tool::Select;
    e.selected = Some(0);
    e.pick_color(Color32::BLUE);
    assert_eq!(e.doc.state.annotations[0].color, Color32::BLUE);
    e.undo();
    assert_ne!(e.doc.state.annotations[0].color, Color32::BLUE);
}

#[test]
fn the_highlighter_keeps_its_own_colour() {
    let mut e = editor();
    e.tool = Tool::Highlighter;
    assert_eq!(e.current_color(), HIGHLIGHT_YELLOW);
    e.pick_color(Color32::GREEN);
    e.tool = Tool::Pen;
    assert_eq!(e.current_color(), PALETTE[0]);
}
