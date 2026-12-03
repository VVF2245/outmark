//! What the background mode tells the user: the language, the summary of a finished batch, the
//! text of the notification, and the bookkeeping that detects when the batches are done.

use std::collections::BTreeMap;

use outmark_core::{ConversionError, Job, JobStatus};
use serde_json::{Map, Value};

/// Settings key (in `options.json`) holding the language the window shows.
pub const LANGUAGE_KEY: &str = "uiLanguage";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    /// Only the two languages the window has.
    pub fn parse(code: &str) -> Option<Lang> {
        match code {
            "es" => Some(Lang::Es),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
        }
    }
}

/// The language to validate for `set_ui_language`.
pub fn validate_language(code: &str) -> Result<Lang, ConversionError> {
    Lang::parse(code)
        .ok_or_else(|| ConversionError::Internal { message: format!("unsupported language: {code}") })
}

/// The saved language; English when it is missing or unknown.
pub fn language_from_settings(settings: &Map<String, Value>) -> Lang {
    settings.get(LANGUAGE_KEY).and_then(Value::as_str).and_then(Lang::parse).unwrap_or(Lang::En)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Jobs that produced their file (some of them with warnings).
    pub converted: usize,
    /// Of those, the ones with a warning that is not informative.
    pub with_warnings: usize,
    /// Jobs that failed or were cancelled, and files whose job could not be started.
    pub failed: usize,
    /// Files that were not of the tool's type and were never started.
    pub skipped: usize,
}

impl Summary {
    /// Something the user should look at in the Jobs screen.
    pub fn has_problems(&self) -> bool {
        self.with_warnings + self.failed > 0
    }
}

pub fn summarize(jobs: &[Job], skipped: usize) -> Summary {
    let mut summary = Summary { skipped, ..Summary::default() };
    for job in jobs {
        match &job.status {
            JobStatus::Succeeded { outcome } => {
                summary.converted += 1;
                if outcome.report.warnings.iter().any(|w| !w.is_info()) {
                    summary.with_warnings += 1;
                }
            }
            JobStatus::Failed { .. } | JobStatus::Cancelled => summary.failed += 1,
            JobStatus::Queued | JobStatus::Running { .. } => {}
        }
    }
    summary
}

/// The body of the notification when the window could not be opened.
pub fn window_failed_text(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "No se pudo abrir la ventana. Abre OutMark de nuevo.",
        Lang::En => "The window could not be opened. Open OutMark again.",
    }
}

/// The body of the notification: one line per thing worth saying.
pub fn notification_text(lang: Lang, summary: &Summary) -> String {
    let mut lines = vec![converted_line(lang, summary.converted)];
    let problems = summary.with_warnings + summary.failed;
    if problems > 0 {
        lines.push(problems_line(lang, problems));
    }
    if summary.skipped > 0 {
        lines.push(skipped_line(lang, summary.skipped));
    }
    lines.join("\n")
}

fn converted_line(lang: Lang, n: usize) -> String {
    match (lang, n) {
        (Lang::Es, 0) => "No se convirtió ningún fichero".into(),
        (Lang::Es, 1) => "1 fichero convertido".into(),
        (Lang::Es, n) => format!("{n} ficheros convertidos"),
        (Lang::En, 0) => "No files were converted".into(),
        (Lang::En, 1) => "1 file converted".into(),
        (Lang::En, n) => format!("{n} files converted"),
    }
}

fn problems_line(lang: Lang, n: usize) -> String {
    match (lang, n) {
        (Lang::Es, 1) => "1 con avisos o errores: ábrelo en Trabajos".into(),
        (Lang::Es, n) => format!("{n} con avisos o errores: ábrelos en Trabajos"),
        (Lang::En, 1) => "1 with warnings or errors: open it in Jobs".into(),
        (Lang::En, n) => format!("{n} with warnings or errors: open them in Jobs"),
    }
}

fn skipped_line(lang: Lang, n: usize) -> String {
    match (lang, n) {
        (Lang::Es, 1) => "1 no era del tipo de la herramienta y no se convirtió".into(),
        (Lang::Es, n) => format!("{n} no eran del tipo de la herramienta y no se convirtieron"),
        (Lang::En, 1) => "1 file was not the tool's type and was not converted".into(),
        (Lang::En, n) => format!("{n} files were not the tool's type and were not converted"),
    }
}

