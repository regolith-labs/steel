#![allow(dead_code)]
//! Regression tests for the 2026-12-03 security report.
//! These run on the host. Solana CPIs return success off-chain, so instruction
//! bugs are checked by inspecting the built `Instruction`.

use solana_program::{
    account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey, system_program,
};

use crate::{
    AccountInfoValidation, AsAccount, CloseAccount, Discriminator, LamportTransfer, Pod, Zeroable,
};

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, crate::IntoPrimitive, crate::TryFromPrimitive)]
enum RegressAccount {
    RegressCounter = 1,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct RegressCounter {
    value: u64,
}

crate::account!(RegressAccount, RegressCounter);

struct OwnedAccount {
    key: Pubkey,
    owner: Pubkey,
    lamports: u64,
    data: Vec<u8>,
}

impl OwnedAccount {
    fn new(owner: Pubkey, data: Vec<u8>) -> Self {
        Self {
            key: Pubkey::new_unique(),
            owner,
            lamports: 1_000_000,
            data,
        }
    }

    fn with_key(key: Pubkey, owner: Pubkey, data: Vec<u8>) -> Self {
        Self {
            key,
            owner,
            lamports: 1_000_000,
            data,
        }
    }

    fn info(&mut self, writable: bool) -> AccountInfo<'_> {
        AccountInfo::new(
            &self.key,
            false,
            writable,
            &mut self.lamports,
            &mut self.data,
            &self.owner,
            false,
            0,
        )
    }
}

fn counter_data(value: u64) -> Vec<u8> {
    let mut data = vec![0u8; 8 + std::mem::size_of::<RegressCounter>()];
    data[0] = RegressCounter::discriminator();
    data[8..].copy_from_slice(&value.to_le_bytes());
    data
}

#[test]
fn duplicate_mutable_account_is_rejected() {
    let program = Pubkey::new_unique();
    let mut owned = OwnedAccount::new(program, counter_data(5));
    let info = owned.info(true);
    // Same address passed twice shares the data RefCell.
    let alias = info.clone();

    let first = info.as_account_mut::<RegressCounter>(&program).unwrap();
    let second = alias.as_account_mut::<RegressCounter>(&program);
    assert_eq!(second.err(), Some(ProgramError::AccountBorrowFailed));
    assert_eq!(first.value, 5);
}

#[test]
fn mutable_borrow_can_be_taken_again_after_drop() {
    let program = Pubkey::new_unique();
    let mut owned = OwnedAccount::new(program, counter_data(5));
    let info = owned.info(true);
    {
        let mut counter = info.as_account_mut::<RegressCounter>(&program).unwrap();
        counter.value = 9;
    }
    let counter = info.as_account::<RegressCounter>(&program).unwrap();
    assert_eq!(counter.value, 9);
}

#[test]
fn ore_style_assert_chain_keeps_the_borrow() {
    // Mirrors regolith-labs/ore: `let miner = info.as_account_mut()?.assert_mut(...)?`
    // then field writes. The guard must survive the chain.
    let program = Pubkey::new_unique();
    let mut board_owned = OwnedAccount::new(program, counter_data(3));
    let mut round_owned = OwnedAccount::new(program, counter_data(3));
    let board_info = board_owned.info(true);
    let round_info = round_owned.info(true);

    let board = board_info
        .as_account_mut::<RegressCounter>(&program)
        .unwrap()
        .assert_mut(|c| c.value < 100)
        .unwrap();
    let mut round = round_info
        .as_account_mut::<RegressCounter>(&program)
        .unwrap()
        .assert_mut(|c| c.value == board.value)
        .unwrap()
        .assert_mut(|c| c.value > 0)
        .unwrap();
    round.value += 1;
    assert_eq!(round.value, 4);
    assert_eq!(board.value, 3);
}

#[test]
fn close_while_account_is_borrowed_does_not_move_lamports() {
    let program = Pubkey::new_unique();
    let mut owned = OwnedAccount::new(program, counter_data(7));
    let mut dest = OwnedAccount::new(system_program::ID, vec![]);
    let info = owned.info(true);
    let dest_info = dest.info(true);
    let guard = info.as_account_mut::<RegressCounter>(&program).unwrap();
    let err = info.close(&dest_info);
    assert_eq!(err.err(), Some(ProgramError::AccountBorrowFailed));
    assert_eq!(guard.value, 7);
    assert_eq!(info.lamports(), 1_000_000);
    assert_eq!(dest_info.lamports(), 1_000_000);
}

