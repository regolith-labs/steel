use solana_program::{account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey};

use crate::{account::AccountInfoValidation, trace};

use solana_program::program_pack::Pack;

use crate::account::AccountValidation;

use super::{mint::Mint, token::TokenAccount};

pub trait AsSpl {
    fn as_mint(&self) -> Result<Mint, ProgramError>;
    fn as_token_account(&self) -> Result<TokenAccount, ProgramError>;
    fn as_associated_token_account(
        &self,
        owner: &Pubkey,
        mint: &Pubkey,
    ) -> Result<TokenAccount, ProgramError>;
}

impl AsSpl for AccountInfo<'_> {
    #[track_caller]
    fn as_mint(&self) -> Result<Mint, ProgramError> {
        match *self.owner {
            spl_token::ID => unsafe {
                // Validate account data length.
                let data = self.try_borrow_data()?;
                if data.len() != spl_token::state::Mint::LEN {
                    return Err(trace(
                        "Mint data length is invalid",
                        ProgramError::InvalidAccountData,
                    ));
                }

                // Deserialize account data.
                let mint = spl_token::state::Mint::unpack(std::slice::from_raw_parts(
                    data.as_ptr(),
                    spl_token::state::Mint::LEN,
                ))?;
                Ok(Mint::V0(mint))
            },
            spl_token_2022::ID => {
                // Exact `Mint::LEN` rejects every Token-2022 mint that carries
                // extensions. `StateWithExtensions` checks the account type.
                // This is not the multisig bug below; extension mints already
                // failed closed. Same unpack so both paths agree.
                let data = self.try_borrow_data()?;
                let mint = spl_token_2022::extension::StateWithExtensions::<
                    spl_token_2022::state::Mint,
                >::unpack(&data)?;
                Ok(Mint::V1(mint.base))
            }
            _ => return Err(ProgramError::InvalidAccountOwner),
        }
    }

    #[track_caller]
    fn as_token_account(&self) -> Result<TokenAccount, ProgramError> {
        match *self.owner {
            spl_token::ID => unsafe {
                // Validate account data length.
                let data = self.try_borrow_data()?;
                if data.len() != spl_token::state::Account::LEN {
                    return Err(trace(
                        "Token account data length is invalid",
                        ProgramError::InvalidAccountData,
                    ));
                }

                // Deserialize account data.
                let account = spl_token::state::Account::unpack(std::slice::from_raw_parts(
                    data.as_ptr(),
                    spl_token::state::Account::LEN,
                ))?;
                Ok(TokenAccount::V0(account))
            },
            spl_token_2022::ID => {
                // `len >= 165` plus unpacking the first 165 bytes accepts a
                // Token-2022 multisig. Signer pubkeys are attacker-chosen, so
                // the parsed owner and amount are not a real token account.
                // `StateWithExtensions` rejects `Multisig::LEN` and checks the
                // account-type byte on extended accounts.
                let data = self.try_borrow_data()?;
                let account = spl_token_2022::extension::StateWithExtensions::<
                    spl_token_2022::state::Account,
                >::unpack(&data)?;
                Ok(TokenAccount::V1(account.base))
            }
            _ => return Err(ProgramError::InvalidAccountOwner),
        }
    }

    #[track_caller]
    fn as_associated_token_account(
        &self,
        owner: &Pubkey,
        mint: &Pubkey,
    ) -> Result<TokenAccount, ProgramError> {
        let token_account = self
            .has_address(
                &spl_associated_token_account::get_associated_token_address_with_program_id(
                    owner, mint, self.owner,
                ),
            )?
            .as_token_account()?;
        // The ATA address is derived from `owner`, but `SetAuthority` on legacy
        // SPL Token can change the account's owner field afterwards.
        if token_account.owner().ne(owner) {
            return Err(trace(
                "Associated token account owner does not match",
                ProgramError::InvalidAccountData,
            ));
        }
        Ok(token_account)
    }
}

