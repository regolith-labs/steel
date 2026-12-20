use proptest::prelude::*;
use solana_sdk::{
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
};
use steel_fuzz::{AdversarialKind, AdversarialSuite};

fn ix_with_accounts(n: usize) -> Instruction {
    let program_id = Pubkey::new_unique();
    Instruction {
        program_id,
        accounts: (0..n)
            .map(|i| {
                if i % 2 == 0 {
                    AccountMeta::new(Pubkey::new_unique(), i == 0)
                } else {
                    AccountMeta::new_readonly(Pubkey::new_unique(), false)
                }
            })
            .collect(),
        data: vec![7],
    }
}

proptest! {
    #[test]
    fn missing_signer_never_keeps_signer_flag(index in 0usize..4) {
        let ix = ix_with_accounts(4);
        prop_assume!(ix.accounts[index].is_signer);
        let mutation = AdversarialSuite::missing_signer(&ix, index);
        prop_assert_eq!(mutation.kind, AdversarialKind::MissingSigner);
        prop_assert!(!mutation.instruction.accounts[index].is_signer);
        prop_assert_eq!(
            mutation.instruction.accounts[index].pubkey,
            ix.accounts[index].pubkey
        );
    }

    #[test]
    fn missing_writable_never_keeps_writable_flag(index in 0usize..4) {
        let ix = ix_with_accounts(4);
        prop_assume!(ix.accounts[index].is_writable);
        let mutation = AdversarialSuite::missing_writable(&ix, index);
        prop_assert_eq!(mutation.kind, AdversarialKind::MissingWritable);
        prop_assert!(!mutation.instruction.accounts[index].is_writable);
        prop_assert_eq!(
            mutation.instruction.accounts[index].is_signer,
            ix.accounts[index].is_signer
        );
    }

    #[test]
    fn duplicate_mutable_aliases_source_pubkey(
        source in 0usize..3,
        target in 0usize..3,
    ) {
        prop_assume!(source != target);
        let ix = ix_with_accounts(3);
        let mutation = AdversarialSuite::duplicate_mutable(&ix, source, target);
        prop_assert_eq!(mutation.kind, AdversarialKind::DuplicateMutable);
        prop_assert_eq!(
            mutation.instruction.accounts[target].pubkey,
            ix.accounts[source].pubkey
        );
    }
}
