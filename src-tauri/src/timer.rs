use crate::config::Config;
use crate::hosts_manager;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::Manager;
use tauri_plugin_notification::NotificationExt;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimerSnapshot {
    pub phase: String, // "idle" | "focus" | "break" | "long_break" | "paused"
    pub seconds_remaining: u64,
    pub total_seconds: u64,
    pub focus_minutes: u64,
    pub break_minutes: u64,
    pub long_break_minutes: u64,
    pub cycles_completed_in_round: u64,
    pub cycles_for_long_break: u64,
    pub event_seq: u64,
    pub last_event: Option<String>, // "focus_completed" | "break_completed" | "voyage_failed"
}

#[derive(Debug, Clone, PartialEq)]
pub enum TickTransition {
    FocusCompleted {
        minutes: u64,
        next_is_long_break: bool,
    },
    BreakCompleted,
}

#[derive(Debug, Clone)]
struct TimerInner {
    phase: String,
    seconds_remaining: u64,
    total_seconds: u64,
    focus_minutes: u64,
    break_minutes: u64,
    long_break_minutes: u64,
    cycles_completed_in_round: u64,
    cycles_for_long_break: u64,
    event_seq: u64,
    last_event: Option<String>,
}

impl TimerInner {
    fn from_config(cfg: &Config) -> Self {
        let focus = cfg.tempo_foco_minutos.max(1);
        Self {
            phase: "idle".to_string(),
            seconds_remaining: focus * 60,
            total_seconds: focus * 60,
            focus_minutes: focus,
            break_minutes: cfg.tempo_pausa_minutos.max(1),
            long_break_minutes: cfg.tempo_pausa_longa_minutos.max(5),
            cycles_completed_in_round: 0,
            cycles_for_long_break: cfg.ciclos_para_pausa_longa.max(1),
            event_seq: 0,
            last_event: None,
        }
    }

    fn to_snapshot(&self) -> TimerSnapshot {
        TimerSnapshot {
            phase: self.phase.clone(),
            seconds_remaining: self.seconds_remaining,
            total_seconds: self.total_seconds,
            focus_minutes: self.focus_minutes,
            break_minutes: self.break_minutes,
            long_break_minutes: self.long_break_minutes,
            cycles_completed_in_round: self.cycles_completed_in_round,
            cycles_for_long_break: self.cycles_for_long_break,
            event_seq: self.event_seq,
            last_event: self.last_event.clone(),
        }
    }

    fn sync_config(&mut self, cfg: &Config) {
        self.break_minutes = cfg.tempo_pausa_minutos.max(1);
        self.long_break_minutes = cfg.tempo_pausa_longa_minutos.max(5);
        self.cycles_for_long_break = cfg.ciclos_para_pausa_longa.max(1);
        if self.phase == "idle" {
            self.focus_minutes = cfg.tempo_foco_minutos.max(1);
            self.seconds_remaining = self.focus_minutes * 60;
            self.total_seconds = self.seconds_remaining;
        }
    }

    fn start_or_resume(&mut self, cfg: &Config) -> TimerSnapshot {
        self.sync_config(cfg);
        if self.phase == "idle" || self.phase == "break" || self.phase == "long_break" {
            if self.phase == "long_break" {
                self.cycles_completed_in_round = 0;
            }
            self.focus_minutes = cfg.tempo_foco_minutos.max(1);
            self.seconds_remaining = self.focus_minutes * 60;
            self.total_seconds = self.seconds_remaining;
        } else if self.seconds_remaining == 0 {
            self.seconds_remaining = self.focus_minutes * 60;
            self.total_seconds = self.seconds_remaining;
        }
        self.phase = "focus".to_string();
        self.to_snapshot()
    }

    fn pause(&mut self) -> TimerSnapshot {
        if self.phase == "focus" {
            self.phase = "paused".to_string();
        }
        self.to_snapshot()
    }

    fn interrupt(&mut self, cfg: &Config) -> TimerSnapshot {
        self.focus_minutes = cfg.tempo_foco_minutos.max(1);
        self.phase = "idle".to_string();
        self.seconds_remaining = self.focus_minutes * 60;
        self.total_seconds = self.seconds_remaining;
        self.event_seq += 1;
        self.last_event = Some("voyage_failed".to_string());
        self.to_snapshot()
    }