impl AccountValidation for Mint {
    #[track_caller]
    fn assert<F>(&self, condition: F) -> Result<&Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        if !condition(self) {
            return Err(trace(
                "Mint data is invalid",
                solana_program::program_error::ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn assert_err<F>(
        &self,
        condition: F,
        err: solana_program::program_error::ProgramError,
    ) -> Result<&Self, solana_program::program_error::ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        if !condition(self) {
            return Err(trace("Mint data is invalid", err));
        }
        Ok(self)
    }

    #[track_caller]
    fn assert_msg<F>(&self, condition: F, msg: &str) -> Result<&Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        if !condition(self) {
            return Err(trace(
                format!("Mint data is invalid: {}", msg).as_str(),
                solana_program::program_error::ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    fn assert_mut<F>(&mut self, _condition: F) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        // Decoded copy. Mutating it does not write the account.
        Err(ProgramError::InvalidArgument)
    }

    fn assert_mut_err<F>(
        &mut self,
        _condition: F,
        _err: solana_program::program_error::ProgramError,
    ) -> Result<&mut Self, solana_program::program_error::ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        // Decoded copy. Mutating it does not write the account.
        Err(ProgramError::InvalidArgument)
    }

    fn assert_mut_msg<F>(&mut self, _condition: F, _msg: &str) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        // Decoded copy. Mutating it does not write the account.
        Err(ProgramError::InvalidArgument)
    }
}

impl AccountValidation for TokenAccount {
    #[track_caller]
    fn assert<F>(&self, condition: F) -> Result<&Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        if !condition(self) {
            return Err(trace(
                "Token account data is invalid",
                solana_program::program_error::ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    #[track_caller]
    fn assert_err<F>(
        &self,
        condition: F,
        err: solana_program::program_error::ProgramError,
    ) -> Result<&Self, solana_program::program_error::ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        if !condition(self) {
            return Err(trace("Token account data is invalid", err));
        }
        Ok(self)
    }

    #[track_caller]
    fn assert_msg<F>(&self, condition: F, msg: &str) -> Result<&Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        if !condition(self) {
            return Err(trace(
                format!("Token account data is invalid: {}", msg).as_str(),
                solana_program::program_error::ProgramError::InvalidAccountData,
            ));
        }
        Ok(self)
    }

    fn assert_mut<F>(&mut self, _condition: F) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        // Decoded copy. Mutating it does not write the account.
        Err(ProgramError::InvalidArgument)
    }

    fn assert_mut_err<F>(
        &mut self,
        _condition: F,
        _err: solana_program::program_error::ProgramError,
    ) -> Result<&mut Self, solana_program::program_error::ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        // Decoded copy. Mutating it does not write the account.
        Err(ProgramError::InvalidArgument)
    }

    fn assert_mut_msg<F>(&mut self, _condition: F, _msg: &str) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        // Decoded copy. Mutating it does not write the account.
        Err(ProgramError::InvalidArgument)
    }
}

#[cfg(test)]
mod tests {
    use solana_program::{
        account_info::AccountInfo, program_error::ProgramError, program_option::COption,
        program_pack::Pack, pubkey::Pubkey,
    };

    use super::AsSpl;

    fn info<'a>(
        key: &'a Pubkey,
        owner: &'a Pubkey,
        lamports: &'a mut u64,
        data: &'a mut [u8],
    ) -> AccountInfo<'a> {
        AccountInfo::new(key, false, false, lamports, data, owner, false, 0)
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
        let key = Pubkey::new_unique();
        let owner = spl_token_2022::ID;
        let mut lamports = 1u64;
        let account = info(&key, &owner, &mut lamports, &mut raw);
        assert_eq!(
            account.as_token_account().err(),
            Some(ProgramError::InvalidAccountData)
        );
    }

    #[test]
    fn token2022_account_still_unpacks() {
        let mut raw = vec![0u8; spl_token_2022::state::Account::LEN];
        let owner = Pubkey::new_unique();
        let account = spl_token_2022::state::Account {
            mint: Pubkey::new_unique(),
            owner,
            amount: 99,
            delegate: COption::None,
            state: spl_token_2022::state::AccountState::Initialized,
            is_native: COption::None,
            delegated_amount: 0,
            close_authority: COption::None,
        };
        account.pack_into_slice(&mut raw);
        let key = Pubkey::new_unique();
        let program = spl_token_2022::ID;
        let mut lamports = 1u64;
        let info = info(&key, &program, &mut lamports, &mut raw);
        let unpacked = info.as_token_account().unwrap();
        assert_eq!(unpacked.owner(), owner);
        assert_eq!(unpacked.amount(), 99);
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
        let key = Pubkey::new_unique();
        let program = spl_token_2022::ID;
        let mut lamports = 1u64;
        let info = info(&key, &program, &mut lamports, &mut raw);
        let unpacked = info.as_mint().unwrap();
        assert_eq!(unpacked.supply(), 10);
        assert_eq!(unpacked.decimals(), 6);
    }
}

#[cfg(test)]
mod ata_tests {
    use solana_program::{
        account_info::AccountInfo, program_error::ProgramError, program_option::COption,
        program_pack::Pack, pubkey::Pubkey,
    };

    use super::AsSpl;

    fn pack_legacy(owner: Pubkey) -> Vec<u8> {
        let mut raw = vec![0u8; spl_token::state::Account::LEN];
        let account = spl_token::state::Account {
            mint: Pubkey::new_unique(),
            owner,
            amount: 4,
            delegate: COption::None,
            state: spl_token::state::AccountState::Initialized,
            is_native: COption::None,
            delegated_amount: 0,
            close_authority: COption::None,
        };
        account.pack_into_slice(&mut raw);
        raw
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
        let mut raw = pack_legacy(Pubkey::new_unique());
        let program = spl_token::ID;
        let mut lamports = 1u64;
        let info = AccountInfo::new(
            &ata,
            false,
            false,
            &mut lamports,
            &mut raw,
            &program,
            false,
            0,
        );
        assert_eq!(
            info.as_associated_token_account(&wallet, &mint).err(),
            Some(ProgramError::InvalidAccountData)
        );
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
        let mut raw = pack_legacy(wallet);
        let program = spl_token::ID;
        let mut lamports = 1u64;
        let info = AccountInfo::new(
            &ata,
            false,
            false,
            &mut lamports,
            &mut raw,
            &program,
            false,
            0,
        );
        let account = info.as_associated_token_account(&wallet, &mint).unwrap();
        assert_eq!(account.amount(), 4);
    }
}
