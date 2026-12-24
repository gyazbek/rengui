#![cfg_attr(windows, windows_subsystem = "windows")]

mod rename;

use eframe::egui::{
    self, Align, Button, Color32, FontId, Frame, Layout, RichText, ScrollArea, Sense, TextEdit,
    TextFormat, Ui, text::LayoutJob, vec2,
};
use rename::{Change, File, Folder, stem};
use std::{collections::HashSet, env, path::PathBuf};

const TEAL: Color32 = Color32::from_rgb(0, 108, 98);
const INK: Color32 = Color32::from_rgb(30, 45, 63);
const MUTED: Color32 = Color32::from_rgb(99, 113, 133);
const ERROR: Color32 = Color32::from_rgb(174, 48, 35);
const HIGHLIGHT: Color32 = Color32::from_rgb(255, 220, 142);
const ROW: f32 = 34.0;

fn main() -> eframe::Result {
    let path = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| ".".into());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1020.0, 660.0])
            .with_min_inner_size([760.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "RenGUI",
        options,
        Box::new(|cc| {
            configure(&cc.egui_ctx);
            let mut app = App::default();
            app.open(path);
            Ok(Box::new(app))
        }),
    )
}

fn configure(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::light());
    ctx.style_mut(|style| {
        style.visuals.panel_fill = Color32::from_rgb(244, 247, 250);
        style.visuals.selection.bg_fill = TEAL;
        style.visuals.selection.stroke.color = Color32::WHITE;
        style.spacing.button_padding = vec2(12.0, 7.0);
        style.spacing.item_spacing = vec2(10.0, 6.0);
        for font in style.text_styles.values_mut() {
            font.size += 1.0;
        }
    });
}

#[derive(Default)]
struct App {
    path: PathBuf,
    folder: Folder,
    find: String,
    replacement: String,
    drag_start: usize,
    undo: Vec<Change>,
    notice: Option<(Color32, String)>,
}

impl App {
    fn open(&mut self, path: PathBuf) {
        self.path = match std::path::absolute(&path) {
            Ok(path) => path,
            Err(e) => {
                self.notice = Some((ERROR, e.to_string()));
                return;
            }
        };
        self.folder = Folder::default();
        self.undo.clear();
        self.clear();
        self.refresh();
    }

    fn refresh(&mut self) {
        match Folder::read(&self.path) {
            Ok(mut folder) => {
                let excluded: HashSet<_> = self
                    .folder
                    .files
                    .iter()
                    .filter(|file| !file.checked)
                    .map(|file| &file.name)
                    .collect();
                for file in &mut folder.files {
                    file.checked = !excluded.contains(&file.name);
                }
                self.folder = folder;
            }
            Err(e) => {
                self.folder = Folder::default();
                self.notice = Some((ERROR, format!("Could not read folder: {e}")));
            }
        }
        if let Err(e) = self.folder.preview(&self.find, &self.replacement) {
            self.notice = Some((ERROR, e.to_string()));
        }
    }

    fn clear(&mut self) {
        self.find.clear();
        self.replacement.clear();
        self.notice = None;
    }

    fn update_preview(&mut self) {
        self.notice = self
            .folder
            .preview(&self.find, &self.replacement)
            .err()
            .map(|e| (ERROR, e.to_string()));
    }