    fn reset(&mut self, cfg: &Config) -> TimerSnapshot {
        if self.phase == "long_break" {
            self.cycles_completed_in_round = 0;
        }
        self.focus_minutes = cfg.tempo_foco_minutos.max(1);
        self.break_minutes = cfg.tempo_pausa_minutos.max(1);
        self.long_break_minutes = cfg.tempo_pausa_longa_minutos.max(5);
        self.phase = "idle".to_string();
        self.seconds_remaining = self.focus_minutes * 60;
        self.total_seconds = self.seconds_remaining;
        self.to_snapshot()
    }

    fn tick(&mut self, cfg: &Config) -> Option<TickTransition> {
        if self.phase != "focus" && self.phase != "break" && self.phase != "long_break" {
            return None;
        }

        if self.seconds_remaining > 1 {
            self.seconds_remaining -= 1;
            return None;
        }

        self.seconds_remaining = 0;

        if self.phase == "focus" {
            let completed_minutes = self.focus_minutes;
            self.cycles_completed_in_round += 1;
            let is_long_break = self.cycles_completed_in_round >= self.cycles_for_long_break;

            self.event_seq += 1;
            self.last_event = Some("focus_completed".to_string());

            if cfg.auto_iniciar_descanso {
                if is_long_break {
                    self.phase = "long_break".to_string();
                    self.seconds_remaining = self.long_break_minutes * 60;
                } else {
                    self.phase = "break".to_string();
                    self.seconds_remaining = self.break_minutes * 60;
                }
                self.total_seconds = self.seconds_remaining;
            } else {
                if is_long_break {
                    self.cycles_completed_in_round = 0;
                }
                self.phase = "idle".to_string();
                self.seconds_remaining = cfg.tempo_foco_minutos.max(1) * 60;
                self.total_seconds = self.seconds_remaining;
            }

            return Some(TickTransition::FocusCompleted {
                minutes: completed_minutes,
                next_is_long_break: is_long_break,
            });
        }

        // Fim de pausa curta ou pausa longa
        if self.phase == "long_break" {
            self.cycles_completed_in_round = 0;
        }
        self.phase = "idle".to_string();
        self.focus_minutes = cfg.tempo_foco_minutos.max(1);
        self.seconds_remaining = self.focus_minutes * 60;
        self.total_seconds = self.seconds_remaining;
        self.event_seq += 1;
        self.last_event = Some("break_completed".to_string());

        Some(TickTransition::BreakCompleted)
    }
}

#[derive(Clone)]
pub struct TimerState {
    inner: Arc<Mutex<TimerInner>>,
}

impl TimerState {
    pub fn new_from_config(cfg: &Config) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TimerInner::from_config(cfg))),
        }
    }

    pub fn snapshot(&self) -> TimerSnapshot {
        self.inner
            .lock()
            .map(|g| g.to_snapshot())
            .unwrap_or_else(|_| TimerSnapshot {
                phase: "idle".to_string(),
                seconds_remaining: 25 * 60,
                total_seconds: 25 * 60,
                focus_minutes: 25,
                break_minutes: 5,
                long_break_minutes: 15,
                cycles_completed_in_round: 0,
                cycles_for_long_break: 4,
                event_seq: 0,
                last_event: None,
            })
    }

    pub fn sync_idle_times(&self, cfg: &Config) {
        if let Ok(mut g) = self.inner.lock() {
            g.sync_config(cfg);
        }
    }

    pub fn start_or_resume(&self, cfg: &Config) -> TimerSnapshot {
        self.inner
            .lock()
            .map(|mut g| g.start_or_resume(cfg))
            .unwrap_or_else(|_| self.snapshot())
    }

    pub fn pause(&self) -> TimerSnapshot {
        self.inner
            .lock()
            .map(|mut g| g.pause())
            .unwrap_or_else(|_| self.snapshot())
    }

    pub fn interrupt(&self, cfg: &Config) -> TimerSnapshot {
        self.inner
            .lock()
            .map(|mut g| g.interrupt(cfg))
            .unwrap_or_else(|_| self.snapshot())
    }

    pub fn reset(&self, cfg: &Config) -> TimerSnapshot {
        self.inner
            .lock()
            .map(|mut g| g.reset(cfg))
            .unwrap_or_else(|_| self.snapshot())
    }

    pub fn tick(&self, cfg: &Config) -> (TimerSnapshot, Option<TickTransition>) {
        if let Ok(mut g) = self.inner.lock() {
            let transition = g.tick(cfg);
            (g.to_snapshot(), transition)
        } else {
            (self.snapshot(), None)
        }
    }
}

