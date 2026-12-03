mod markdown;
mod projections;
mod seed;
mod server;
mod store;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use tracing_subscriber::EnvFilter;

use crate::markdown::render_partition_markdown;
use crate::projections::project_partition;
use crate::server::{build_static_export_html, run_server, ServerConfig};
use crate::store::{WorkbenchError, WorkbenchStore};

fn main() -> ExitCode {
    init_tracing();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error_kind = err.kind_code(), error = %err, "workbench exited with error");
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,woof_workbench=info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .compact()
        .try_init();
}

fn run() -> Result<(), WorkbenchError> {
    let mut port: u16 = 3847;
    let mut data_path = PathBuf::from(".woof-workbench/partition.jsonl");
    let mut web_dist_html = default_web_dist_path();
    let mut export_static: Option<PathBuf> = None;
    let mut export_md: Option<PathBuf> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                let val = args.next().ok_or_else(|| {
                    WorkbenchError::InvalidRequest("Missing value for --port".into())
                })?;
                port = val.parse().map_err(|_| {
                    WorkbenchError::InvalidRequest(format!("Invalid --port value: {val}"))
                })?;
            }
            "--data" => {
                let val = args.next().ok_or_else(|| {
                    WorkbenchError::InvalidRequest("Missing value for --data".into())
                })?;
                data_path = PathBuf::from(val);
            }
            "--web-dist" => {
                let val = args.next().ok_or_else(|| {
                    WorkbenchError::InvalidRequest("Missing value for --web-dist".into())
                })?;
                web_dist_html = PathBuf::from(val);
            }
            "--export-static" => {
                let val = args.next().ok_or_else(|| {
                    WorkbenchError::InvalidRequest("Missing value for --export-static".into())
                })?;
                export_static = Some(PathBuf::from(val));
            }
            "--export-md" => {
                let val = args.next().ok_or_else(|| {
                    WorkbenchError::InvalidRequest("Missing value for --export-md".into())
                })?;
                export_md = Some(PathBuf::from(val));
            }
            "--help" | "-h" => {
                println!(
                    "woof-workbench — local wrapping-commentary workbench over woof\n\
                     \n\
                     OPTIONS:\n\
                       --port <PORT>            Localhost port (default: 3847)\n\
                       --data <PATH>            Append-only JSONL command log (default: .woof-workbench/partition.jsonl)\n\
                       --web-dist <HTML_PATH>   Path to built Svelte single-file index.html\n\
                       --export-static <PATH>   Write a self-contained offline HTML export and exit\n\
                       --export-md <PATH>       Write a Markdown brief and exit\n\
                     \n\
                     LOGGING:\n\
                       Set RUST_LOG=info,woof=debug to observe nested woof kernel spans."
                );
                return Ok(());
            }
            other => {
                return Err(WorkbenchError::InvalidRequest(format!(
                    "Unknown argument: {other}"
                )));
            }
        }
    }

    let store = WorkbenchStore::open_or_seed(data_path)?;

    if let Some(path) = export_static {
        let html = build_static_export_html(&store, &web_dist_html)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(&path, html)?;
        tracing::info!(path = %path.display(), "exported static HTML bundle");
        return Ok(());
    }

    if let Some(path) = export_md {
        let md = render_partition_markdown(&project_partition(&store));
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(&path, md)?;
        tracing::info!(path = %path.display(), "exported Markdown brief");
        return Ok(());
    }

    let shared = Arc::new(Mutex::new(store));
    run_server(
        shared,
        ServerConfig {
            bind_addr: format!("127.0.0.1:{port}"),
            web_dist_html,
        },
    )
}

