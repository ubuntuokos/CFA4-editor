use std::io::Cursor;
use std::sync::atomic::AtomicUsize;

use cfa4_mi::{ContentHash, MediaFacts, ReadSeek};
use cfa4_time::Tick;

use super::*;
use crate::testdb::setup;

fn uuid(n: u32) -> String {
    format!("0190c000-0000-7000-8000-{n:012x}")
}

/// Bytes by path; counts how often a file was opened.
struct Files {
    opened: AtomicUsize,
    bytes: Vec<u8>,
    missing: bool,
}

impl Files {
    fn new(fill: u8) -> Arc<Self> {
        Arc::new(Self { opened: AtomicUsize::new(0), bytes: vec![fill; 5000], missing: false })
    }
}

impl MediaSource for Files {
    fn open(&self, _path: &str) -> Result<(Box<dyn ReadSeek>, u64), MiError> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        if self.missing {
            return Err(MiError::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "gone")));
        }
        Ok((Box::new(Cursor::new(self.bytes.clone())), self.bytes.len() as u64))
    }
}

struct Probe {
    probed: AtomicUsize,
    facts: MediaFacts,
}

impl Probe {
    fn new(duration: i64) -> Arc<Self> {
        Arc::new(Self { probed: AtomicUsize::new(0), facts: MediaFacts { duration: Some(Tick(duration)), format: Some("mov".into()) } })
    }
}

impl MetadataProbe for Probe {
    fn probe(&self, _path: &str) -> Result<MediaFacts, MiError> {
        self.probed.fetch_add(1, Ordering::SeqCst);
        Ok(self.facts.clone())
    }
}

async fn job_for(store: &Store, asset: &str) -> IndexJob {
    let generation = store.mi().begin_generation(asset).await.expect("generation");
    IndexJob::new(asset, generation, false).expect("job")
}

fn no_cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[tokio::test]
async fn the_hash_and_metadata_stages_fill_the_asset_and_write_checkpoints() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    mi.register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let (files, probe) = (Files::new(7), Probe::new(254_016_000_000));
    let indexer = Indexer::new(store.clone(), files.clone(), probe.clone());
    let job = job_for(&store, &uuid(1)).await;
    let out = indexer.run(&job, no_cancel()).await.expect("run");
    assert_eq!(
        out,
        IndexOutcome::Indexed { finished: vec![IndexStage::Hash, IndexStage::Metadata], next: Some(IndexStage::Shots), coverage: Coverage::default() }
    );
    let asset = mi.asset(&uuid(1)).await.expect("get").expect("asset");
    assert_eq!((asset.index_state, asset.duration_ticks), (IndexState::Indexed, Some(254_016_000_000)));
    assert!(asset.hash.is_some(), "the hash is recorded and the asset left pending_hash");
    let last = mi.last_checkpoint(&job.task_id()).await.expect("cp").expect("some");
    assert_eq!((last.stage, last.detail["format"].as_str()), (IndexStage::Metadata.number(), Some("mov")));
}

#[tokio::test]
async fn a_second_run_continues_after_the_checkpoint_and_never_reads_the_file_again() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let (files, probe) = (Files::new(7), Probe::new(1_000));
    let indexer = Indexer::new(store.clone(), files.clone(), probe.clone());
    let job = job_for(&store, &uuid(1)).await;
    indexer.run(&job, no_cancel()).await.expect("first");
    let again = indexer.run(&job, no_cancel()).await.expect("second");
    assert_eq!(again, IndexOutcome::Indexed { finished: vec![], next: Some(IndexStage::Shots), coverage: Coverage::default() });
    assert_eq!((files.opened.load(Ordering::SeqCst), probe.probed.load(Ordering::SeqCst)), (1, 1), "no stage ran twice");
}

#[tokio::test]
async fn a_task_that_stopped_after_the_hash_resumes_at_the_metadata() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    mi.register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let job = job_for(&store, &uuid(1)).await;
    // the first lease finished the hash and was lost
    let hash = ContentHash { alg: cfa4_mi::HashAlg::Sha256Sampled1, digest: [3; 32] };
    assert_eq!(mi.set_hash(&uuid(1), &hash).await.expect("hash"), Ok(()));
    mi.save_checkpoint(&job.task_id(), IndexStage::Hash.number(), &uuid(1), job.generation, &json!({})).await.expect("cp");
    let (files, probe) = (Files::new(7), Probe::new(5));
    let out = Indexer::new(store.clone(), files.clone(), probe.clone()).run(&job, no_cancel()).await.expect("resume");
    assert_eq!(out, IndexOutcome::Indexed { finished: vec![IndexStage::Metadata], next: Some(IndexStage::Shots), coverage: Coverage::default() });
    assert_eq!((files.opened.load(Ordering::SeqCst), probe.probed.load(Ordering::SeqCst)), (0, 1));
}

