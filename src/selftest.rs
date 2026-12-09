use crate::ui::{FrameInput, LauncherApp, NavTab};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
struct SelfTestReport {
    version: u32,
    steps: Vec<SelfTestStep>,
}

#[derive(Serialize)]
struct SelfTestStep {
    step: &'static str,
    passed: bool,
    detail: String,
}

pub struct SelfTestRunner {
    frame: u32,
    initial_selected_id: String,
    initial_focus_x: f32,
    moved_selection: bool,
    moved_focus_px: f32,
    visited_updates_tab: bool,
    triggered_update: bool,
    triggered_launch: bool,
    hud_all_present: bool,
    max_cards_drawn: usize,
}

impl SelfTestRunner {
    pub fn new(app: &LauncherApp) -> Self {
        Self {
            frame: 0,
            initial_selected_id: app.selected_id.clone(),
            initial_focus_x: 0.0,
            moved_selection: false,
            moved_focus_px: 0.0,
            visited_updates_tab: false,
            triggered_update: false,
            triggered_launch: false,
            hud_all_present: false,
            max_cards_drawn: 0,
        }
    }

    /// Generate scripted input for the current frame.
    pub fn next_input(&mut self) -> FrameInput {
        let mut inp = FrameInput::default();
        match self.frame {
            10 => inp.move_right = true, // StillBell -> SocialRejectsSMP
            22 => inp.move_right = true, // SocialRejectsSMP -> Tonebox (has update in demo mode!)
            34 => {
                inp.activate = true; // Start updating Tonebox (0.1.0 -> 0.1.1)
                self.triggered_update = true;
            }
            46 => inp.switch_tab = Some(NavTab::Updates),
            62 => inp.switch_tab = Some(NavTab::Library),
            74 => inp.move_left = true, // Back toward SocialRejectsSMP
            84 => inp.move_left = true, // Back to StillBell
            94 => {
                inp.activate = true; // Dry-run launch StillBell
                self.triggered_launch = true;
            }
            _ => {}
        }
        inp
    }

    /// Observe real launcher state after update & draw.
    pub fn observe(&mut self, app: &LauncherApp) {
        if self.frame == 5 {
            self.initial_focus_x = app.hud.focus_rect.0;
        }
        if app.selected_id != self.initial_selected_id {
            self.moved_selection = true;
        }
        let dx = (app.hud.focus_rect.0 - self.initial_focus_x).abs();
        if self.frame > 5 && dx > self.moved_focus_px {
            self.moved_focus_px = dx;
        }
        if app.active_tab == NavTab::Updates {
            self.visited_updates_tab = true;
        }
        if app.hud.sidebar_drawn
            && app.hud.topbar_drawn
            && app.hud.hero_drawn
            && app.hud.status_bar_drawn
            && app.hud.cards_drawn >= 3
        {
            self.hud_all_present = true;
        }
        if app.hud.cards_drawn > self.max_cards_drawn {
            self.max_cards_drawn = app.hud.cards_drawn;
        }
        self.frame += 1;
    }

    pub fn is_finished(&self) -> bool {
        self.frame >= 140
    }

    pub fn write_report(&self, app: &LauncherApp, out_path: &Path) -> Result<(), String> {
        let move_ok = self.moved_selection && self.moved_focus_px > 50.0 && self.visited_updates_tab;
        let act_ok = self.triggered_update
            && self.triggered_launch
            && app.total_updates_completed >= 1
            && app.total_launches >= 1;
        let hud_ok = self.hud_all_present && self.max_cards_drawn >= 3;

        let report = SelfTestReport {
            version: 1,
            steps: vec![
                SelfTestStep {
                    step: "move",
                    passed: move_ok,
                    detail: format!(
                        "navigated selection across StillBell and library cards (focus shifted {:.0} px) and switched to Updates tab",
                        self.moved_focus_px
                    ),
                },
                SelfTestStep {
                    step: "act",
                    passed: act_ok,
                    detail: format!(
                        "completed {} app update(s) and triggered {} direct launch action(s) with live status feedback",
                        app.total_updates_completed, app.total_launches
                    ),
                },
                SelfTestStep {
                    step: "hud",
                    passed: hud_ok,
                    detail: format!(
                        "sidebar with account badge, search topbar, StillBell hero card, {} library cards, and status bar rendered",
                        self.max_cards_drawn
                    ),
                },
            ],
        };

        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        std::fs::write(out_path, json).map_err(|e| e.to_string())
    }
}
