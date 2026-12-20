use rand::rngs::StdRng;
use rand::SeedableRng;
use solana_sdk::signature::Keypair;

use crate::env::{FuzzEnv, TxOutcome, TxOutcomeExt};

#[derive(Debug)]
pub struct GeneratedStep {
    pub label: String,
    pub instructions: Vec<solana_sdk::instruction::Instruction>,
    pub signers: Vec<Keypair>,
}

#[derive(Debug)]
pub struct SequenceFailure {
    pub seed: u64,
    pub step: usize,
    pub trace: Vec<String>,
    pub message: String,
}

impl std::fmt::Display for SequenceFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "invariant failed at step {} (seed {}): {}\ntrace:\n  {}",
            self.step,
            self.seed,
            self.message,
            self.trace.join("\n  ")
        )
    }
}

impl std::error::Error for SequenceFailure {}

pub struct SequenceFuzzer {
    pub seed: u64,
    pub max_steps: usize,
}

impl SequenceFuzzer {
    pub fn new(seed: u64, max_steps: usize) -> Self {
        Self { seed, max_steps }
    }

    pub fn run<G, I>(
        &self,
        env: &mut FuzzEnv,
        mut generate: G,
        mut invariant: I,
    ) -> Result<(), SequenceFailure>
    where
        G: FnMut(&mut FuzzEnv, &mut StdRng, usize) -> Option<GeneratedStep>,
        I: FnMut(&FuzzEnv, usize) -> Result<(), String>,
    {
        self.run_stateful(
            env,
            (),
            |_, env, rng, step| generate(env, rng, step),
            |_, env, step| invariant(env, step),
        )
        .map(|_| ())
    }

    pub fn run_stateful<S, G, I>(
        &self,
        env: &mut FuzzEnv,
        mut state: S,
        mut generate: G,
        mut invariant: I,
    ) -> Result<S, SequenceFailure>
    where
        G: FnMut(&mut S, &mut FuzzEnv, &mut StdRng, usize) -> Option<GeneratedStep>,
        I: FnMut(&S, &FuzzEnv, usize) -> Result<(), String>,
    {
        let mut rng = StdRng::seed_from_u64(self.seed);
        let mut trace = Vec::new();

        for step in 0..self.max_steps {
            let Some(generated) = generate(&mut state, env, &mut rng, step) else {
                break;
            };
            trace.push(generated.label.clone());

            let signer_refs: Vec<&Keypair> = generated.signers.iter().collect();
            let outcome: TxOutcome = env.execute(&generated.instructions, &signer_refs);
            if outcome.failed() {
                return Err(SequenceFailure {
                    seed: self.seed,
                    step,
                    trace,
                    message: format!("transaction failed: {:?}", outcome.as_ref().err()),
                });
            }

            if let Err(message) = invariant(&state, env, step) {
                return Err(SequenceFailure {
                    seed: self.seed,
                    step,
                    trace,
                    message,
                });
            }
        }
        Ok(state)
    }
}
