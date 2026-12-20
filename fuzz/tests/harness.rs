use solana_program_runtime::declare_process_instruction;
use solana_sdk::{
    account::Account,
    instruction::{AccountMeta, Instruction, InstructionError},
    native_loader,
    pubkey::Pubkey,
    signature::Keypair,
    signer::Signer,
    system_instruction,
};
use steel_fuzz::{
    assert_all_rejected, AdversarialKind, AdversarialMutation, AdversarialSuite, FuzzEnv,
    PdaTarget, TxOutcome,
};

const PROGRAM_CU: u64 = 1_000;

declare_process_instruction!(ValidatingProgram, PROGRAM_CU, |invoke_context| {
    let transaction_context = &invoke_context.transaction_context;
    let instruction_context = transaction_context.get_current_instruction_context()?;
    let program_id = *instruction_context.get_last_program_key(transaction_context)?;

    let authority = instruction_context.try_borrow_instruction_account(transaction_context, 0)?;
    if !authority.is_signer() {
        return Err(InstructionError::MissingRequiredSignature);
    }
    drop(authority);

    let vault = instruction_context.try_borrow_instruction_account(transaction_context, 1)?;
    if !vault.is_writable() {
        return Err(InstructionError::ReadonlyDataModified);
    }
    if vault.get_owner() != &program_id {
        return Err(InstructionError::IncorrectProgramId);
    }
    let vault_key = *vault.get_key();
    let data_len = vault.get_data().len();
    drop(vault);

    let (expected, _bump) = Pubkey::find_program_address(&[b"vault"], &program_id);
    if vault_key != expected {
        return Err(InstructionError::InvalidSeeds);
    }
    if data_len == 0 {
        return Err(InstructionError::UninitializedAccount);
    }

    let mut vault = instruction_context.try_borrow_instruction_account(transaction_context, 1)?;
    let data = vault.get_data_mut()?;
    if let Some(byte) = data.first_mut() {
        *byte = byte.saturating_add(1);
    }
    Ok(())
});

fn add_validating_builtin(env: &mut FuzzEnv, program_id: Pubkey) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        env.svm_mut().add_builtin(program_id, ValidatingProgram::vm);
    }));
    env.set_account(
        program_id,
        Account {
            lamports: 1,
            data: b"steel-fuzz-validating".to_vec(),
            owner: native_loader::id(),
            executable: true,
            rent_epoch: 0,
        },
    );
}

fn setup_validating_env() -> (FuzzEnv, Pubkey, Pubkey, Keypair) {
    let mut env = FuzzEnv::new();
    let program_id = Pubkey::new_unique();
    add_validating_builtin(&mut env, program_id);
    let authority = Keypair::new();
    assert!(env.airdrop(&authority.pubkey(), 1_000_000).succeeded());
    let (vault, _) = env.create_pda_account(&program_id, &[b"vault"], 8, 0);
    (env, program_id, vault, authority)
}

fn valid_ix(program_id: Pubkey, authority: Pubkey, vault: Pubkey) -> Instruction {
    Instruction {
        program_id,
        accounts: vec![
            AccountMeta::new_readonly(authority, true),
            AccountMeta::new(vault, false),
        ],
        data: vec![],
    }
}

#[test]
fn fuzz_env_executes_system_transfer() {
    let mut env = FuzzEnv::new();
    let to = Keypair::new();
    let outcome = env.execute(
        &[system_instruction::transfer(
            &env.payer_pubkey(),
            &to.pubkey(),
            1_000,
        )],
        &[],
    );
    assert!(outcome.succeeded(), "{:?}", outcome.err());
    assert_eq!(env.get_account(&to.pubkey()).unwrap().lamports, 1_000);
}

#[test]
fn fuzz_env_warps_clock() {
    let mut env = FuzzEnv::new();
    env.warp_to_slot(42);
    assert_eq!(env.clock().slot, 42);
    env.advance_slots(8);
    assert_eq!(env.clock().slot, 50);
}

#[test]
fn fuzz_env_creates_mint_and_ata() {
    let mut env = FuzzEnv::new();
    let authority = env.payer_pubkey();
    let mint = env.create_mint(6, &authority);
    let ata = env.create_ata(&mint.pubkey(), &authority);
    let ata_account = env.get_account(&ata).expect("ata");
    assert_eq!(ata_account.owner, spl_token::id());
}

#[test]
fn validating_program_accepts_canonical_accounts() {
    let (mut env, program_id, vault, authority) = setup_validating_env();
    let outcome = env.execute_instruction(
        valid_ix(program_id, authority.pubkey(), vault),
        &[&authority],
    );
    assert!(outcome.succeeded(), "{:?}", outcome.err());
    assert_eq!(env.get_account(&vault).unwrap().data[0], 1);
}

#[test]
fn adversarial_suite_rejects_pda_attacks() {
    let (mut env, program_id, vault, authority) = setup_validating_env();
    let ix = valid_ix(program_id, authority.pubkey(), vault);
    let target = PdaTarget {
        account_index: 1,
        program_id,
        seeds_prefix: vec![b"vault".to_vec()],
    };

    let mut cases = AdversarialSuite::for_pda(&ix, &target);
    cases.push(AdversarialSuite::missing_signer(&ix, 0));

    assert_all_rejected(&mut env, &cases, &[&authority]).expect("all adversarial cases must fail");
}

#[test]
fn duplicate_mutable_aliases_accounts_in_instruction() {
    let (mut env, program_id, vault, authority) = setup_validating_env();
    let other = Keypair::new();
    env.set_account(
        other.pubkey(),
        Account {
            lamports: 1_000_000,
            data: vec![0; 8],
            owner: program_id,
            executable: false,
            rent_epoch: 0,
        },
    );

    let ix = Instruction {
        program_id,
        accounts: vec![
            AccountMeta::new_readonly(authority.pubkey(), true),
            AccountMeta::new(vault, false),
            AccountMeta::new(other.pubkey(), false),
        ],
        data: vec![],
    };

    let mutation = AdversarialSuite::duplicate_mutable(&ix, 1, 2);
    assert_eq!(mutation.kind, AdversarialKind::DuplicateMutable);
    assert_eq!(
        mutation.instruction.accounts[1].pubkey,
        mutation.instruction.accounts[2].pubkey
    );

    let outcome: TxOutcome = env.execute_instruction(mutation.instruction, &[&authority]);
    assert!(
        outcome.succeeded() || outcome.failed(),
        "harness must return a structured outcome"
    );
}

#[test]
fn assert_all_rejected_catches_success() {
    let mut env = FuzzEnv::new();
    let to = Keypair::new();
    let ix = system_instruction::transfer(&env.payer_pubkey(), &to.pubkey(), 10);
    let mutation = AdversarialMutation {
        kind: AdversarialKind::MissingSigner,
        instruction: ix,
        extra_signers: vec![],
        account_overrides: vec![],
    };
    let err = assert_all_rejected(&mut env, &[mutation], &[]).expect_err("should succeed");
    assert!(err.contains("succeeded"), "{err}");
}

#[test]
fn missing_signer_on_transfer_is_rejected() {
    let mut env = FuzzEnv::new();
    let from = Keypair::new();
    let to = Keypair::new();
    env.airdrop(&from.pubkey(), 1_000_000);
    let ix = system_instruction::transfer(&from.pubkey(), &to.pubkey(), 10);
    let mutation = AdversarialSuite::missing_signer(&ix, 0);
    assert_all_rejected(&mut env, &[mutation], &[&from]).expect("missing signer must fail");
}
