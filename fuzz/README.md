# steel-fuzz

Dev-only LiteSVM helpers for Steel programs: adversarial account-validation cases and seeded multi-instruction invariant fuzzing. Add as a `[dev-dependencies]` crate only — never link it from on-chain code.

## Add the dependency

In your program workspace (path or git; pin the same Steel version you use):

```toml
[dev-dependencies]
steel-fuzz = { git = "https://github.com/regolith-labs/steel", package = "steel-fuzz" }
```

## Load a program and run a transaction

```rust
use steel_fuzz::{solana_sdk::pubkey::Pubkey, FuzzEnv};

let mut env = FuzzEnv::new();
let program_id = Pubkey::new_unique();
env.deploy_program_from_file(program_id, "target/deploy/my_program.so")
    .expect("load .so");

let ix = /* build a valid Instruction */;
let outcome = env.execute_instruction(ix, &[]);
assert!(outcome.is_ok(), "{:?}", outcome.as_ref().err());
```

`deploy_program(program_id, &bytes)` works the same with in-memory ELF bytes. `steel_fuzz` re-exports `solana_sdk` for convenience.

## Adversarial account suite

Mutators change **one** property of a live account (or instruction meta), then `assert_all_rejected` checks the expected `InstructionError` for each kind. Those errors match Steel's `AccountInfoValidation` helpers in `lib/src/account/validation.rs`.

| Kind | What changes | Expected error (Steel helper) |
|---|---|---|
| On-curve for PDA | account key → keypair (also marked signer); live data/owner copied onto it | `InvalidSeeds` (`has_seeds`) |
| Non-canonical bump | PDA address; live account data at the wrong bump | `InvalidSeeds` (`has_seeds`) |
| Wrong owner | owner only (foreign program, same data) | `InvalidAccountOwner` (`has_owner`) |
| Uninitialized | data zeroed, still program-owned | `InvalidAccountData` (`is_type`) |
| Missing signer | `is_signer` stripped | `MissingRequiredSignature` (`is_signer`) |
| Missing writable | `is_writable` stripped | `Immutable` (`is_writable`) |

`closed_account` remains as a standalone helper for within-transaction experiments (`expected_error() = None`); it is **not** part of `for_pda`, because Steel's `as_account` checks owner + discriminator (never lamports) and zero-lamport program-owned accounts are not persisted across transactions.

```rust
use steel_fuzz::{assert_all_rejected, AdversarialSuite, FuzzEnv, PdaTarget};

let mut env = FuzzEnv::new();
// deploy program, create funded PDA, build a *valid* `ix` ...

let target = PdaTarget {
    account_index: 1,
    program_id,
    seeds_prefix: vec![b"vault".to_vec()],
};
let cases = AdversarialSuite::for_pda(&env, &ix, &target);
assert_all_rejected(&mut env, &cases, &[&authority]).unwrap();
```

## Stateful sequence fuzzing

```rust
use steel_fuzz::{FuzzEnv, GeneratedStep, SequenceFuzzer};

let mut env = FuzzEnv::new();
let fuzzer = SequenceFuzzer::new(/* seed */ 42, /* max_steps */ 100);

fuzzer
    .run(
        &mut env,
        |env, rng, step| {
            Some(GeneratedStep {
                label: format!("step-{step}"),
                instructions: vec![/* random valid ix */],
                signers: vec![],
            })
        },
        |env, _step| {
            // return Err("...") on invariant violation
            Ok(())
        },
    )
    .unwrap_or_else(|fail| {
        panic!("reproduce with seed {}: {}", fail.seed, fail);
    });
```

On failure, `SequenceFailure` carries `seed`, `step`, and a step `trace` so you can re-run with the same seed.
