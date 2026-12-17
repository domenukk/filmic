//! Standalone `LibAFL` + Nautilus grammar and binary fuzzing library for Filmic crates.

pub mod grammars;
pub mod seeds;
pub mod targets;

use std::fmt;
use std::sync::Mutex;

static IN_PROCESS_EXECUTOR_LOCK: Mutex<()> = Mutex::new(());

use libafl::{
    Error as LibAflError, Fuzzer, HasFeedback, HasMetadata, StdFuzzer,
    corpus::{Corpus, InMemoryCorpus, Testcase},
    events::SimpleEventManager,
    executors::{ExitKind, InProcessExecutor},
    feedbacks::{ConstFeedback, Feedback, NautilusChunksMetadata, NautilusFeedback},
    fuzzer::Evaluator,
    generators::{Generator, NautilusContext, NautilusGenerator},
    inputs::{BytesInput, HasTargetBytes, NautilusInput},
    monitors::SimpleMonitor,
    mutators::{
        HavocScheduledMutator, NautilusRandomMutator, NautilusRecursionMutator,
        NautilusSpliceMutator, havoc_mutations,
    },
    schedulers::QueueScheduler,
    stages::StdMutationalStage,
    state::{HasCorpus, StdState},
};
use libafl_bolts::{rands::StdRand, tuples::tuple_list};

/// Strongly-typed fuzz target selector for the Filmic `LibAFL` suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuzzTarget {
    /// `LibAFL` Nautilus grammar fuzzer for `.cube` 1D+3D LUT files.
    CubeLut,
    /// `LibAFL` Nautilus grammar fuzzer for Adobe XMP / ISO 21496-1 XML packets.
    XmpPacket,
    /// `LibAFL` Havoc binary fuzzer for DNG 1.4–1.7 containers, opcodes, and MIPI unpackers.
    DngAndOpcodes,
    /// `LibAFL` Havoc binary fuzzer for `img-meta` container, EXIF, MPF, and MP4 parsers.
    ImgMeta,
    /// `LibAFL` Havoc binary fuzzer for `img-codecs` and `gainmap-iso` decoders.
    CodecsAndGainMaps,
}

impl FuzzTarget {
    /// All available fuzzing targets in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::CubeLut,
        Self::XmpPacket,
        Self::DngAndOpcodes,
        Self::ImgMeta,
        Self::CodecsAndGainMaps,
    ];

    /// Parses a CLI target name (`cube`, `xmp`, `dng`, `meta`, `codecs`).
    #[must_use]
    pub fn from_cli_name(name: &str) -> Option<Self> {
        match name {
            "cube" => Some(Self::CubeLut),
            "xmp" => Some(Self::XmpPacket),
            "dng" => Some(Self::DngAndOpcodes),
            "meta" => Some(Self::ImgMeta),
            "codecs" => Some(Self::CodecsAndGainMaps),
            _ => None,
        }
    }

    /// Canonical short name for logging and CLI output.
    #[must_use]
    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::CubeLut => "cube",
            Self::XmpPacket => "xmp",
            Self::DngAndOpcodes => "dng",
            Self::ImgMeta => "meta",
            Self::CodecsAndGainMaps => "codecs",
        }
    }
}

impl fmt::Display for FuzzTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.cli_name())
    }
}

/// Summary statistics returned after a bounded `LibAFL` fuzzing run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CampaignStats {
    /// Target executed by the campaign.
    pub target: FuzzTarget,
    /// Total harness executions completed without panics.
    pub executions: u64,
}

/// Runs a deterministic `LibAFL` **Nautilus** grammar-fuzzing campaign (`NautilusGenerator` +
/// `NautilusRandomMutator` + `NautilusRecursionMutator` + `NautilusSpliceMutator` +
/// `NautilusFeedback`) against `harness`.
///
/// # Errors
///
/// Returns a [`LibAflError`] if `LibAFL` state setup, temporary chunk-store initialization,
/// or in-process execution fails.
pub fn run_nautilus_campaign<F>(
    target: FuzzTarget,
    context: &NautilusContext,
    seed: u64,
    initial_inputs: usize,
    iterations: usize,
    mut harness: F,
) -> Result<CampaignStats, LibAflError>
where
    F: FnMut(&[u8]),
{
    let _exec_guard = IN_PROCESS_EXECUTOR_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let work_dir = tempfile::tempdir().map_err(LibAflError::from)?;
    let work_dir_str = work_dir.path().to_string_lossy().into_owned();
    let mut feedback = NautilusFeedback::new(context);
    let mut objective = ConstFeedback::new(false);

    let mut state = StdState::new(
        StdRand::with_seed(seed),
        InMemoryCorpus::<NautilusInput>::new(),
        InMemoryCorpus::new(),
        &mut feedback,
        &mut objective,
    )?;
    state.add_metadata(NautilusChunksMetadata::new(work_dir_str));

    let monitor = SimpleMonitor::new(|_| {});
    let mut mgr = SimpleEventManager::new(monitor);
    let scheduler = QueueScheduler::new();
    let mut fuzzer = StdFuzzer::new(scheduler, feedback, objective);

    let mut unparsed = Vec::with_capacity(4096);
    let mut executed: u64 = 0;
    let mut exec_fn = |input: &NautilusInput| -> ExitKind {
        input.unparse(context, &mut unparsed);
        harness(&unparsed);
        executed = executed.saturating_add(1);
        ExitKind::Ok
    };
    let mut executor = InProcessExecutor::builder()
        .harness(&mut exec_fn)
        .observers(())
        .fuzzer(&mut fuzzer)
        .state(&mut state)
        .event_mgr(&mut mgr)
        .build()?;

    let mut generator = NautilusGenerator::new(context);
    let seed_count = initial_inputs.max(2);
    for _ in 0..seed_count {
        let generated = generator.generate(&mut state)?;
        let (_res, _id) = fuzzer.evaluate_input(&mut state, &mut executor, &mut mgr, &generated)?;
        let mut tc = Testcase::new(generated);
        fuzzer
            .feedback_mut()
            .append_metadata(&mut state, &mut mgr, &(), &mut tc)?;
        let _corpus_id = state.corpus_mut().add(tc)?;
    }

    let mutator = HavocScheduledMutator::with_max_stack_pow(
        tuple_list!(
            NautilusRandomMutator::new(context),
            NautilusRecursionMutator::new(context),
            NautilusSpliceMutator::new(context),
        ),
        2,
    );
    let mut stages = tuple_list!(StdMutationalStage::new(mutator));
    fuzzer.fuzz_loop_for(
        &mut stages,
        &mut executor,
        &mut state,
        &mut mgr,
        u64::try_from(iterations.max(1)).unwrap_or(1),
    )?;
    Ok(CampaignStats {
        target,
        executions: executed,
    })
}

