//! Statistics page.

use std::collections::HashMap;

use downweave_core::util::{format_bytes, format_duration, format_speed, format_timestamp, now_unix};
use downweave_core::{Category, Status};
use egui::{Align, Layout, Margin, Ui, vec2};

use crate::app::DownweaveApp;
use crate::icons::Icon;
use crate::lang::RichText;
use crate::widgets::{self, part};

/// Equal adjacent calendar periods. Do not treat days before tracking began as zeroes.
#[derive(Debug, PartialEq)]
struct Volume {
    bytes: u64,
    active: usize,
    previous: Option<u64>,
}

fn volume(days: &[downweave_core::DayTotal], first_day: Option<i64>) -> Volume {
    let (prior, current) = days.split_at(days.len() / 2);
    let sum = |period: &[downweave_core::DayTotal]| period.iter().fold(0u64, |sum, d| sum.saturating_add(d.bytes));
    let previous = prior.first().filter(|day| first_day.is_some_and(|start| start <= day.day)).map(|_| sum(prior));
    Volume { bytes: sum(current), active: current.iter().filter(|d| d.bytes > 0).count(), previous }
}

impl DownweaveApp {
    pub fn stats_page(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let snapshot = self.snap.clone();
        let s = &snapshot.stats;
        let now = now_unix();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin { left: 20, right: 20, top: 12, bottom: 20 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
                ui.horizontal(|ui| {
                    widgets::page_title(ui, "Statistics", &p);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Stored only on this device, never sent anywhere")
                                .size(crate::theme::size::SM)
                                .color(p.text_dim),
                        );
                        widgets::icon(ui, Icon::Lock, 13.0, p.green);
                    });
                });
                let since = if s.first_seen > 0 {
                    format!("Counting since {}", &format_timestamp(s.first_seen)[..10])
                } else {
                    "Nothing downloaded yet".to_owned()
                };
                ui.label(RichText::new(since).size(crate::theme::size::SM).color(p.text_dim));
                ui.add_space(12.0);

                let success = s.success_rate();
                let stat = |label, value, sub| widgets::Stat { label, value, sub, alert: false, tip: "" };
                let figures = [
                    stat(
                        "Total downloaded",
                        format_bytes(s.total_bytes),
                        format!("{} this month", format_bytes(s.month_total(now))),
                    ),
                    stat("Today", format_bytes(s.today(now)), "since midnight".to_owned()),
                    stat(
                        "Completed",
                        s.completed.to_string(),
                        match success {
                            Some(r) => format!("{:.1}% succeed \u{00b7} {} failed", r * 100.0, s.failed),
                            None => format!("{} failed", s.failed),
                        },
                    ),
                    stat(
                        "Peak speed",
                        format_speed(s.peak_speed),
                        format!(
                            "average {} \u{00b7} {} active",
                            format_speed(s.average_speed()),
                            format_duration(s.active_secs as u64)
                        ),
                    ),
                ];
                widgets::stat_strip(ui, &figures, &p);
                ui.add_space(16.0);

                let wide = ui.available_width() > 900.0;
                let days_chart = |ui: &mut Ui| {
                    part(ui, &p, |ui| {
                        let key = egui::Id::unique("downweave-volume-period");
                        let mut count = ui
                            .data_mut(|d| d.get_persisted::<usize>(key))
                            .filter(|n| matches!(n, 7 | 30 | 90))
                            .unwrap_or(30);
                        ui.horizontal_wrapped(|ui| {
                            widgets::caption(ui, "Daily volume", &p);
                            if widgets::segmented(ui, &mut count, &[(7, "7 d"), (30, "30 d"), (90, "90 d")], &p)
                                .changed()
                            {
                                ui.data_mut(|d| d.insert_persisted(key, count));
                            }
                        });
                        let days = s.recent_days(2 * count, now);
                        let first = (s.first_seen > 0).then(|| downweave_core::util::day_index(s.first_seen));
                        let totals = volume(&days, first);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format_bytes(totals.bytes))
                                    .family(p.number_family(true))
                                    .size(15.0)
                                    .color(p.text),
                            );
                            ui.label(
                                RichText::new(format!("{} active days", totals.active)).size(12.0).color(p.text_dim),
                            );
                            if let Some(previous) = totals.previous {
                                ui.label(
                                    RichText::new(format!("Previous {count} days \u{00b7} {}", format_bytes(previous)))
                                        .size(12.0)
                                        .color(p.text_dim),
                                );
                            }
                        });
                        widgets::day_bars(ui, &days[count..], &p, 134.0);
                        ui.label(
                            RichText::new("Click a day to pin it. Use arrow keys to move and Esc to clear.")
                                .size(12.0)
                                .color(p.text_dim),
                        );
                    });
                };
                let history = &snapshot.history;
                let speed = self.snap.speed;
                let live_chart = |ui: &mut Ui| {
                    part(ui, &p, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_min_height(crate::theme::CONTROL_H);
                            widgets::caption(ui, "Live throughput", &p);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format_speed(speed)).family(p.number_family(true)).color(p.accent),
                                );
                            });
                        });
                        let series = p.chart_values(history);
                        if !series.is_empty() {
                            let mean = series.iter().map(|&v| f64::from(v)).sum::<f64>() / series.len() as f64;
                            ui.label(
                                RichText::new(format!("Average {}", format_speed(mean))).size(12.0).color(p.text_dim),
                            );
                        }
                        widgets::area_chart(ui, history, vec2(ui.available_width(), 134.0), p.accent, &p);
                    });
                };
                if wide {
                    ui.spacing_mut().item_spacing.x = 32.0;
                    ui.columns_const(|[a, b]: &mut [Ui; 2]| {
                        days_chart(a);
                        live_chart(b);
                    });
                } else {
                    days_chart(ui);
                    live_chart(ui);
                }
                part(ui, &p, |ui| {
                    // As many months as fit the page.
                    let (title, days) = if wide { ("The last 12 months", 364) } else { ("The last 6 months", 182) };
                    widgets::caption(ui, title, &p);
                    ui.add_space(4.0);
                    egui::ScrollArea::horizontal().id_salt("heatmap").show(ui, |ui| {
                        widgets::heatmap(ui, &s.recent_days(days, now), &p);
                    });
                });
                let categories = self.category_rows();
                let hosts = self.host_rows();
                let breakdown = |ui: &mut Ui, title: &str, rows: &[(String, Option<Category>, usize, u64)]| {
                    part(ui, &p, |ui| {
                        widgets::caption(ui, title, &p);
                        ui.add_space(4.0);
                        if rows.is_empty() {
                            ui.label(RichText::new("Nothing yet").color(p.text_dim));
                        }
                        let max = rows.iter().map(|r| r.3).max().unwrap_or(1).max(1);
                        for (name, cat, n, bytes) in rows {
                            let color = p.accent;
                            widgets::split_row(
                                ui,
                                |ui| {
                                    if let Some(c) = cat {
                                        widgets::icon(ui, Icon::for_category(*c), 14.0, p.text_dim);
                                    }
                                    ui.add(egui::Label::new(RichText::new(name).color(p.text)).truncate());
                                },
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{n} {} · {}",
                                            if *n == 1 { "download" } else { "downloads" },
                                            format_bytes(*bytes)
                                        ))
                                        .size(12.0)
                                        .color(p.text_dim),
                                    );
                                },
                            );
                            widgets::share_bar(ui, *bytes as f32 / max as f32, color, &p);
                            ui.add_space(4.0);
                        }
                    });
                };
                if wide {
                    ui.spacing_mut().item_spacing.x = 32.0;
                    ui.columns_const(|[a, b]: &mut [Ui; 2]| {
                        breakdown(a, "By category", &categories);
                        breakdown(b, "Top sources", &hosts);
                    });
                } else {
                    breakdown(ui, "By category", &categories);
                    breakdown(ui, "Top sources", &hosts);
                }
            });
        });
    }

    fn category_rows(&self) -> Vec<(String, Option<Category>, usize, u64)> {
        let mut totals = HashMap::new();
        for d in &self.snap.downloads {
            let (count, bytes) = totals.entry(d.category).or_insert((0usize, 0u64));
            *count += 1;
            *bytes = bytes.saturating_add(d.downloaded);
        }
        let mut rows: Vec<_> = self
            .cfg
            .categories()
            .into_iter()
            .map(|c| {
                let (n, bytes) = totals.get(&c).copied().unwrap_or_default();
                (self.cfg.category_label(c), Some(c), n, bytes)
            })
            .filter(|r| r.2 > 0)
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.3));
        rows
    }

    fn host_rows(&self) -> Vec<(String, Option<Category>, usize, u64)> {
        let mut map: HashMap<String, (usize, u64)> = HashMap::new();
        for d in self.snap.downloads.iter().filter(|d| d.status != Status::Failed) {
            let host = crate::capture::host_of(&d.url);
            let e = map.entry(host).or_default();
            e.0 += 1;
            e.1 = e.1.saturating_add(d.downloaded);
        }
        let mut rows: Vec<_> = map.into_iter().map(|(h, (n, b))| (h, None, n, b)).collect();
        rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
        rows.truncate(6);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjacent_periods_exclude_prehistory() {
        let days: Vec<_> = [4, 3, 0, 9]
            .into_iter()
            .enumerate()
            .map(|(i, bytes)| downweave_core::DayTotal { day: i as i64, bytes })
            .collect();
        assert_eq!(volume(&days, Some(0)), Volume { bytes: 9, active: 1, previous: Some(7) });
        assert_eq!(volume(&days, Some(1)).previous, None);
        assert_eq!(volume(&[], None), Volume { bytes: 0, active: 0, previous: None });
    }
}