#[test]
fn is_type_on_empty_account_returns_error() {
    let program = Pubkey::new_unique();
    let mut owned = OwnedAccount::new(program, vec![]);
    let info = owned.info(false);
    let err = info.is_type::<RegressCounter>(&program);
    assert_eq!(err.err(), Some(ProgramError::InvalidAccountData));
}

#[test]
fn is_writable_reports_immutable() {
    let program = Pubkey::new_unique();
    let mut owned = OwnedAccount::new(program, vec![0]);
    let info = owned.info(false);
    let err = info.is_writable();
    assert_eq!(err.err(), Some(ProgramError::Immutable));
}

#[test]
#[should_panic(expected = "LamportTransfer::send underflow")]
fn send_rejects_wrapping_underflow() {
    let program = Pubkey::new_unique();
    let mut from = OwnedAccount::new(program, vec![]);
    from.lamports = 100;
    let mut to = OwnedAccount::new(program, vec![]);
    to.lamports = 50;
    let from_info = from.info(true);
    let to_info = to.info(true);
    // 2^64 - 50. Wrapping subtraction moves 50 lamports from `to` to `from`.
    from_info.send(u64::MAX - 49, &to_info);
}

#[test]
fn wrong_bump_is_rejected_for_canonical_pda() {
    let program = Pubkey::new_unique();
    let seeds: &[&[u8]] = &[b"vault"];
    let (pda, bump) = Pubkey::find_program_address(seeds, &program);
    let mut target = OwnedAccount::with_key(pda, system_program::ID, vec![]);
    target.lamports = 0;
    let mut payer = OwnedAccount::new(system_program::ID, vec![]);
    let mut system = OwnedAccount::with_key(system_program::ID, system_program::ID, vec![]);
    let target_info = target.info(true);
    let payer_info = payer.info(true);
    let system_info = system.info(false);

    let wrong = bump.wrapping_add(1);
    let err = crate::allocate_account_with_bump(
        &target_info,
        &system_info,
        &payer_info,
        16,
        &program,
        seeds,
        wrong,
    );
    assert_eq!(err.err(), Some(ProgramError::InvalidSeeds));
}

#[cfg(feature = "spl")]
mod spl_regressions {
    use super::OwnedAccount;
    use solana_program::{
        program_error::ProgramError, program_option::COption, program_pack::Pack, pubkey::Pubkey,
    };

    use crate::spl::{approve_checked_instruction, initialize_multisig_instruction};
    use crate::{AccountValidation, AsSpl};

    fn pack_token_account(owner: Pubkey, amount: u64) -> Vec<u8> {
        let mut raw = vec![0u8; spl_token_2022::state::Account::LEN];
        let account = spl_token_2022::state::Account {
            mint: Pubkey::new_unique(),
            owner,
            amount,
            delegate: COption::None,
            state: spl_token_2022::state::AccountState::Initialized,
            is_native: COption::None,
            delegated_amount: 0,
            close_authority: COption::None,
        };
        account.pack_into_slice(&mut raw);
        raw
    }

    #[test]
    fn token2022_multisig_is_not_a_token_account() {
        let mut raw = vec![0u8; spl_token_2022::state::Multisig::LEN];
        let multisig = spl_token_2022::state::Multisig {
            m: 1,
            n: 1,
            is_initialized: true,
            signers: [Pubkey::new_unique(); 11],
        };
        multisig.pack_into_slice(&mut raw);

        let mut owned = OwnedAccount::new(spl_token_2022::ID, raw);
        let info = owned.info(false);
        let err = info.as_token_account();
        assert_eq!(err.err(), Some(ProgramError::InvalidAccountData));
    }

    #[test]
    fn token2022_account_still_unpacks() {
        let owner = Pubkey::new_unique();
        let mut owned = OwnedAccount::new(spl_token_2022::ID, pack_token_account(owner, 99));
        let info = owned.info(false);
        let account = info.as_token_account().unwrap();
        assert_eq!(account.owner(), owner);
        assert_eq!(account.amount(), 99);
    }

    #[test]
    fn plain_token2022_mint_still_unpacks() {
        let mut raw = vec![0u8; spl_token_2022::state::Mint::LEN];
        let mint = spl_token_2022::state::Mint {
            mint_authority: COption::None,
            supply: 10,
            decimals: 6,
            is_initialized: true,
            freeze_authority: COption::None,
        };
        mint.pack_into_slice(&mut raw);
        let mut owned = OwnedAccount::new(spl_token_2022::ID, raw);
        let info = owned.info(false);
        let mint = info.as_mint().unwrap();
        assert_eq!(mint.supply(), 10);
        assert_eq!(mint.decimals(), 6);
    }