/// Runs a deterministic `LibAFL` `HavocScheduledMutator` binary fuzzing campaign seeded
/// with structured format inputs.
///
/// # Errors
///
/// Returns a [`LibAflError`] if `LibAFL` initialization or execution fails.
pub fn run_havoc_campaign<F>(
    target: FuzzTarget,
    seed_corpus: &[Vec<u8>],
    seed: u64,
    iterations: usize,
    mut harness: F,
) -> Result<CampaignStats, LibAflError>
where
    F: FnMut(&[u8]),
{
    let _exec_guard = IN_PROCESS_EXECUTOR_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut feedback = ConstFeedback::new(false);
    let mut objective = ConstFeedback::new(false);
    let mut state = StdState::new(
        StdRand::with_seed(seed),
        InMemoryCorpus::<BytesInput>::new(),
        InMemoryCorpus::new(),
        &mut feedback,
        &mut objective,
    )?;

    let monitor = SimpleMonitor::new(|_| {});
    let mut mgr = SimpleEventManager::new(monitor);
    let scheduler = QueueScheduler::new();
    let mut fuzzer = StdFuzzer::new(scheduler, feedback, objective);

    let mut executed: u64 = 0;
    let mut exec_fn = |input: &BytesInput| -> ExitKind {
        let bytes = input.target_bytes();
        harness(&bytes);
        executed = executed.saturating_add(1);
        ExitKind::Ok
    };
    let mut executor = InProcessExecutor::builder()
        .harness(&mut exec_fn)
        .observers(())
        .fuzzer(&mut fuzzer)
        .state(&mut state)
        .event_mgr(&mut mgr)
        .build()?;

    for raw in seed_corpus {
        let input = BytesInput::new(raw.clone());
        let (_res, _id) = fuzzer.evaluate_input(&mut state, &mut executor, &mut mgr, &input)?;
        let _corpus_id = state.corpus_mut().add(Testcase::new(input))?;
    }

    let mutator = HavocScheduledMutator::new(havoc_mutations());
    let mut stages = tuple_list!(StdMutationalStage::new(mutator));
    fuzzer.fuzz_loop_for(
        &mut stages,
        &mut executor,
        &mut state,
        &mut mgr,
        u64::try_from(iterations.max(1)).unwrap_or(1),
    )?;
    Ok(CampaignStats {
        target,
        executions: executed,
    })
}

/// Runs the selected [`FuzzTarget`] for `iterations` `LibAFL` fuzzing rounds with `seed`.
///
/// # Errors
///
/// Returns a [`LibAflError`] if the grammar context or `LibAFL` fuzzer fails.
pub fn run_target_campaign(
    target: FuzzTarget,
    seed: u64,
    iterations: usize,
) -> Result<CampaignStats, LibAflError> {
    match target {
        FuzzTarget::CubeLut => {
            let ctx = grammars::cube_lut_nautilus_context()
                .ok_or_else(|| LibAflError::illegal_state("cube Nautilus grammar is empty"))?;
            run_nautilus_campaign(
                target,
                &ctx,
                seed,
                8,
                iterations,
                targets::fuzz_cube_lut_bytes,
            )
        }
        FuzzTarget::XmpPacket => {
            let ctx = grammars::xmp_packet_nautilus_context()
                .ok_or_else(|| LibAflError::illegal_state("XMP Nautilus grammar is empty"))?;
            run_nautilus_campaign(
                target,
                &ctx,
                seed,
                8,
                iterations,
                targets::fuzz_xmp_packet_bytes,
            )
        }
        FuzzTarget::DngAndOpcodes => {
            let corpus = seeds::dng_seed_corpus();
            run_havoc_campaign(
                target,
                &corpus,
                seed,
                iterations,
                targets::fuzz_dng_and_opcodes,
            )
        }
        FuzzTarget::ImgMeta => {
            let corpus = seeds::img_meta_seed_corpus();
            run_havoc_campaign(
                target,
                &corpus,
                seed,
                iterations,
                targets::fuzz_img_meta_containers,
            )
        }
        FuzzTarget::CodecsAndGainMaps => {
            let corpus = seeds::codec_and_gainmap_seed_corpus();
            run_havoc_campaign(
                target,
                &corpus,
                seed,
                iterations,
                targets::fuzz_codecs_and_gainmaps,
            )
        }
    }
}