/// The batches converted without a window, and whether a thread is already watching them.
#[derive(Debug, Default)]
pub struct Tracker {
    batches: Vec<String>,
    skipped: usize,
    /// Accepted files whose jobs could not be started: no job tells about them.
    failed_to_start: usize,
    watching: bool,
    /// The finished jobs of those batches as last seen, by batch and input: the window may
    /// remove them from the queue before the batches are done, and a retry replaces one.
    finished: BTreeMap<(String, String), Job>,
}

#[derive(Debug, PartialEq)]
pub enum Poll {
    Waiting,
    /// Every job is finished; the tracker is empty again and nobody watches.
    Done { batches: Vec<String>, jobs: Vec<Job>, skipped: usize, failed_to_start: usize },
}

impl Tracker {
    /// Takes in more work. `true` when the caller must start the watching thread.
    pub fn add(&mut self, batches: Vec<String>, skipped: usize, failed_to_start: usize) -> bool {
        if batches.is_empty() && skipped == 0 && failed_to_start == 0 {
            return false;
        }
        for batch in batches {
            if !self.batches.contains(&batch) {
                self.batches.push(batch);
            }
        }
        self.skipped += skipped;
        self.failed_to_start += failed_to_start;
        let start = !self.watching;
        self.watching = true;
        start
    }

    /// Work is waiting or being reported: the app must not exit yet.
    pub fn is_busy(&self) -> bool {
        self.watching
    }