#[tokio::test]
async fn an_asset_registered_with_its_hash_skips_the_reading() {
    let Some((_db, store)) = setup().await else { return };
    let hash = ContentHash { alg: cfa4_mi::HashAlg::Sha256Sampled1, digest: [4; 32] };
    store.mi().register_asset(&uuid(1), Some(&hash), Some("/m/a.mov"), None).await.expect("asset");
    let (files, probe) = (Files::new(7), Probe::new(5));
    let job = job_for(&store, &uuid(1)).await;
    Indexer::new(store.clone(), files.clone(), probe.clone()).run(&job, no_cancel()).await.expect("run");
    assert_eq!(files.opened.load(Ordering::SeqCst), 0);
    let cp = store.mi().last_checkpoint(&job.task_id()).await.expect("cp").expect("some");
    assert_eq!(cp.stage, IndexStage::Metadata.number());
}

#[tokio::test]
async fn the_same_media_under_another_asset_is_reported_not_merged() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    mi.register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("a");
    mi.register_asset(&uuid(2), None, Some("/copy/a.mov"), None).await.expect("b");
    let (files, probe) = (Files::new(7), Probe::new(5));
    let indexer = Indexer::new(store.clone(), files, probe);
    let first = job_for(&store, &uuid(1)).await;
    indexer.run(&first, no_cancel()).await.expect("first");
    let second = job_for(&store, &uuid(2)).await;
    assert_eq!(indexer.run(&second, no_cancel()).await.expect("second"), IndexOutcome::DuplicateOf(uuid(1)));
    assert!(mi.last_checkpoint(&second.task_id()).await.expect("cp").is_none(), "nothing was recorded for the duplicate");
    assert_eq!(mi.asset(&uuid(2)).await.expect("get").map(|a| a.index_state), Some(IndexState::PendingHash));
}

#[tokio::test]
async fn cancelling_stops_before_any_work() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let (files, probe) = (Files::new(7), Probe::new(5));
    let job = job_for(&store, &uuid(1)).await;
    let cancel = Arc::new(AtomicBool::new(true));
    assert_eq!(Indexer::new(store.clone(), files.clone(), probe).run(&job, cancel).await.expect("run"), IndexOutcome::Cancelled);
    assert_eq!(files.opened.load(Ordering::SeqCst), 0);
    assert!(store.mi().last_checkpoint(&job.task_id()).await.expect("cp").is_none());
}

#[tokio::test]
async fn a_missing_file_leaves_the_asset_waiting_for_its_hash() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/gone.mov"), None).await.expect("asset");
    let files = Arc::new(Files { opened: AtomicUsize::new(0), bytes: vec![], missing: true });
    let job = job_for(&store, &uuid(1)).await;
    let err = Indexer::new(store.clone(), files, Probe::new(5)).run(&job, no_cancel()).await.expect_err("missing");
    assert!(err.to_string().contains("/m/gone.mov"), "{err}");
    assert_eq!(store.mi().asset(&uuid(1)).await.expect("get").map(|a| a.index_state), Some(IndexState::PendingHash), "retried by the next run");
}

#[tokio::test]
async fn unusable_facts_fail_the_asset() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    mi.register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("a");
    let job = job_for(&store, &uuid(1)).await;
    let bad = Probe::new(-5);
    assert!(Indexer::new(store.clone(), Files::new(7), bad).run(&job, no_cancel()).await.is_err());
    assert_eq!(mi.asset(&uuid(1)).await.expect("get").map(|a| a.index_state), Some(IndexState::Failed));
}

struct Cuts {
    runs: AtomicUsize,
    cuts: Vec<i64>,
}

impl cfa4_mi::ShotDetector for Cuts {
    fn cuts(&self, _path: &str, _cancel: &AtomicBool) -> Result<Vec<Tick>, MiError> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        Ok(self.cuts.iter().map(|c| Tick(*c)).collect())
    }
}

