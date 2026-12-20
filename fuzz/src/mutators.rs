use solana_sdk::{
    account::Account,
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    signature::Keypair,
    signer::Signer,
    system_program,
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
    pub fn on_curve_for_pda(ix: &Instruction, account_index: usize) -> AdversarialMutation {
        let substitute = Keypair::new();
        let mut instruction = ix.clone();
        let meta = &mut instruction.accounts[account_index];
        let is_writable = meta.is_writable;
        *meta = if is_writable {
            AccountMeta::new(substitute.pubkey(), true)
        } else {
            AccountMeta::new_readonly(substitute.pubkey(), true)
        };
        AdversarialMutation {
            kind: AdversarialKind::OnCurveForPda,
            instruction,
            extra_signers: vec![substitute],
            account_overrides: vec![],
        }
    }

    pub fn non_canonical_bump(ix: &Instruction, target: &PdaTarget) -> Option<AdversarialMutation> {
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

        let seed_refs: Vec<&[u8]> = target.seeds_prefix.iter().map(|s| s.as_slice()).collect();
        for bump in (0..canonical_bump).rev() {
            let mut seeds = seed_refs.clone();
            let bump_slice = [bump];
            seeds.push(&bump_slice);
            if let Ok(address) = Pubkey::create_program_address(&seeds, &target.program_id) {
                if address != canonical {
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
                        account_overrides: vec![(
                            address,
                            Account {
                                lamports: 1_000_000,
                                data: vec![0; 8],
                                owner: target.program_id,
                                executable: false,
                                rent_epoch: 0,
                            },
                        )],
                    });
                }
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

    pub fn wrong_owner(
        ix: &Instruction,
        account_index: usize,
        data: Vec<u8>,
    ) -> AdversarialMutation {
        let pubkey = ix.accounts[account_index].pubkey;
        AdversarialMutation {
            kind: AdversarialKind::WrongOwner,
            instruction: ix.clone(),
            extra_signers: vec![],
            account_overrides: vec![(
                pubkey,
                Account {
                    lamports: 1_000_000,
                    data,
                    owner: system_program::id(),
                    executable: false,
                    rent_epoch: 0,
                },
            )],
        }
    }

    pub fn wrong_owner_with(
        ix: &Instruction,
        account_index: usize,
        owner: Pubkey,
        data: Vec<u8>,
        lamports: u64,
    ) -> AdversarialMutation {
        let pubkey = ix.accounts[account_index].pubkey;
        AdversarialMutation {
            kind: AdversarialKind::WrongOwner,
            instruction: ix.clone(),
            extra_signers: vec![],
            account_overrides: vec![(
                pubkey,
                Account {
                    lamports,
                    data,
                    owner,
                    executable: false,
                    rent_epoch: 0,
                },
            )],
        }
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

    pub fn uninitialized(ix: &Instruction, account_index: usize) -> AdversarialMutation {
        let pubkey = ix.accounts[account_index].pubkey;
        AdversarialMutation {
            kind: AdversarialKind::Uninitialized,
            instruction: ix.clone(),
            extra_signers: vec![],
            account_overrides: vec![(pubkey, FuzzEnv::uninitialized_account())],
        }
    }

    pub fn closed_account(ix: &Instruction, account_index: usize) -> AdversarialMutation {
        let pubkey = ix.accounts[account_index].pubkey;
        AdversarialMutation {
            kind: AdversarialKind::ClosedAccount,
            instruction: ix.clone(),
            extra_signers: vec![],
            account_overrides: vec![(pubkey, FuzzEnv::closed_account())],
        }
    }

    pub fn for_pda(ix: &Instruction, target: &PdaTarget) -> Vec<AdversarialMutation> {
        let mut cases = Vec::new();
        cases.push(Self::on_curve_for_pda(ix, target.account_index));
        if let Some(case) = Self::non_canonical_bump(ix, target) {
            cases.push(case);
        }
        cases.push(Self::wrong_owner(ix, target.account_index, vec![0; 8]));
        cases.push(Self::uninitialized(ix, target.account_index));
        cases.push(Self::closed_account(ix, target.account_index));
        if ix.accounts[target.account_index].is_signer {
            cases.push(Self::missing_signer(ix, target.account_index));
        }
        if ix.accounts[target.account_index].is_writable {
            cases.push(Self::missing_writable(ix, target.account_index));
        }
        cases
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
                None => env.set_account(pubkey, FuzzEnv::uninitialized_account()),
            }
        }

        if outcome.succeeded() {
            return Err(format!(
                "adversarial mutation succeeded (expected reject): {}",
                mutation.label()
            ));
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
        let program_id = Pubkey::new_unique();
        let (pda, _) = Pubkey::find_program_address(&[b"vault"], &program_id);
        let authority = Pubkey::new_unique();
        let ix = sample_ix(program_id, pda, authority);
        let mutation = AdversarialSuite::on_curve_for_pda(&ix, 1);
        assert_eq!(mutation.kind, AdversarialKind::OnCurveForPda);
        assert_ne!(mutation.instruction.accounts[1].pubkey, pda);
        assert!(mutation.instruction.accounts[1].is_signer);
        assert_eq!(mutation.extra_signers.len(), 1);
        assert_eq!(
            mutation.instruction.accounts[1].pubkey,
            mutation.extra_signers[0].pubkey()
        );
    }

    #[test]
    fn non_canonical_bump_differs_from_canonical() {
        let program_id = Pubkey::new_unique();
        let (pda, bump) = Pubkey::find_program_address(&[b"vault"], &program_id);
        let ix = sample_ix(program_id, pda, Pubkey::new_unique());
        let target = PdaTarget {
            account_index: 1,
            program_id,
            seeds_prefix: vec![b"vault".to_vec()],
        };
        let mutation = AdversarialSuite::non_canonical_bump(&ix, &target).expect("bump");
        assert_eq!(mutation.kind, AdversarialKind::NonCanonicalBump);
        assert_ne!(mutation.instruction.accounts[1].pubkey, pda);
        assert!(bump > 0 || mutation.instruction.accounts[1].pubkey != pda);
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
    fn uninitialized_and_closed_override_account_state() {
        let program_id = Pubkey::new_unique();
        let key = Pubkey::new_unique();
        let ix = Instruction {
            program_id,
            accounts: vec![AccountMeta::new(key, false)],
            data: vec![],
        };
        let uninit = AdversarialSuite::uninitialized(&ix, 0);
        assert_eq!(uninit.account_overrides[0].0, key);
        assert!(uninit.account_overrides[0].1.lamports > 0);
        assert!(uninit.account_overrides[0].1.data.is_empty());

        let closed = AdversarialSuite::closed_account(&ix, 0);
        assert_eq!(closed.account_overrides[0].1.owner, system_program::id());
        assert_eq!(closed.account_overrides[0].1.lamports, 0);
    }

    #[test]
    fn wrong_owner_sets_system_owner() {
        let program_id = Pubkey::new_unique();
        let key = Pubkey::new_unique();
        let ix = Instruction {
            program_id,
            accounts: vec![AccountMeta::new(key, false)],
            data: vec![],
        };
        let mutation = AdversarialSuite::wrong_owner(&ix, 0, vec![9, 9]);
        assert_eq!(mutation.account_overrides[0].1.owner, system_program::id());
        assert_eq!(mutation.account_overrides[0].1.data, vec![9, 9]);
    }
}
