use std::{
    cell::{Ref, RefMut},
    marker::PhantomData,
    ops::{Deref, DerefMut},
};

use bytemuck::Pod;
use solana_program::{account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey};

use crate::trace;

use super::{AccountDeserialize, Discriminator};

pub trait AccountInfoValidation {
    fn is_signer(&self) -> Result<&Self, ProgramError>;
    fn is_writable(&self) -> Result<&Self, ProgramError>;
    fn is_executable(&self) -> Result<&Self, ProgramError>;
    fn is_empty(&self) -> Result<&Self, ProgramError>;
    fn is_type<T: Discriminator>(&self, program_id: &Pubkey) -> Result<&Self, ProgramError>;
    fn is_program(&self, program_id: &Pubkey) -> Result<&Self, ProgramError>;
    fn is_sysvar(&self, sysvar_id: &Pubkey) -> Result<&Self, ProgramError>;
    fn has_address(&self, address: &Pubkey) -> Result<&Self, ProgramError>;
    fn has_owner(&self, program_id: &Pubkey) -> Result<&Self, ProgramError>;
    fn has_seeds(&self, seeds: &[&[u8]], program_id: &Pubkey) -> Result<&Self, ProgramError>;
}

impl AccountInfoValidation for AccountInfo<'_> {
    #[track_caller]
    fn is_empty(&self) -> Result<&Self, ProgramError> {
        if !self.data_is_empty() {
            return Err(trace(
                "Account already initialized",
                ProgramError::AccountAlreadyInitialized,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn is_executable(&self) -> Result<&Self, ProgramError> {
        if !self.executable {
            return Err(trace(
                "Account is not executable",
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn is_program(&self, program_id: &Pubkey) -> Result<&Self, ProgramError> {
        self.has_address(program_id)?.is_executable()
    }

    #[track_caller]
    fn is_signer(&self) -> Result<&Self, ProgramError> {
        if !self.is_signer {
            return Err(trace(
                "Account is not a signer",
                ProgramError::MissingRequiredSignature,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn is_sysvar(&self, sysvar_id: &Pubkey) -> Result<&Self, ProgramError> {
        self.has_owner(&solana_program::sysvar::ID)?
            .has_address(sysvar_id)
    }

    #[track_caller]
    fn is_type<T: Discriminator>(&self, program_id: &Pubkey) -> Result<&Self, ProgramError> {
        self.has_owner(program_id)?;
        if self.try_borrow_data()?[0].ne(&T::discriminator()) {
            return Err(trace(
                format!("Account is not of type {}", T::discriminator()).as_str(),
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn is_writable(&self) -> Result<&Self, ProgramError> {
        if !self.is_writable {
            return Err(trace(
                "Account is not writable",
                ProgramError::MissingRequiredSignature,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn has_address(&self, address: &Pubkey) -> Result<&Self, ProgramError> {
        if self.key.ne(&address) {
            return Err(trace(
                format!("Account has invalid address {} != {}", self.key, address).as_str(),
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn has_owner(&self, owner: &Pubkey) -> Result<&Self, ProgramError> {
        if self.owner.ne(owner) {
            return Err(trace(
                format!("Account has invalid owner {} != {}", self.owner, owner).as_str(),
                ProgramError::InvalidAccountOwner,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn has_seeds(&self, seeds: &[&[u8]], program_id: &Pubkey) -> Result<&Self, ProgramError> {
        let pda = Pubkey::find_program_address(seeds, program_id);
        if self.key.ne(&pda.0) {
            return Err(trace(
                format!("Account has invalid seeds {} != {}", self.key, pda.0).as_str(),
                ProgramError::InvalidSeeds,
            ));
        }
        Ok(self)
    }
}

/// Shared borrow of a program-owned account.
///
/// The guard keeps the account data `RefCell` borrowed until it is dropped.
/// A second `as_account` / `as_account_mut` on the same account — including a
/// duplicate `AccountInfo` for one address passed twice — fails with
/// [`ProgramError::AccountBorrowFailed`] while this guard is alive.
/// Field access and `.assert()` go through [`Deref`]. The guard is not [`Copy`].
pub struct AccountRef<'a, T> {
    data: Ref<'a, [u8]>,
    _type: PhantomData<T>,
}

impl<T: Pod> Deref for AccountRef<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // Length, discriminator, and alignment were checked before construction.
        bytemuck::from_bytes(&self.data[8..])
    }
}

impl<T: AccountValidation + Pod> AccountRef<'_, T> {
    /// Runs `condition` and returns this guard so chains stay borrowed.
    ///
    /// `assert` on `T` returns `&T`, which would drop this guard at the end of
    /// the statement. Returning the guard preserves `let x = info.as_account()?.assert(...)?`.
    #[track_caller]
    pub fn assert<F>(self, condition: F) -> Result<Self, ProgramError>
    where
        F: Fn(&T) -> bool,
    {
        if !condition(&*self) {
            return Err(trace(
                "Account data is invalid",
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    pub fn assert_err<F>(self, condition: F, err: ProgramError) -> Result<Self, ProgramError>
    where
        F: Fn(&T) -> bool,
    {
        if !condition(&*self) {
            return Err(trace("Account data is invalid", err));
        }
        Ok(self)
    }

    #[track_caller]
    pub fn assert_msg<F>(self, condition: F, msg: &str) -> Result<Self, ProgramError>
    where
        F: Fn(&T) -> bool,
    {
        if !condition(&*self) {
            return Err(trace(
                format!("Account data is invalid: {}", msg).as_str(),
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }
}

/// Mutable borrow of a program-owned account. See [`AccountRef`].
pub struct AccountRefMut<'a, T> {
    data: RefMut<'a, [u8]>,
    _type: PhantomData<T>,
}

impl<T: Pod> Deref for AccountRefMut<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        bytemuck::from_bytes(&self.data[8..])
    }
}

impl<T: Pod> DerefMut for AccountRefMut<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        bytemuck::from_bytes_mut(&mut self.data[8..])
    }
}

impl<T: AccountValidation + Pod> AccountRefMut<'_, T> {
    /// See [`AccountRef::assert`]. Returns the guard, not `&mut T`.
    #[track_caller]
    pub fn assert_mut<F>(self, condition: F) -> Result<Self, ProgramError>
    where
        F: Fn(&T) -> bool,
    {
        if !condition(&*self) {
            return Err(trace(
                "Account data is invalid",
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    pub fn assert_mut_err<F>(self, condition: F, err: ProgramError) -> Result<Self, ProgramError>
    where
        F: Fn(&T) -> bool,
    {
        if !condition(&*self) {
            return Err(trace("Account data is invalid", err));
        }
        Ok(self)
    }

    #[track_caller]
    pub fn assert_mut_msg<F>(self, condition: F, msg: &str) -> Result<Self, ProgramError>
    where
        F: Fn(&T) -> bool,
    {
        if !condition(&*self) {
            return Err(trace(
                format!("Account data is invalid: {}", msg).as_str(),
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }
}

/// Performs:
/// 1. Program owner check
/// 2. Discriminator byte check
/// 3. Checked bytemuck conversion of account data to [`AccountRef`] or [`AccountRefMut`].
///
/// The returned guard holds the data borrow. Drop it before closing or reallocating
/// the account. Do not rely on a bare `&T` / `&mut T` outliving that borrow: two
/// mutable aliases of one account (the duplicate-account pattern) are rejected.
pub trait AsAccount {
    fn as_account<T>(&self, program_id: &Pubkey) -> Result<AccountRef<T>, ProgramError>
    where
        T: AccountDeserialize + Discriminator + Pod;

    fn as_account_mut<T>(&self, program_id: &Pubkey) -> Result<AccountRefMut<T>, ProgramError>
    where
        T: AccountDeserialize + Discriminator + Pod;
}

impl AsAccount for AccountInfo<'_> {
    #[track_caller]
    fn as_account<T>(&self, program_id: &Pubkey) -> Result<AccountRef<T>, ProgramError>
    where
        T: AccountDeserialize + Discriminator + Pod,
    {
        self.has_owner(program_id)?;
        let data = self.try_borrow_data()?;
        validate_account_len::<T>(&data)?;
        // Discriminator and alignment. `try_from_bytes` borrows `data`; end that
        // borrow before `Ref::map` takes ownership of the guard.
        if T::try_from_bytes(&data).is_err() {
            return Err(trace(
                "Account data is invalid",
                ProgramError::InvalidAccountData,
            ));
        }
        let data = Ref::map(data, |bytes| &**bytes);
        Ok(AccountRef {
            data,
            _type: PhantomData,
        })
    }

    #[track_caller]
    fn as_account_mut<T>(&self, program_id: &Pubkey) -> Result<AccountRefMut<T>, ProgramError>
    where
        T: AccountDeserialize + Discriminator + Pod,
    {
        self.has_owner(program_id)?;
        let mut data = self.try_borrow_mut_data()?;
        validate_account_len::<T>(&data)?;
        if T::try_from_bytes_mut(&mut data).is_err() {
            return Err(trace(
                "Account data is invalid",
                ProgramError::InvalidAccountData,
            ));
        }
        // Keep the `RefMut` alive inside the guard. Dropping it here is what let
        // a second `as_account_mut` on a duplicate account alias the first `&mut T`.
        let data = RefMut::map(data, |bytes| &mut **bytes);
        Ok(AccountRefMut {
            data,
            _type: PhantomData,
        })
    }
}

#[track_caller]
fn validate_account_len<T>(data: &[u8]) -> Result<(), ProgramError> {
    let expected_len = 8 + std::mem::size_of::<T>();
    if data.len() != expected_len {
        return Err(trace(
            format!(
                "Account data length is invalid {} != {}",
                data.len(),
                expected_len
            )
            .as_str(),
            ProgramError::InvalidAccountData,
        ));
    }
    Ok(())
}

pub trait AccountValidation {
    fn assert<F>(&self, condition: F) -> Result<&Self, ProgramError>
    where
        F: Fn(&Self) -> bool;

    fn assert_err<F>(&self, condition: F, err: ProgramError) -> Result<&Self, ProgramError>
    where
        F: Fn(&Self) -> bool;

    fn assert_msg<F>(&self, condition: F, msg: &str) -> Result<&Self, ProgramError>
    where
        F: Fn(&Self) -> bool;

    fn assert_mut<F>(&mut self, condition: F) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool;

    fn assert_mut_err<F>(
        &mut self,
        condition: F,
        err: ProgramError,
    ) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool;

    fn assert_mut_msg<F>(&mut self, condition: F, msg: &str) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool;
}

#[cfg(test)]
mod tests {
    use crate::trace;
    use solana_program::{
        account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey, system_program,
    };

    use crate::{AsAccount, CloseAccount, Pod, Zeroable};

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

    struct Owned {
        key: Pubkey,
        owner: Pubkey,
        lamports: u64,
        data: Vec<u8>,
    }

    impl Owned {
        fn new(owner: Pubkey, value: u64) -> Self {
            let mut data = vec![0u8; 8 + std::mem::size_of::<RegressCounter>()];
            data[0] = 1;
            data[8..].copy_from_slice(&value.to_le_bytes());
            Self {
                key: Pubkey::new_unique(),
                owner,
                lamports: 1_000_000,
                data,
            }
        }

        fn info(&mut self) -> AccountInfo<'_> {
            AccountInfo::new(
                &self.key,
                false,
                true,
                &mut self.lamports,
                &mut self.data,
                &self.owner,
                false,
                0,
            )
        }
    }

    #[test]
    fn duplicate_mutable_account_is_rejected() {
        let program = Pubkey::new_unique();
        let mut owned = Owned::new(program, 5);
        let info = owned.info();
        let alias = info.clone();
        let first = info.as_account_mut::<RegressCounter>(&program).unwrap();
        let second = alias.as_account_mut::<RegressCounter>(&program);
        assert_eq!(second.err(), Some(ProgramError::AccountBorrowFailed));
        assert_eq!(first.value, 5);
    }

    #[test]
    fn borrow_can_be_taken_again_after_drop() {
        let program = Pubkey::new_unique();
        let mut owned = Owned::new(program, 5);
        let info = owned.info();
        {
            let mut counter = info.as_account_mut::<RegressCounter>(&program).unwrap();
            counter.value = 9;
        }
        let counter = info.as_account::<RegressCounter>(&program).unwrap();
        assert_eq!(counter.value, 9);
    }

    #[test]
    fn assert_chain_keeps_the_borrow() {
        let program = Pubkey::new_unique();
        let mut board_owned = Owned::new(program, 3);
        let mut round_owned = Owned::new(program, 3);
        let board_info = board_owned.info();
        let round_info = round_owned.info();
        let board = board_info
            .as_account_mut::<RegressCounter>(&program)
            .unwrap()
            .assert_mut(|c| c.value < 100)
            .unwrap();
        let mut round = round_info
            .as_account_mut::<RegressCounter>(&program)
            .unwrap()
            .assert_mut(|c| c.value == board.value)
            .unwrap();
        round.value += 1;
        assert_eq!(round.value, 4);
        assert_eq!(board.value, 3);
    }

    #[test]
    fn close_while_borrowed_does_not_move_lamports() {
        let program = Pubkey::new_unique();
        let mut owned = Owned::new(program, 7);
        let dest_key = Pubkey::new_unique();
        let dest_owner = system_program::ID;
        let mut dest_lamports = 1_000_000u64;
        let mut dest_data = Vec::<u8>::new();
        let info = owned.info();
        let dest = AccountInfo::new(
            &dest_key,
            false,
            true,
            &mut dest_lamports,
            &mut dest_data,
            &dest_owner,
            false,
            0,
        );
        let guard = info.as_account_mut::<RegressCounter>(&program).unwrap();
        let err = info.close(&dest);
        assert_eq!(err.err(), Some(ProgramError::AccountBorrowFailed));
        assert_eq!(guard.value, 7);
        assert_eq!(info.lamports(), 1_000_000);
        let _ = dest_key;
    }
}