#[tokio::test]
async fn the_shot_stage_stores_the_shots_and_a_resume_does_not_detect_again() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let second = 254_016_000_000;
    let detector = Arc::new(Cuts { runs: AtomicUsize::new(0), cuts: vec![3 * second, second] });
    let indexer = Indexer::new(store.clone(), Files::new(7), Probe::new(10 * second)).with_shot_detector(detector.clone());
    let job = job_for(&store, &uuid(1)).await;
    let out = indexer.run(&job, no_cancel()).await.expect("run");
    assert_eq!(
        out,
        IndexOutcome::Indexed {
            finished: vec![IndexStage::Hash, IndexStage::Metadata, IndexStage::Shots],
            next: Some(IndexStage::Transcript),
            coverage: Coverage { shots: true, transcript: false }
        }
    );
    // the run itself activated the generation (MI-F2.10): a second activation finds it active
    assert!(!store.mi().activate_generation(&uuid(1), job.generation).await.expect("activate"));
    let shots = crate::mi_shots::MiShots::new(store.clone()).shots(&uuid(1)).await.expect("shots");
    assert_eq!(shots.iter().map(|s| (s.start().0, s.end().0)).collect::<Vec<_>>(), vec![(0, second), (second, 3 * second), (3 * second, 10 * second)]);
    let again = indexer.run(&job, no_cancel()).await.expect("again");
    assert_eq!(again, IndexOutcome::Indexed { finished: vec![], next: Some(IndexStage::Transcript), coverage: Coverage { shots: true, transcript: false } });
    assert_eq!(detector.runs.load(Ordering::SeqCst), 1, "the checkpoint stops a second detection");
}

#[tokio::test]
async fn a_file_without_a_duration_has_no_shots_and_the_stage_still_finishes() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.png"), None).await.expect("asset");
    let detector = Arc::new(Cuts { runs: AtomicUsize::new(0), cuts: vec![5] });
    let probe = Arc::new(Probe { probed: AtomicUsize::new(0), facts: MediaFacts { duration: None, format: Some("png".into()) } });
    let indexer = Indexer::new(store.clone(), Files::new(7), probe).with_shot_detector(detector.clone());
    let job = job_for(&store, &uuid(1)).await;
    let out = indexer.run(&job, no_cancel()).await.expect("run");
    assert_eq!(
        out,
        IndexOutcome::Indexed {
            finished: vec![IndexStage::Hash, IndexStage::Metadata, IndexStage::Shots],
            next: Some(IndexStage::Transcript),
            coverage: Coverage { shots: true, transcript: false }
        }
    );
    assert_eq!(detector.runs.load(Ordering::SeqCst), 0, "a still image is not scanned");
}

#[tokio::test]
async fn the_finished_run_makes_the_generation_active_and_searchable_with_its_coverage() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let second = 254_016_000_000;
    let detector = Arc::new(Cuts { runs: AtomicUsize::new(0), cuts: vec![2 * second] });
    let indexer = Indexer::new(store.clone(), Files::new(7), Probe::new(5 * second)).with_shot_detector(detector);
    let job = job_for(&store, &uuid(1)).await;
    assert_eq!(store.mi().active_generation(&uuid(1)).await.expect("before"), None);
    let out = indexer.run(&job, no_cancel()).await.expect("run");
    assert!(matches!(out, IndexOutcome::Indexed { coverage: Coverage { shots: true, transcript: false }, .. }), "{out:?}");
    assert_eq!(store.mi().active_generation(&uuid(1)).await.expect("after"), Some(job.generation));
    assert_eq!(store.mi().asset(&uuid(1)).await.expect("get").expect("asset").index_state, IndexState::Indexed);
    assert_eq!(crate::mi_shots::MiShots::new(store.clone()).shots(&uuid(1)).await.expect("shots").len(), 2, "the shots are readable once active");
    // running the same job again changes nothing and keeps the generation active
    indexer.run(&job, no_cancel()).await.expect("again");
    assert_eq!(store.mi().active_generation(&uuid(1)).await.expect("still"), Some(job.generation));
}

#[tokio::test]
async fn a_cancelled_run_does_not_activate_the_generation() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let indexer = Indexer::new(store.clone(), Files::new(7), Probe::new(5));
    let job = job_for(&store, &uuid(1)).await;
    let out = indexer.run(&job, Arc::new(AtomicBool::new(true))).await.expect("run");
    assert_eq!(out, IndexOutcome::Cancelled);
    assert_eq!(store.mi().active_generation(&uuid(1)).await.expect("none"), None);
}

struct Says {
    runs: AtomicUsize,
    result: fn() -> Result<cfa4_mi::Recognised, MiError>,
}

impl cfa4_mi::SpeechRecognizer for Says {
    fn recognise(&self, _path: &str, _cancel: &AtomicBool) -> Result<cfa4_mi::Recognised, MiError> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        (self.result)()
    }
}