    fn execute(&mut self, undoing: bool) {
        let mut batch = if undoing {
            std::mem::take(&mut self.undo)
        } else {
            self.folder.changes()
        };
        let result = rename::apply(&self.path, &mut batch);
        self.clear();
        let done = match result {
            Ok(()) => {
                let verb = if undoing { "Restored" } else { "Renamed" };
                self.notice = Some((TEAL, format!("{verb} {}", count_files(batch.len()))));
                batch.len()
            }
            Err((n, e)) => {
                self.notice = Some((ERROR, format!("Stopped after {n} of {}: {e}", batch.len())));
                n
            }
        };
        if undoing {
            self.undo = batch.into_iter().skip(done).collect();
        } else if done > 0 {
            self.undo = batch.into_iter().take(done).map(Change::reverse).collect();
        }
        self.refresh();
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("RenGUI").strong().size(24.0).color(TEAL));
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Open folder...").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_directory(&self.path)
                        .pick_folder()
                {
                    self.open(path);
                }
                if ui.button("Refresh").clicked() {
                    self.notice = None;
                    self.refresh();
                }
                ui.add(egui::Label::new(self.path.display().to_string()).truncate());
            });
        });
        ui.add_space(8.0);
        let mut changed = false;
        ui.columns(2, |cols| {
            cols[0].strong("Find");
            cols[0].horizontal(|ui| {
                let width = ui.available_width() - 92.0;
                changed |= ui
                    .add_sized(
                        [width, 32.0],
                        TextEdit::singleline(&mut self.find)
                            .font(FontId::monospace(15.0))
                            .char_limit(255)
                            .hint_text("Drag over a name or type here"),
                    )
                    .changed();
                if ui
                    .add_enabled(
                        !self.find.is_empty() && !self.find.ends_with('*'),
                        Button::new("To end *"),
                    )
                    .on_hover_text("Include everything up to the extension")
                    .clicked()
                {
                    self.find.push('*');
                    changed = true;
                }
            });
            cols[1].strong("Replace with");
            cols[1].horizontal(|ui| {
                let width = ui.available_width() - 76.0;
                changed |= ui
                    .add_sized(
                        [width, 32.0],
                        TextEdit::singleline(&mut self.replacement)
                            .font(FontId::monospace(15.0))
                            .char_limit(255)
                            .hint_text("Leave blank to remove"),
                    )
                    .changed();
                if ui.button("Clear").clicked() {
                    self.clear();
                    changed = true;
                }
            });
        });
        if changed {
            self.update_preview();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(" Highlighted ")
                    .background_color(HIGHLIGHT)
                    .color(INK),
            );
            ui.colored_label(MUTED, "text will change. Use * for variable text, like");
            ui.monospace(" by *");
            ui.colored_label(
                MUTED,
                "   Matching is case-sensitive. Extensions stay intact.",
            );
        });
        ui.add_space(5.0);
    }

    fn table(&mut self, ui: &mut Ui) {
        let files = &mut self.folder.files;
        if files.is_empty() {
            ui.centered_and_justified(|ui| ui.label("No files to show in this folder."));
            return;
        }
        let mut all = files.iter().all(|f| f.checked);
        let some = !all && files.iter().any(|f| f.checked);
        let mut changed = false;
        let mut selected = None;
        let width = ui.available_width() - 16.0;
        let glyph = ui.fonts(|fonts| fonts.glyph_width(&FontId::monospace(15.0), 'M'));
        let longest = files
            .iter()
            .map(|f| f.name.chars().count())
            .max()
            .unwrap_or(0);
        let left = (width * 0.5 - 40.0).max(glyph * longest as f32 + 16.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::horizontal()
            .auto_shrink(false)
            .drag_to_scroll(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(ROW);
                    if ui
                        .add(egui::Checkbox::without_text(&mut all).indeterminate(some))
                        .on_hover_text("Select all files")
                        .changed()
                    {
                        for file in files.iter_mut() {
                            file.checked = all;
                        }
                        changed = true;
                    }
                    ui.add_sized(
                        [left, ROW],
                        egui::Label::new(RichText::new("Current name").strong()).halign(Align::Min),
                    );
                    ui.strong("Preview");
                });
                ui.separator();
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .drag_to_scroll(false)
                    .show_rows(ui, ROW, files.len(), |ui, rows| {
                        for i in rows {
                            let file = &mut files[i];
                            ui.horizontal(|ui| {
                                ui.set_height(ROW);
                                if i % 2 == 1 {
                                    let rect = egui::Rect::from_min_size(
                                        ui.cursor().min,
                                        vec2(width.max(left + 240.0), ROW),
                                    );
                                    ui.painter().rect_filled(
                                        rect,
                                        2.0,
                                        Color32::from_rgb(245, 248, 250),
                                    );
                                }
                                changed |= ui
                                    .add(egui::Checkbox::without_text(&mut file.checked))
                                    .changed();
                                if let Some(text) = filename(ui, file, left, &mut self.drag_start) {
                                    selected = Some(text);
                                }
                                let (text, color) = if let Some(target) = &file.target {
                                    if let Some(issue) = file.issue {
                                        ui.colored_label(ERROR, issue);
                                        (target, ERROR)
                                    } else {
                                        (target, TEAL)
                                    }
                                } else {
                                    (&file.name, MUTED)
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(text).monospace().size(15.0).color(color),
                                    )
                                    .extend(),
                                );
                            });
                        }
                    });
            });
        if let Some(text) = selected
            && self.find != text
        {
            self.find = text;
            changed = true;
        }
        if changed {
            self.update_preview();
            ui.ctx().request_repaint();
        }
    }

    fn footer(&mut self, ui: &mut Ui) {
        let files = &self.folder.files;
        let total = files.len();
        let count = files.iter().filter(|f| f.target.is_some()).count();
        let issues = files.iter().filter(|f| f.issue.is_some()).count();
        if let Some((color, message)) = &self.notice {
            ui.add(egui::Label::new(RichText::new(message).color(*color)).truncate());
        }
        ui.horizontal(|ui| {
            ui.strong(count_files(total));
            ui.separator();
            if issues > 0 {
                ui.colored_label(
                    ERROR,
                    format!("Fix or uncheck {} with conflicts", count_files(issues)),
                );
            } else if self.find.is_empty() {
                ui.colored_label(MUTED, "Drag across a current name to begin.");
            } else {
                ui.colored_label(TEAL, format!("{} will change", count_files(count)));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let enabled = count > 0 && issues == 0;
                let rename = Button::new(
                    RichText::new(format!("Rename {}", count_files(count)))
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(TEAL)
                .min_size(vec2(148.0, 36.0));
                if ui.add_enabled(enabled, rename).clicked() {
                    self.execute(false);
                }
                if ui
                    .add_enabled(!self.undo.is_empty(), Button::new("Undo last rename"))
                    .clicked()
                {
                    self.execute(true);
                }
            });
        });
    }
}

