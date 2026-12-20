use solana_sdk::{
    account::Account,
    instruction::{AccountMeta, Instruction, InstructionError},
    pubkey::Pubkey,
    signature::Keypair,
    signer::Signer,
    transaction::TransactionError,
};

use crate::env::{FuzzEnv, TxOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdversarialKind {
    OnCurveForPda,
    NonCanonicalBump,
    DuplicateMutable,
    WrongOwner,
    MissingSigner,
    MissingWritable,
    Uninitialized,
    ClosedAccount,
}

impl AdversarialKind {
    /// Errors matching Steel's `AccountInfoValidation` helpers in
    /// `lib/src/account/validation.rs`. `ClosedAccount` is within-transaction
    /// only and has no suite expectation.
    pub fn expected_error(self) -> Option<InstructionError> {
        match self {
            Self::OnCurveForPda | Self::NonCanonicalBump => Some(InstructionError::InvalidSeeds),
            Self::WrongOwner => Some(InstructionError::InvalidAccountOwner),
            Self::MissingSigner => Some(InstructionError::MissingRequiredSignature),
            Self::MissingWritable => Some(InstructionError::Immutable),
            Self::Uninitialized => Some(InstructionError::InvalidAccountData),
            Self::ClosedAccount | Self::DuplicateMutable => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PdaTarget {
    pub account_index: usize,
    pub program_id: Pubkey,
    pub seeds_prefix: Vec<Vec<u8>>,
}

#[derive(Debug)]
pub struct AdversarialMutation {
    pub kind: AdversarialKind,
    pub instruction: Instruction,
    pub extra_signers: Vec<Keypair>,
    pub account_overrides: Vec<(Pubkey, Account)>,
}

impl AdversarialMutation {
    pub fn label(&self) -> &'static str {
        match self.kind {
            AdversarialKind::OnCurveForPda => "on-curve keypair substituted for PDA",
            AdversarialKind::NonCanonicalBump => "non-canonical PDA bump",
            AdversarialKind::DuplicateMutable => "duplicate mutable account",
            AdversarialKind::WrongOwner => "wrong account owner",
            AdversarialKind::MissingSigner => "missing signer flag",
            AdversarialKind::MissingWritable => "missing writable flag",
            AdversarialKind::Uninitialized => "uninitialized account",
            AdversarialKind::ClosedAccount => "closed (0-lamport) account",
        }
    }
}

pub struct AdversarialSuite;

impl AdversarialSuite {
    pub fn on_curve_for_pda(
        env: &FuzzEnv,
        ix: &Instruction,
        account_index: usize,
    ) -> Option<AdversarialMutation> {
        let original = ix.accounts.get(account_index)?.pubkey;
        let live = env.get_account(&original)?;
        let substitute = Keypair::new();
        let substitute_pubkey = substitute.pubkey();
        let mut instruction = ix.clone();
        let meta = &mut instruction.accounts[account_index];
        let is_writable = meta.is_writable;
        *meta = if is_writable {
            AccountMeta::new(substitute_pubkey, true)
        } else {
            AccountMeta::new_readonly(substitute_pubkey, true)
        };
        Some(AdversarialMutation {
            kind: AdversarialKind::OnCurveForPda,
            instruction,
            extra_signers: vec![substitute],
            account_overrides: vec![(substitute_pubkey, live)],
        })
    }

    pub fn non_canonical_bump(
        env: &FuzzEnv,
        ix: &Instruction,
        target: &PdaTarget,
    ) -> Option<AdversarialMutation> {
        let (canonical, canonical_bump) = Pubkey::find_program_address(
            &target
                .seeds_prefix
                .iter()
                .map(|s| s.as_slice())
                .collect::<Vec<_>>(),
            &target.program_id,
        );
        if ix.accounts.get(target.account_index)?.pubkey != canonical {
            return None;
        }
        let live = env.get_account(&canonical)?;

        let seed_refs: Vec<&[u8]> = target.seeds_prefix.iter().map(|s| s.as_slice()).collect();
        for bump in (0..canonical_bump).rev() {
            let mut seeds = seed_refs.clone();
            let bump_slice = [bump];
            seeds.push(&bump_slice);
            if let Ok(address) = Pubkey::create_program_address(&seeds, &target.program_id) {
                let mut instruction = ix.clone();
                let meta = &mut instruction.accounts[target.account_index];
                *meta = if meta.is_writable {
                    AccountMeta::new(address, meta.is_signer)
                } else {
                    AccountMeta::new_readonly(address, meta.is_signer)
                };
                return Some(AdversarialMutation {
                    kind: AdversarialKind::NonCanonicalBump,
                    instruction,
                    extra_signers: vec![],
                    account_overrides: vec![(address, live.clone())],
                });
            }
        }
        None
    }

    pub fn duplicate_mutable(
        ix: &Instruction,
        source_index: usize,
        target_index: usize,
    ) -> AdversarialMutation {
        let mut instruction = ix.clone();
        let source = instruction.accounts[source_index].clone();
        let target = &mut instruction.accounts[target_index];
        *target = if target.is_writable || source.is_writable {
            AccountMeta::new(source.pubkey, target.is_signer || source.is_signer)
        } else {
            AccountMeta::new_readonly(source.pubkey, target.is_signer || source.is_signer)
        };
        AdversarialMutation {
            kind: AdversarialKind::DuplicateMutable,
            instruction,
            extra_signers: vec![],
            account_overrides: vec![],
        }
    }

    pub fn wrong_owner_with(
        env: &FuzzEnv,
        ix: &Instruction,
        account_index: usize,
        owner: Pubkey,
    ) -> Option<AdversarialMutation> {
        let pubkey = ix.accounts.get(account_index)?.pubkey;
        let mut account = env.get_account(&pubkey)?;
        account.owner = owner;
        Some(AdversarialMutation {
            kind: AdversarialKind::WrongOwner,
            instruction: ix.clone(),
            extra_signers: vec![],
            account_overrides: vec![(pubkey, account)],
        })
    }

    pub fn wrong_owner(
        env: &FuzzEnv,
        ix: &Instruction,
        account_index: usize,
    ) -> Option<AdversarialMutation> {
        Self::wrong_owner_with(env, ix, account_index, Pubkey::new_unique())
    }

    pub fn missing_signer(ix: &Instruction, account_index: usize) -> AdversarialMutation {
        let mut instruction = ix.clone();
        let meta = &mut instruction.accounts[account_index];
        *meta = if meta.is_writable {
            AccountMeta::new(meta.pubkey, false)
        } else {
            AccountMeta::new_readonly(meta.pubkey, false)
        };
        AdversarialMutation {
            kind: AdversarialKind::MissingSigner,
            instruction,
            extra_signers: vec![],
            account_overrides: vec![],
        }
    }

    pub fn missing_writable(ix: &Instruction, account_index: usize) -> AdversarialMutation {
        let mut instruction = ix.clone();
        let meta = &mut instruction.accounts[account_index];
        *meta = AccountMeta::new_readonly(meta.pubkey, meta.is_signer);
        AdversarialMutation {
            kind: AdversarialKind::MissingWritable,
            instruction,
            extra_signers: vec![],
            account_overrides: vec![],
        }
    }

    pub fn uninitialized(
        env: &FuzzEnv,
        ix: &Instruction,
        account_index: usize,
    ) -> Option<AdversarialMutation> {
        let pubkey = ix.accounts.get(account_index)?.pubkey;
        let mut account = env.get_account(&pubkey)?;
        account.data.fill(0);
        Some(AdversarialMutation {
            kind: AdversarialKind::Uninitialized,
            instruction: ix.clone(),
            extra_signers: vec![],
            account_overrides: vec![(pubkey, account)],
        })
    }

    pub fn closed_account(
        env: &FuzzEnv,
        ix: &Instruction,
        account_index: usize,
    ) -> Option<AdversarialMutation> {
        let pubkey = ix.accounts.get(account_index)?.pubkey;
        let mut account = env.get_account(&pubkey)?;
        account.lamports = 0;
        Some(AdversarialMutation {
            kind: AdversarialKind::ClosedAccount,
            instruction: ix.clone(),
            extra_signers: vec![],
            account_overrides: vec![(pubkey, account)],
        })
    }

    pub fn for_pda(
        env: &FuzzEnv,
        ix: &Instruction,
        target: &PdaTarget,
    ) -> Vec<AdversarialMutation> {
        let mut cases = Vec::new();
        if let Some(case) = Self::on_curve_for_pda(env, ix, target.account_index) {
            cases.push(case);
        }
        if let Some(case) = Self::non_canonical_bump(env, ix, target) {
            cases.push(case);
        }
        if let Some(case) = Self::wrong_owner(env, ix, target.account_index) {
            cases.push(case);
        }
        if let Some(case) = Self::uninitialized(env, ix, target.account_index) {
            cases.push(case);
        }
        if ix.accounts[target.account_index].is_signer {
            cases.push(Self::missing_signer(ix, target.account_index));
        }
        if ix.accounts[target.account_index].is_writable {
            cases.push(Self::missing_writable(ix, target.account_index));
        }
        cases
    }
}

pub fn instruction_error(outcome: &TxOutcome) -> Option<InstructionError> {
    match outcome {
        Err(failed) => match &failed.err {
            TransactionError::InstructionError(_, err) => Some(err.clone()),
            _ => None,
        },
        Ok(_) => None,
    }
}

pub fn assert_all_rejected(
    env: &mut FuzzEnv,
    mutations: &[AdversarialMutation],
    signers: &[&Keypair],
) -> Result<(), String> {
    for mutation in mutations {
        let originals: Vec<(Pubkey, Option<Account>)> = mutation
            .account_overrides
            .iter()
            .map(|(pubkey, _)| (*pubkey, env.get_account(pubkey)))
            .collect();

        for (pubkey, account) in &mutation.account_overrides {
            env.set_account(*pubkey, account.clone());
        }

        let mut extra_refs: Vec<&Keypair> = mutation.extra_signers.iter().collect();
        let mut all_signers = signers.to_vec();
        all_signers.append(&mut extra_refs);

        let outcome: TxOutcome =
            env.execute_instruction(mutation.instruction.clone(), &all_signers);

        for (pubkey, original) in originals {
            match original {
                Some(account) => env.set_account(pubkey, account),
                None => env.set_account(pubkey, FuzzEnv::closed_account()),
            }
        }

        if outcome.is_ok() {
            return Err(format!(
                "adversarial mutation succeeded (expected reject): {}",
                mutation.label()
            ));
        }

        if let Some(expected) = mutation.kind.expected_error() {
            let actual = instruction_error(&outcome);
            if actual.as_ref() != Some(&expected) {
                return Err(format!(
                    "adversarial mutation {} returned {:?}, expected InstructionError::{:?}",
                    mutation.label(),
                    actual,
                    expected
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use solana_sdk::pubkey::Pubkey;

    fn sample_ix(program_id: Pubkey, pda: Pubkey, authority: Pubkey) -> Instruction {
        Instruction {
            program_id,
            accounts: vec![
                AccountMeta::new_readonly(authority, true),
                AccountMeta::new(pda, false),
                AccountMeta::new(Pubkey::new_unique(), false),
            ],
            data: vec![1, 2, 3],
        }
    }

    #[test]
    fn on_curve_replaces_pda_with_keypair() {
        let mut env = FuzzEnv::new();
        let program_id = Pubkey::new_unique();
        let (pda, _) = env.create_pda_account(&program_id, &[b"vault"], 8, 0);
        let live = env.get_account(&pda).unwrap();
        let authority = Pubkey::new_unique();
        let ix = sample_ix(program_id, pda, authority);
        let mutation = AdversarialSuite::on_curve_for_pda(&env, &ix, 1).unwrap();
        assert_eq!(mutation.kind, AdversarialKind::OnCurveForPda);
        assert_ne!(mutation.instruction.accounts[1].pubkey, pda);
        assert!(mutation.instruction.accounts[1].is_signer);
        assert_eq!(mutation.extra_signers.len(), 1);
        assert_eq!(
            mutation.instruction.accounts[1].pubkey,
            mutation.extra_signers[0].pubkey()
        );
        assert_eq!(mutation.account_overrides[0].1.data, live.data);
        assert_eq!(mutation.account_overrides[0].1.owner, program_id);
    }

    #[test]
    fn non_canonical_bump_copies_live_account_data() {
        let mut env = FuzzEnv::new();
        let program_id = Pubkey::new_unique();
        let (pda, _) = env.create_pda_account(&program_id, &[b"vault"], 8, 0);
        let live = env.get_account(&pda).unwrap();
        let ix = sample_ix(program_id, pda, Pubkey::new_unique());
        let target = PdaTarget {
            account_index: 1,
            program_id,
            seeds_prefix: vec![b"vault".to_vec()],
        };
        let mutation = AdversarialSuite::non_canonical_bump(&env, &ix, &target).expect("bump");
        assert_eq!(mutation.kind, AdversarialKind::NonCanonicalBump);
        assert_ne!(mutation.instruction.accounts[1].pubkey, pda);
        assert_eq!(mutation.account_overrides[0].1.data, live.data);
        assert_eq!(mutation.account_overrides[0].1.owner, live.owner);
    }

    #[test]
    fn duplicate_mutable_aliases_accounts() {
        let program_id = Pubkey::new_unique();
        let a = Pubkey::new_unique();
        let b = Pubkey::new_unique();
        let ix = Instruction {
            program_id,
            accounts: vec![AccountMeta::new(a, false), AccountMeta::new(b, false)],
            data: vec![],
        };
        let mutation = AdversarialSuite::duplicate_mutable(&ix, 0, 1);
        assert_eq!(mutation.kind, AdversarialKind::DuplicateMutable);
        assert_eq!(mutation.instruction.accounts[0].pubkey, a);
        assert_eq!(mutation.instruction.accounts[1].pubkey, a);
        assert!(mutation.instruction.accounts[1].is_writable);
    }

    #[test]
    fn flag_stripping_clears_signer_and_writable() {
        let program_id = Pubkey::new_unique();
        let key = Pubkey::new_unique();
        let ix = Instruction {
            program_id,
            accounts: vec![AccountMeta::new(key, true)],
            data: vec![],
        };
        let no_signer = AdversarialSuite::missing_signer(&ix, 0);
        assert!(!no_signer.instruction.accounts[0].is_signer);
        assert!(no_signer.instruction.accounts[0].is_writable);

        let no_writable = AdversarialSuite::missing_writable(&ix, 0);
        assert!(no_writable.instruction.accounts[0].is_signer);
        assert!(!no_writable.instruction.accounts[0].is_writable);
    }

    #[test]
    fn uninitialized_zeros_program_owned_data() {
        let mut env = FuzzEnv::new();
        let program_id = Pubkey::new_unique();
        let (pda, _) = env.create_pda_account(&program_id, &[b"vault"], 8, 0);
        let before = env.get_account(&pda).unwrap();
        assert_eq!(before.data[0], 1);
        let ix = sample_ix(program_id, pda, Pubkey::new_unique());
        let mutation = AdversarialSuite::uninitialized(&env, &ix, 1).unwrap();
        assert_eq!(mutation.kind, AdversarialKind::Uninitialized);
        assert_eq!(mutation.account_overrides[0].1.owner, program_id);
        assert_eq!(mutation.account_overrides[0].1.lamports, before.lamports);
        assert!(mutation.account_overrides[0].1.data.iter().all(|&b| b == 0));
    }

    #[test]
    fn closed_account_zeros_only_lamports() {
        let mut env = FuzzEnv::new();
        let program_id = Pubkey::new_unique();
        let (pda, _) = env.create_pda_account(&program_id, &[b"vault"], 8, 0);
        let before = env.get_account(&pda).unwrap();
        let ix = sample_ix(program_id, pda, Pubkey::new_unique());
        let mutation = AdversarialSuite::closed_account(&env, &ix, 1).unwrap();
        assert_eq!(mutation.kind, AdversarialKind::ClosedAccount);
        assert_eq!(mutation.kind.expected_error(), None);
        assert_eq!(mutation.account_overrides[0].1.lamports, 0);
        assert_eq!(mutation.account_overrides[0].1.owner, before.owner);
        assert_eq!(mutation.account_overrides[0].1.data, before.data);
    }

    #[test]
    fn wrong_owner_changes_only_owner() {
        let mut env = FuzzEnv::new();
        let program_id = Pubkey::new_unique();
        let (pda, _) = env.create_pda_account(&program_id, &[b"vault"], 8, 0);
        let before = env.get_account(&pda).unwrap();
        let foreign = Pubkey::new_unique();
        let ix = sample_ix(program_id, pda, Pubkey::new_unique());
        let mutation = AdversarialSuite::wrong_owner_with(&env, &ix, 1, foreign).unwrap();
        assert_eq!(mutation.account_overrides[0].1.owner, foreign);
        assert_eq!(mutation.account_overrides[0].1.data, before.data);
        assert_eq!(mutation.account_overrides[0].1.lamports, before.lamports);
    }

    #[test]
    fn expected_errors_match_steel_account_info_validation() {
        use solana_program::{
            account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey,
        };
        use steel::{AccountInfoValidation, Discriminator};

        fn to_ix(err: ProgramError) -> InstructionError {
            match err {
                ProgramError::InvalidAccountOwner => InstructionError::InvalidAccountOwner,
                ProgramError::Immutable => InstructionError::Immutable,
                ProgramError::InvalidAccountData => InstructionError::InvalidAccountData,
                ProgramError::InvalidSeeds => InstructionError::InvalidSeeds,
                ProgramError::MissingRequiredSignature => {
                    InstructionError::MissingRequiredSignature
                }
                other => panic!("unexpected ProgramError from Steel validation: {other:?}"),
            }
        }

        struct Counter;
        impl Discriminator for Counter {
            fn discriminator() -> u8 {
                1
            }
        }

        let program = Pubkey::new_unique();
        let key = Pubkey::new_unique();
        let foreign = Pubkey::new_unique();

        let mut lamports = 1u64;
        let mut data = [0u8; 9];
        let wrong_owner = AccountInfo::new(
            &key,
            false,
            true,
            &mut lamports,
            &mut data,
            &foreign,
            false,
            0,
        );
        assert_eq!(
            to_ix(wrong_owner.has_owner(&program).unwrap_err()),
            AdversarialKind::WrongOwner.expected_error().unwrap()
        );

        let mut lamports = 1u64;
        let mut data = [0u8; 9];
        let not_writable = AccountInfo::new(
            &key,
            false,
            false,
            &mut lamports,
            &mut data,
            &program,
            false,
            0,
        );
        assert_eq!(
            to_ix(not_writable.is_writable().unwrap_err()),
            AdversarialKind::MissingWritable.expected_error().unwrap()
        );

        let mut lamports = 1u64;
        let mut data = [0u8; 9];
        let uninit = AccountInfo::new(
            &key,
            false,
            true,
            &mut lamports,
            &mut data,
            &program,
            false,
            0,
        );
        assert_eq!(
            to_ix(uninit.is_type::<Counter>(&program).unwrap_err()),
            AdversarialKind::Uninitialized.expected_error().unwrap()
        );

        let mut lamports = 1u64;
        let mut data = [1u8; 9];
        let not_signer = AccountInfo::new(
            &key,
            false,
            true,
            &mut lamports,
            &mut data,
            &program,
            false,
            0,
        );
        assert_eq!(
            to_ix(not_signer.is_signer().unwrap_err()),
            AdversarialKind::MissingSigner.expected_error().unwrap()
        );

        let mut lamports = 1u64;
        let mut data = [1u8; 9];
        let wrong_seeds = AccountInfo::new(
            &key,
            false,
            true,
            &mut lamports,
            &mut data,
            &program,
            false,
            0,
        );
        assert_eq!(
            to_ix(wrong_seeds.has_seeds(&[b"vault"], &program).unwrap_err()),
            AdversarialKind::OnCurveForPda.expected_error().unwrap()
        );
        assert_eq!(
            AdversarialKind::OnCurveForPda.expected_error(),
            AdversarialKind::NonCanonicalBump.expected_error()
        );
    }
}