pub fn format_tray_tooltip(snapshot: &TimerSnapshot, lang: Option<&str>) -> String {
    let is_en = lang == Some("en");
    let mins = snapshot.seconds_remaining / 60;
    let secs = snapshot.seconds_remaining % 60;
    let clock = format!("{:02}:{:02}", mins, secs);

    match snapshot.phase.as_str() {
        "focus" => {
            if is_en {
                format!("Nostak • {} In Open Seas", clock)
            } else {
                format!("Nostak • {} Em Alto Mar", clock)
            }
        }
        "break" => {
            if is_en {
                format!("Nostak • {} Safe Harbor", clock)
            } else {
                format!("Nostak • {} Porto Seguro", clock)
            }
        }
        "long_break" => {
            if is_en {
                format!("Nostak • {} Long Break", clock)
            } else {
                format!("Nostak • {} Pausa Longa", clock)
            }
        }
        "paused" => {
            if is_en {
                format!("Nostak • {} Paused", clock)
            } else {
                format!("Nostak • {} Pausado", clock)
            }
        }
        _ => "Nostak".to_string(),
    }
}

pub fn update_tray_tooltip(app: &tauri::AppHandle, snapshot: &TimerSnapshot, lang: Option<&str>) {
    if let Some(tray) = app.tray_by_id("main-tray") {
        let tooltip = format_tray_tooltip(snapshot, lang);
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn start_ticker(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));

        let Some(timer_state) = app.try_state::<TimerState>() else {
            continue;
        };
        let Some(app_state) = app.try_state::<AppState>() else {
            continue;
        };

        let Ok(cfg) = app_state.get_config() else {
            continue;
        };

        let current = timer_state.snapshot();
        if current.phase != "focus" && current.phase != "break" && current.phase != "long_break" {
            continue;
        }

        let (updated, transition) = timer_state.tick(&cfg);
        let lang = cfg.idioma.as_deref();
        update_tray_tooltip(&app, &updated, lang);

        if let Some(event) = transition {
            let is_en = lang == Some("en");
            match event {
                TickTransition::FocusCompleted {
                    minutes,
                    next_is_long_break,
                } => {
                    let _ = hosts_manager::unblock_domains();
                    let _ = app_state.mutate(|c| {
                        c.registrar_sessao_concluida(minutes);
                    });

                    let (title, body) = if cfg.auto_iniciar_descanso {
                        if next_is_long_break {
                            if is_en {
                                (
                                    "Long Break — Safe Harbor",
                                    format!(
                                        "Great voyage! You completed {} min. Enjoy a {}-minute long break.",
                                        minutes, updated.long_break_minutes
                                    ),
                                )
                            } else {
                                (
                                    "Pausa Longa — Porto Seguro",
                                    format!(
                                        "Excelente travessia! Você concluiu {} min. Aproveite {} minutos de pausa longa.",
                                        minutes, updated.long_break_minutes
                                    ),
                                )
                            }
                        } else if is_en {
                            (
                                "Focus Completed — Safe Harbor",
                                format!(
                                    "You completed {} min of focus. Sites unblocked for your {}-minute break.",
                                    minutes, updated.break_minutes
                                ),
                            )
                        } else {
                            (
                                "Foco Concluído — Porto Seguro",
                                format!(
                                    "Você completou {} min de foco. Sites liberados para {} min de descanso.",
                                    minutes, updated.break_minutes
                                ),
                            )
                        }
                    } else if is_en {
                        (
                            "Voyage Completed",
                            format!(
                                "You completed {} min of deep focus. Sites have been unblocked.",
                                minutes
                            ),
                        )
                    } else {
                        (
                            "Viagem Concluída",
                            format!(
                                "Você concluiu {} min de foco profundo. Os sites foram liberados.",
                                minutes
                            ),
                        )
                    };

                    let _ = app.notification().builder().title(title).body(body).show();
                }
                TickTransition::BreakCompleted => {
                    let (title, body) = if is_en {
                        (
                            "Break Finished",
                            "Safe Harbor break has ended. Ready to set sail again.",
                        )
                    } else {
                        (
                            "Descanso Encerrado",
                            "O período em Porto Seguro terminou. Embarcação pronta para zarpar.",
                        )
                    };
                    let _ = app.notification().builder().title(title).body(body).show();
                    update_tray_tooltip(&app, &updated, lang);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config {
            tempo_foco_minutos: 1,
            tempo_pausa_minutos: 1,
            tempo_pausa_longa_minutos: 5,
            ciclos_para_pausa_longa: 4,
            auto_iniciar_descanso: true,
            ..Default::default()
        }
    }

    #[test]
    fn test_focus_to_short_break_and_idle() {
        let cfg = test_config();
        let mut inner = TimerInner::from_config(&cfg);
        inner.start_or_resume(&cfg);
        assert_eq!(inner.phase, "focus");
        inner.seconds_remaining = 1;

        let t = inner.tick(&cfg);
        assert_eq!(
            t,
            Some(TickTransition::FocusCompleted {
                minutes: 1,
                next_is_long_break: false
            })
        );
        assert_eq!(inner.phase, "break");
        assert_eq!(inner.cycles_completed_in_round, 1);

        inner.seconds_remaining = 1;
        let t2 = inner.tick(&cfg);
        assert_eq!(t2, Some(TickTransition::BreakCompleted));
        assert_eq!(inner.phase, "idle");
        assert_eq!(inner.cycles_completed_in_round, 1);
    }

    #[test]
    fn test_fourth_cycle_triggers_long_break_and_resets_round() {
        let cfg = test_config();
        let mut inner = TimerInner::from_config(&cfg);
        inner.cycles_completed_in_round = 3;
        inner.start_or_resume(&cfg);
        inner.seconds_remaining = 1;

        let t = inner.tick(&cfg);
        assert_eq!(
            t,
            Some(TickTransition::FocusCompleted {
                minutes: 1,
                next_is_long_break: true
            })
        );
        assert_eq!(inner.phase, "long_break");
        assert_eq!(inner.seconds_remaining, 5 * 60);

        inner.seconds_remaining = 1;
        assert_eq!(inner.tick(&cfg), Some(TickTransition::BreakCompleted));
        assert_eq!(inner.phase, "idle");
        assert_eq!(inner.cycles_completed_in_round, 0);
    }

    #[test]
    fn test_pause_resume_and_interrupt() {
        let cfg = test_config();
        let mut inner = TimerInner::from_config(&cfg);
        inner.start_or_resume(&cfg);
        inner.seconds_remaining = 37;

        let paused = inner.pause();
        assert_eq!(paused.phase, "paused");
        assert_eq!(paused.seconds_remaining, 37);

        let resumed = inner.start_or_resume(&cfg);
        assert_eq!(resumed.phase, "focus");
        assert_eq!(resumed.seconds_remaining, 37);

        let failed = inner.interrupt(&cfg);
        assert_eq!(failed.phase, "idle");
        assert_eq!(failed.last_event.as_deref(), Some("voyage_failed"));
        assert_eq!(failed.seconds_remaining, 60);
    }

    #[test]
    fn test_format_tray_tooltip_i18n() {
        let cfg = test_config();
        let mut inner = TimerInner::from_config(&cfg);
        inner.phase = "focus".to_string();
        inner.seconds_remaining = 125;

        assert_eq!(
            format_tray_tooltip(&inner.to_snapshot(), Some("pt")),
            "Nostak • 02:05 Em Alto Mar"
        );
        assert_eq!(
            format_tray_tooltip(&inner.to_snapshot(), Some("en")),
            "Nostak • 02:05 In Open Seas"
        );
    }
}