fn count_files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

fn filename(ui: &mut Ui, file: &File, width: f32, drag_start: &mut usize) -> Option<String> {
    let base = stem(&file.name);
    let mut job = LayoutJob::default();
    let normal = TextFormat::simple(
        FontId::monospace(15.0),
        if file.checked { INK } else { MUTED },
    );
    let mut end = 0;
    for range in &file.matches {
        job.append(&base[end..range.start], 0.0, normal.clone());
        job.append(
            &base[range.clone()],
            0.0,
            TextFormat {
                background: HIGHLIGHT,
                ..normal.clone()
            },
        );
        end = range.end;
    }
    job.append(&base[end..], 0.0, normal.clone());
    job.append(
        &file.name[base.len()..],
        0.0,
        TextFormat {
            color: MUTED,
            ..normal
        },
    );
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::drag());
    let origin = rect.left_center() - vec2(0.0, galley.size().y / 2.0);
    ui.painter().galley(origin, galley.clone(), INK);
    let response = response.on_hover_cursor(egui::CursorIcon::Text);
    if !response.dragged() && !response.drag_stopped() {
        return None;
    }
    let index = |x: f32| {
        let cursor = galley.cursor_from_pos(vec2(x - origin.x, galley.size().y / 2.0));
        base.char_indices()
            .nth(cursor.ccursor.index)
            .map_or(base.len(), |(i, _)| i)
    };
    if response.drag_started() {
        *drag_start = index(ui.input(|i| i.pointer.press_origin())?.x);
    }
    let current = index(response.interact_pointer_pos()?.x);
    let range = current.min(*drag_start)..current.max(*drag_start);
    base.get(range).filter(|s| !s.is_empty()).map(str::to_owned)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.show(ctx);
    }
}

impl App {
    fn show(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("actions")
            .frame(Frame::new().fill(Color32::WHITE).inner_margin(14))
            .show(ctx, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(18),
            )
            .show(ctx, |ui| {
                self.controls(ui);
                Frame::new()
                    .fill(Color32::WHITE)
                    .corner_radius(8)
                    .inner_margin(10)
                    .show(ui, |ui| self.table(ui));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, RawInput, Rect, Shape, pos2};
    use std::fs;

    #[test]
    fn drag_to_preview_then_rename_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let names = [
            "sn\u{f8}w 1 - 32bit.4 recording.wav",
            "song 2 - 32bit.4 recording.wav",
        ];
        for name in names {
            fs::write(dir.path().join(name), name).unwrap();
        }
        let mut app = App::default();
        app.open(dir.path().to_owned());
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut frame = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(760., 420.))),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| app.show(ctx))
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    Shape::Text(t) => Some(t),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Default::default(),
        };
        let text = frame(vec![]);
        let row = text.iter().find(|t| t.galley.text() == names[0]).unwrap();
        let start = row.pos + vec2(row.galley.rows[0].x_offset(6), 7.);
        let end = row.pos + vec2(row.galley.size().x, 7.);
        frame(vec![Event::PointerMoved(start), button(start, true)]);
        frame(vec![Event::PointerMoved(end)]);
        let preview = frame(vec![button(end, false)]);
        assert!(preview.iter().any(|t| t.galley.text() == "song 2.wav"));
        let second = preview
            .iter()
            .find(|t| t.galley.text() == names[1])
            .unwrap();
        assert!(
            second
                .galley
                .job
                .sections
                .iter()
                .any(|s| s.format.background == HIGHLIGHT
                    && &names[1][s.byte_range.clone()] == " - 32bit.4 recording")
        );
        assert!(!dir.path().join("song 2.wav").exists());
        for label in ["Rename 2 files", "Undo last rename"] {
            let texts = frame(vec![]);
            let action = texts.iter().find(|t| t.galley.text() == label).unwrap();
            let pos = action.pos + action.galley.size() / 2.;
            frame(vec![Event::PointerMoved(pos), button(pos, true)]);
            frame(vec![button(pos, false)]);
            assert_eq!(
                dir.path().join("song 2.wav").exists(),
                label == "Rename 2 files"
            );
        }
        for name in names {
            assert_eq!(fs::read_to_string(dir.path().join(name)).unwrap(), name);
        }
    }
}