    /// Looks at the current jobs (every job of the app, not only ours).
    pub fn poll(&mut self, jobs: &[Job]) -> Poll {
        let mut unfinished = false;
        for job in jobs.iter().filter(|job| self.batches.contains(&job.batch)) {
            if job.status.is_finished() {
                self.finished.insert((job.batch.clone(), job.input.clone()), job.clone());
            } else {
                unfinished = true;
            }
        }
        if unfinished {
            return Poll::Waiting;
        }
        self.watching = false;
        Poll::Done {
            batches: std::mem::take(&mut self.batches),
            jobs: std::mem::take(&mut self.finished).into_values().collect(),
            skipped: std::mem::take(&mut self.skipped),
            failed_to_start: std::mem::take(&mut self.failed_to_start),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use outmark_core::{ConversionOutcome, ConversionReport, ConversionWarning};

    fn job(batch: &str, status: JobStatus) -> Job {
        Job {
            id: "1".into(),
            tool_id: "pdf_to_md".into(),
            input: "a.pdf".into(),
            batch: batch.into(),
            created_at: 0,
            status,
        }
    }

    fn succeeded(codes: &[&str]) -> JobStatus {
        let warnings = codes
            .iter()
            .map(|c| ConversionWarning { code: c.to_string(), detail: String::new(), page: None })
            .collect();
        JobStatus::Succeeded {
            outcome: ConversionOutcome { outputs: vec!["a.md".into()], report: ConversionReport { warnings } },
        }
    }

    fn failed() -> JobStatus {
        JobStatus::Failed { error: ConversionError::Corrupt }
    }

    #[test]
    fn summary_counts_each_kind_of_result() {
        let info = outmark_core::INFO_WARNING_CODES[0];
        let jobs = vec![
            job("b", succeeded(&[])),
            job("b", succeeded(&[info])),
            job("b", succeeded(&[info, "some.real.warning"])),
            job("b", failed()),
            job("b", JobStatus::Cancelled),
        ];
        let summary = summarize(&jobs, 2);
        assert_eq!(summary, Summary { converted: 3, with_warnings: 1, failed: 2, skipped: 2 });
        assert!(summary.has_problems());
        assert!(!summarize(&[job("b", succeeded(&[info]))], 3).has_problems());
    }

    #[test]
    fn text_is_plain_in_both_languages() {
        let clean = Summary { converted: 3, ..Summary::default() };
        assert_eq!(notification_text(Lang::Es, &clean), "3 ficheros convertidos");
        assert_eq!(notification_text(Lang::En, &clean), "3 files converted");
        let one = Summary { converted: 1, ..Summary::default() };
        assert_eq!(notification_text(Lang::Es, &one), "1 fichero convertido");
        assert_eq!(notification_text(Lang::En, &one), "1 file converted");
    }

    #[test]
    fn text_adds_the_problems_and_the_skipped_files() {
        let one = Summary { converted: 2, with_warnings: 1, failed: 0, skipped: 1 };
        assert_eq!(
            notification_text(Lang::Es, &one),
            "2 ficheros convertidos\n1 con avisos o errores: ábrelo en Trabajos\n1 no era del tipo de la herramienta y no se convirtió"
        );
        assert_eq!(
            notification_text(Lang::En, &one),
            "2 files converted\n1 with warnings or errors: open it in Jobs\n1 file was not the tool's type and was not converted"
        );
        let many = Summary { converted: 0, with_warnings: 1, failed: 2, skipped: 2 };
        assert_eq!(
            notification_text(Lang::Es, &many),
            "No se convirtió ningún fichero\n3 con avisos o errores: ábrelos en Trabajos\n2 no eran del tipo de la herramienta y no se convirtieron"
        );
        assert_eq!(
            notification_text(Lang::En, &many),
            "No files were converted\n3 with warnings or errors: open them in Jobs\n2 files were not the tool's type and were not converted"
        );
    }

    #[test]
    fn only_spanish_and_english_are_accepted() {
        assert_eq!(validate_language("es").unwrap(), Lang::Es);
        assert_eq!(validate_language("en").unwrap(), Lang::En);
        for bad in ["", "fr", "ES", "es ", "en-US"] {
            assert!(matches!(validate_language(bad), Err(ConversionError::Internal { .. })), "{bad}");
        }
    }

    #[test]
    fn saved_language_defaults_to_english() {
        let read = |json: &str| match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(map)) => language_from_settings(&map),
            _ => panic!("not an object"),
        };
        assert_eq!(read(r#"{"uiLanguage":"es"}"#), Lang::Es);
        assert_eq!(read(r#"{"uiLanguage":"en"}"#), Lang::En);
        assert_eq!(read(r#"{"uiLanguage":"xx"}"#), Lang::En);
        assert_eq!(read(r#"{"uiLanguage":3}"#), Lang::En);
        assert_eq!(read("{}"), Lang::En);
    }

    #[test]
    fn tracker_waits_for_every_job_of_its_batches() {
        let mut tracker = Tracker::default();
        assert!(!tracker.add(Vec::new(), 0, 0));
        assert!(!tracker.is_busy());
        assert!(tracker.add(vec!["b1".into()], 1, 0));
        assert!(!tracker.add(vec!["b2".into()], 1, 0), "a watcher is already running");
        assert!(tracker.is_busy());

        let running = vec![
            job("b1", succeeded(&[])),
            job("b2", JobStatus::Running { progress: 0.5 }),
            job("other", JobStatus::Queued),
        ];
        assert_eq!(tracker.poll(&running), Poll::Waiting);
        assert!(tracker.is_busy());

        let done = vec![job("b1", succeeded(&[])), job("b2", failed()), job("other", JobStatus::Queued)];
        let Poll::Done { batches, jobs, skipped, failed_to_start } = tracker.poll(&done) else {
            panic!("every job is finished");
        };
        assert_eq!((batches, skipped, failed_to_start), (vec!["b1".into(), "b2".into()], 2, 0));
        assert_eq!(jobs.len(), 2);
        assert!(!tracker.is_busy());
        // the next work starts a new watcher
        assert!(tracker.add(Vec::new(), 1, 0));
    }

    #[test]
    fn tracker_reports_the_files_that_could_not_be_started() {
        let mut tracker = Tracker::default();
        // with no job at all there is still something to tell
        assert!(tracker.add(Vec::new(), 0, 2));
        assert!(tracker.is_busy());
        assert!(!tracker.add(Vec::new(), 0, 1));
        assert_eq!(
            tracker.poll(&[]),
            Poll::Done { batches: Vec::new(), jobs: Vec::new(), skipped: 0, failed_to_start: 3 }
        );
        assert!(!tracker.is_busy());
    }

    #[test]
    fn tracker_remembers_jobs_cleared_before_the_batch_ends() {
        let input = |name: &str, status: JobStatus| Job { input: name.into(), ..job("b", status) };
        let mut tracker = Tracker::default();
        tracker.add(vec!["b".into()], 0, 0);
        let first = [input("1", failed()), input("2", JobStatus::Queued)];
        assert_eq!(tracker.poll(&first), Poll::Waiting);
        // the first one was cleared from the list
        let Poll::Done { jobs, .. } = tracker.poll(&[input("2", succeeded(&[]))]) else {
            panic!("done");
        };
        assert_eq!(summarize(&jobs, 0), Summary { converted: 1, failed: 1, ..Summary::default() });
        // a retry of the same file replaces what was seen
        tracker.add(vec!["b".into()], 0, 0);
        tracker.poll(&[input("1", failed()), input("2", JobStatus::Queued)]);
        let Poll::Done { jobs, .. } = tracker.poll(&[input("1", succeeded(&[])), input("2", succeeded(&[]))])
        else {
            panic!("done");
        };
        assert_eq!(summarize(&jobs, 0), Summary { converted: 2, ..Summary::default() });
    }
}
