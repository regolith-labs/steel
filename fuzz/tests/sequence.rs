use rand::Rng;
use solana_sdk::{pubkey::Pubkey, signature::Keypair, signer::Signer, system_instruction};
use steel_fuzz::{FuzzEnv, GeneratedStep, SequenceFuzzer};

#[test]
fn sequence_passes_when_invariants_hold() {
    let mut env = FuzzEnv::new();
    let recipients: Vec<Keypair> = (0..3).map(|_| Keypair::new()).collect();
    let fuzzer = SequenceFuzzer::new(7, 12);
    fuzzer
        .run(
            &mut env,
            |env, rng, step| {
                let idx = rng.gen_range(0..recipients.len());
                let to = recipients[idx].pubkey();
                Some(GeneratedStep {
                    label: format!("airdrop-{step}-to-{idx}"),
                    instructions: vec![system_instruction::transfer(&env.payer_pubkey(), &to, 100)],
                    signers: vec![],
                })
            },
            |env, _step| {
                for r in &recipients {
                    let lamports = env
                        .get_account(&r.pubkey())
                        .map(|a| a.lamports)
                        .unwrap_or(0);
                    if lamports > 10_000 {
                        return Err(format!("{} exceeded bound: {lamports}", r.pubkey()));
                    }
                }
                Ok(())
            },
        )
        .expect("invariants should hold");
}

#[test]
fn sequence_reports_seed_and_trace_on_invariant_failure() {
    let mut env = FuzzEnv::new();
    let sink = Keypair::new();

    let fuzzer = SequenceFuzzer::new(99, 8);
    let failure = fuzzer
        .run(
            &mut env,
            |env, _rng, step| {
                Some(GeneratedStep {
                    label: format!("pay-{step}"),
                    instructions: vec![system_instruction::transfer(
                        &env.payer_pubkey(),
                        &sink.pubkey(),
                        50,
                    )],
                    signers: vec![],
                })
            },
            |env, step| {
                let lamports = env
                    .get_account(&sink.pubkey())
                    .map(|a| a.lamports)
                    .unwrap_or(0);
                if lamports >= 150 {
                    return Err(format!("deliberate fail at step {step}, bal={lamports}"));
                }
                Ok(())
            },
        )
        .expect_err("must fail");

    assert_eq!(failure.seed, 99);
    assert!(failure.step >= 2, "step={}", failure.step);
    assert!(
        failure.trace.iter().any(|t| t.starts_with("pay-")),
        "{:?}",
        failure.trace
    );
    assert!(
        failure.message.contains("deliberate fail"),
        "{}",
        failure.message
    );
}

#[test]
fn stateful_runner_tracks_custom_state() {
    #[derive(Default)]
    struct State {
        paid: u64,
        last: Option<Pubkey>,
    }

    let mut env = FuzzEnv::new();
    let fuzzer = SequenceFuzzer::new(3, 5);
    let state = fuzzer
        .run_stateful(
            &mut env,
            State::default(),
            |_state, _env| {},
            |state, env, rng, step| {
                let to = Pubkey::new_unique();
                let amount = rng.gen_range(1..20);
                state.paid = state.paid.saturating_add(amount);
                state.last = Some(to);
                Some(GeneratedStep {
                    label: format!("state-pay-{step}"),
                    instructions: vec![system_instruction::transfer(
                        &env.payer_pubkey(),
                        &to,
                        amount,
                    )],
                    signers: vec![],
                })
            },
            |state, _env, _step| {
                if state.paid > 1_000 {
                    Err("paid too much".into())
                } else {
                    Ok(())
                }
            },
        )
        .expect("stateful run");

    assert!(state.paid > 0);
    assert!(state.last.is_some());
}