fn default_web_dist_path() -> PathBuf {
    let manifest_dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/dist/index.html");
    if manifest_dist.exists() {
        return manifest_dist;
    }
    PathBuf::from("crates/woof-workbench/web/dist/index.html")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::render_focus_markdown;
    use crate::projections::project_focus;
    use crate::store::{CreateNoteRequest, FrictionMoveRequest, PromoteMessageRequest};

    #[test]
    fn seed_corpus_projects_lineage_collapse_and_case_applicability() {
        let mut store = WorkbenchStore::new_empty(None);
        seed::populate_seed_corpus(&mut store).expect("seed populates cleanly");

        let focus = project_focus(&store, "artifact:vocal-monitoring-guide", None)
            .expect("vocal artifact focus");

        // All 3 secondary reports collapse to the single Session 9 observation.
        assert_eq!(focus.left_margin.lineage.collapsed_origins.len(), 1);
        let origin = &focus.left_margin.lineage.collapsed_origins[0];
        assert_eq!(origin.origin_id, "obs:loopback-7ms");
        assert_eq!(origin.collapsed_reports.len(), 3);
        assert!(!focus.left_margin.lineage.cycle_detected);

        // Two competing evaluation frames are preserved without mutating measurements.
        assert_eq!(focus.left_margin.frames.len(), 2);

        // Studio A has driver=affirmed, lookahead=undetermined; USB rig has driver=denied.
        let reasoning = &focus.left_margin.reasoning_views[0];
        let studio_a = reasoning
            .cases
            .iter()
            .find(|c| c.case_id == "case:studio-a-tonight")
            .expect("studio-a case");
        let driver = studio_a
            .clauses
            .iter()
            .find(|c| c.slot_id == "driver")
            .unwrap();
        let lookahead = studio_a
            .clauses
            .iter()
            .find(|c| c.slot_id == "lookahead")
            .unwrap();
        assert_eq!(driver.state_summary, "affirmed");
        assert_eq!(lookahead.state_summary, "undetermined");

        // Targeted objection on slot `measurement` is preserved.
        let measurement = studio_a
            .clauses
            .iter()
            .find(|c| c.slot_id == "measurement")
            .unwrap();
        assert_eq!(measurement.objections.len(), 1);

        // Adoption preserves dissent without rewriting observations.
        assert_eq!(focus.bottom_band.adoptions.len(), 1);
        assert_eq!(focus.bottom_band.adoptions[0].dissent.len(), 1);

        // Markdown brief renders cleanly for AI inspection.
        let md = render_focus_markdown(&focus);
        assert!(md.contains("Low-Latency Vocal Monitoring Chains in Live 12"));
        assert!(md.contains("obs:loopback-7ms"));
        assert!(md.contains("Preserved dissent"));
    }

    #[test]
    fn author_only_supersession_and_jsonl_replay_preserve_invariants() {
        let dir = env::temp_dir().join(format!("woof-wb-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log_path = dir.join("partition.jsonl");

        let mut store = WorkbenchStore::open_or_seed(log_path.clone()).expect("open or seed");

        // Samira cannot supersede Nadia's note (woof enforces author-only revision).
        let unauthorized = store
            .apply_friction_move(FrictionMoveRequest::UpdateEarlierTake {
                actor: "actor:samira".into(),
                target_id: "note:nadia-buffer-v2".into(),
                new_rationale: "Attempting unauthorized rewrite.".into(),
                reason: "Should fail".into(),
            })
            .expect_err("unauthorized supersede must reject");
        assert_eq!(unauthorized.kind_code(), "kernel");
        assert!(std::error::Error::source(&unauthorized).is_some());

        // Nadia CAN create an excerpt-anchored note and supersede it herself.
        let created = store
            .create_note(CreateNoteRequest {
                actor: "actor:you".into(),
                target_id: "artifact:vocal-monitoring-guide".into(),
                rationale: "Initial reading note on dry cue monitoring.".into(),
                title: Some("Dry cue reflection".into()),
                kind: None,
                active_frame: Some("frame:tracking-v1".into()),
                quote: Some("leaves the performer hearing a dry signal".into()),
                prefix: None,
                suffix: None,
                section: Some("Overview".into()),
            })
            .expect("create excerpt note");

        let revised = store
            .apply_friction_move(FrictionMoveRequest::UpdateEarlierTake {
                actor: "actor:you".into(),
                target_id: created.record_id.clone(),
                new_rationale: "Revised: dry cue works fine when one ear stays slightly off-cup."
                    .into(),
                reason: "Tested with live vocalist".into(),
            })
            .expect("author supersedes own note");

        // Promote an ephemeral chat message to a durable contribution.
        let promoted = store
            .promote_message(PromoteMessageRequest {
                actor: "actor:you".into(),
                conversation_id: "room:vocal-monitoring-guide".into(),
                message_id: "msg:vm-002".into(),
                target_id: "artifact:vocal-monitoring-guide".into(),
                title: Some("Main cue bus is analog pass-through".into()),
                rationale: "Nadia noted the main cue bus is analog out (only Talkback has DSP); needs tap-test verification.".into(),
                kind: None,
            })
            .expect("promote message");

        // Reopen from JSONL log and verify identical reconstructed graph!
        let replayed = WorkbenchStore::open_or_seed(log_path).expect("replay log");
        assert_eq!(replayed.graph.len(), store.graph.len());
        assert!(replayed
            .graph
            .get(&woof::RecordId::new(&revised.record_id).unwrap())
            .is_some());
        assert!(replayed
            .graph
            .get(&woof::RecordId::new(&promoted.record_id).unwrap())
            .is_some());

        let _ = fs::remove_dir_all(&dir);
    }
}