    #[test]
    fn associated_token_account_rejects_reassigned_owner() {
        let wallet = Pubkey::new_unique();
        let mint = Pubkey::new_unique();
        let ata = spl_associated_token_account::get_associated_token_address_with_program_id(
            &wallet,
            &mint,
            &spl_token::ID,
        );
        let other = Pubkey::new_unique();
        let mut owned = OwnedAccount::with_key(ata, spl_token::ID, pack_token_account(other, 1));
        let info = owned.info(false);
        let err = info.as_associated_token_account(&wallet, &mint);
        assert_eq!(err.err(), Some(ProgramError::InvalidAccountData));
    }

    #[test]
    fn associated_token_account_accepts_matching_owner() {
        let wallet = Pubkey::new_unique();
        let mint = Pubkey::new_unique();
        let ata = spl_associated_token_account::get_associated_token_address_with_program_id(
            &wallet,
            &mint,
            &spl_token::ID,
        );
        let mut owned = OwnedAccount::with_key(ata, spl_token::ID, pack_token_account(wallet, 4));
        let info = owned.info(false);
        let account = info.as_associated_token_account(&wallet, &mint).unwrap();
        assert_eq!(account.amount(), 4);
    }

    #[test]
    fn mint_assert_mut_returns_error() {
        let mut raw = vec![0u8; spl_token::state::Mint::LEN];
        let mint = spl_token::state::Mint {
            mint_authority: COption::None,
            supply: 1,
            decimals: 0,
            is_initialized: true,
            freeze_authority: COption::None,
        };
        mint.pack_into_slice(&mut raw);
        let mut owned = OwnedAccount::new(spl_token::ID, raw);
        let info = owned.info(false);
        let mut decoded = info.as_mint().unwrap();
        let err = decoded.assert_mut(|_| true);
        assert_eq!(err.err(), Some(ProgramError::InvalidArgument));
    }

    #[test]
    fn approve_checked_instruction_is_checked_and_ordered() {
        let source_key = Pubkey::new_unique();
        let mint_key = Pubkey::new_unique();
        let delegate_key = Pubkey::new_unique();
        let authority_key = Pubkey::new_unique();
        let mut source = OwnedAccount::with_key(source_key, spl_token_2022::ID, vec![0]);
        let mut mint = OwnedAccount::with_key(mint_key, spl_token_2022::ID, vec![0]);
        let mut delegate = OwnedAccount::with_key(delegate_key, spl_token_2022::ID, vec![0]);
        let mut authority = OwnedAccount::with_key(authority_key, spl_token_2022::ID, vec![0]);
        let mut program = OwnedAccount::with_key(spl_token_2022::ID, spl_token_2022::ID, vec![0]);
        let ix = approve_checked_instruction(
            &source.info(true),
            &mint.info(false),
            &delegate.info(false),
            &authority.info(false),
            &program.info(false),
            10,
            6,
        )
        .unwrap();
        assert_eq!(ix.program_id, spl_token_2022::ID);
        assert_eq!(ix.data[0], 13, "ApproveChecked discriminant");
        assert_eq!(ix.accounts[0].pubkey, source_key);
        assert_eq!(ix.accounts[1].pubkey, mint_key);
        assert_eq!(ix.accounts[2].pubkey, delegate_key);
        assert_eq!(ix.accounts[3].pubkey, authority_key);
        // spl-token marks the owner meta unsigned when an explicit signer list
        // is passed, then adds that signer. The owner is not the delegate.
        assert_eq!(ix.accounts[4].pubkey, authority_key);
        assert!(ix.accounts[4].is_signer);
        assert_ne!(ix.accounts[3].pubkey, delegate_key);
    }

    #[test]
    fn initialize_multisig_includes_multisig_and_skips_rent() {
        let multisig_key = Pubkey::new_unique();
        let signer_key = Pubkey::new_unique();
        let mut multisig = OwnedAccount::with_key(multisig_key, spl_token_2022::ID, vec![0]);
        let mut signer = OwnedAccount::with_key(signer_key, spl_token_2022::ID, vec![0]);
        let mut program = OwnedAccount::with_key(spl_token_2022::ID, spl_token_2022::ID, vec![0]);
        let ix = initialize_multisig_instruction(
            &multisig.info(true),
            &signer.info(false),
            &program.info(false),
            1,
        )
        .unwrap();
        assert_eq!(ix.program_id, spl_token_2022::ID);
        assert_eq!(ix.data[0], 19, "InitializeMultisig2 discriminant");
        assert_eq!(ix.accounts[0].pubkey, multisig_key);
        assert_eq!(ix.accounts[1].pubkey, signer_key);
        assert!(ix
            .accounts
            .iter()
            .all(|meta| meta.pubkey != solana_program::sysvar::rent::ID));
    }
}