fn hello() -> Result<cfa4_mi::Recognised, MiError> {
    let second = 254_016_000_000;
    let word = |text: &str, from: i64, to: i64| cfa4_mi::asr::AsrWord {
        text: text.into(),
        start: Tick(from * second),
        end: Tick(to * second),
        speaker: None,
        language: None,
    };
    Ok(cfa4_mi::Recognised { language: "hu".into(), words: vec![word("jó", 0, 1), word("napot", 1, 2)] })
}

#[tokio::test]
async fn the_transcript_stage_stores_the_lines_and_a_rerun_does_not_duplicate_them() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let second = 254_016_000_000;
    let detector = Arc::new(Cuts { runs: AtomicUsize::new(0), cuts: vec![] });
    let says = Arc::new(Says { runs: AtomicUsize::new(0), result: hello });
    let indexer = Indexer::new(store.clone(), Files::new(7), Probe::new(5 * second)).with_shot_detector(detector).with_speech_recogniser(says.clone());
    let job = job_for(&store, &uuid(1)).await;
    let out = indexer.run(&job, no_cancel()).await.expect("run");
    assert_eq!(
        out,
        IndexOutcome::Indexed {
            finished: vec![IndexStage::Hash, IndexStage::Metadata, IndexStage::Shots, IndexStage::Transcript],
            next: None,
            coverage: Coverage { shots: true, transcript: true }
        }
    );
    let hits = crate::mi_text::MiText::new(store.clone()).search("napot", 10, None).await.expect("search");
    assert_eq!(hits.len(), 1, "the lines are searchable once the generation is active");
    // the checkpoint stops a second recognition; a stage run again without it would replace, not add
    indexer.run(&job, no_cancel()).await.expect("again");
    assert_eq!(says.runs.load(Ordering::SeqCst), 1);
    let text = crate::mi_text::MiText::new(store.clone());
    assert_eq!(text.search("napot", 10, None).await.expect("search").len(), 1);
}

#[tokio::test]
async fn an_uninstalled_recogniser_leaves_the_index_without_a_transcript_and_does_not_fail() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let second = 254_016_000_000;
    let detector = Arc::new(Cuts { runs: AtomicUsize::new(0), cuts: vec![] });
    let says = Arc::new(Says { runs: AtomicUsize::new(0), result: || Err(MiError::Unavailable("no worker".into())) });
    let indexer = Indexer::new(store.clone(), Files::new(7), Probe::new(5 * second)).with_shot_detector(detector).with_speech_recogniser(says);
    let job = job_for(&store, &uuid(1)).await;
    let out = indexer.run(&job, no_cancel()).await.expect("run");
    assert_eq!(
        out,
        IndexOutcome::Indexed {
            finished: vec![IndexStage::Hash, IndexStage::Metadata, IndexStage::Shots],
            next: Some(IndexStage::Transcript),
            coverage: Coverage { shots: true, transcript: false }
        }
    );
    assert_eq!(store.mi().active_generation(&uuid(1)).await.expect("active"), Some(job.generation), "still searchable");
}

#[tokio::test]
async fn clearing_recognised_lines_keeps_imported_subtitles_and_refuses_an_active_generation() {
    let Some((_db, store)) = setup().await else { return };
    store.mi().register_asset(&uuid(1), None, Some("/m/a.mov"), None).await.expect("asset");
    let job = job_for(&store, &uuid(1)).await;
    let text = crate::mi_text::MiText::new(store.clone());
    let anchor = |a: i64, b: i64| cfa4_mi::TimeAnchor::new(Tick(a), Tick(b)).expect("anchor");
    let line = |a: i64, b: i64, t: &str, p| crate::mi_text::TranscriptLine {
        anchor: anchor(a, b),
        text: t.into(),
        lang: Some("hu".into()),
        speaker: None,
        provenance: p,
    };
    text.put_transcript(
        &uuid(1),
        job.generation,
        &[line(0, 10, "gép", cfa4_mi::Provenance::AiGenerated), line(10, 20, "felirat", cfa4_mi::Provenance::SourceDerived)],
    )
    .await
    .expect("put");
    assert_eq!(text.clear_recognised(&uuid(1), job.generation).await.expect("clear"), 1);
    store.mi().activate_generation(&uuid(1), job.generation).await.expect("activate");
    assert_eq!(text.search("felirat", 10, None).await.expect("search").len(), 1);
    assert!(text.clear_recognised(&uuid(1), job.generation).await.is_err(), "an active generation is never written");
}
