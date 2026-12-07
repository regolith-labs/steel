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
            spl_token::ID => {
                let data = self.try_borrow_data()?;
                if data.len() != spl_token::state::Mint::LEN {
                    return Err(trace(
                        "Mint data length is invalid",
                        ProgramError::InvalidAccountData,
                    ));
                }
                let mint = spl_token::state::Mint::unpack(&data)?;
                Ok(Mint::V0(mint))
            }
            spl_token_2022::ID => {
                // Exact `Mint::LEN` rejects every Token-2022 mint that carries
                // extensions (transfer fee, metadata, ...). `StateWithExtensions`
                // checks the account type and rejects multisig-sized accounts.
                let data = self.try_borrow_data()?;
                let mint = spl_token_2022::extension::StateWithExtensions::<
                    spl_token_2022::state::Mint,
                >::unpack(&data)?;
                Ok(Mint::V1(mint.base))
            }
            _ => Err(ProgramError::InvalidAccountOwner),
        }
    }

    #[track_caller]
    fn as_token_account(&self) -> Result<TokenAccount, ProgramError> {
        match *self.owner {
            spl_token::ID => {
                let data = self.try_borrow_data()?;
                if data.len() != spl_token::state::Account::LEN {
                    return Err(trace(
                        "Token account data length is invalid",
                        ProgramError::InvalidAccountData,
                    ));
                }
                let account = spl_token::state::Account::unpack(&data)?;
                Ok(TokenAccount::V0(account))
            }
            spl_token_2022::ID => {
                // `len >= 165` plus unpacking the first 165 bytes accepts a
                // Token-2022 multisig. Its signer pubkeys are attacker-chosen, so
                // the parsed mint/owner/amount are not a real token account.
                // `StateWithExtensions` rejects `Multisig::LEN` and checks the
                // account-type byte on extended accounts.
                let data = self.try_borrow_data()?;
                let account = spl_token_2022::extension::StateWithExtensions::<
                    spl_token_2022::state::Account,
                >::unpack(&data)?;
                Ok(TokenAccount::V1(account.base))
            }
            _ => Err(ProgramError::InvalidAccountOwner),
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
        // `Mint` is a decoded copy. Mutating it does not write the account.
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
        Err(ProgramError::InvalidArgument)
    }

    fn assert_mut_msg<F>(&mut self, _condition: F, _msg: &str) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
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
        // `TokenAccount` is a decoded copy. Mutating it does not write the account.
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
        Err(ProgramError::InvalidArgument)
    }

    fn assert_mut_msg<F>(&mut self, _condition: F, _msg: &str) -> Result<&mut Self, ProgramError>
    where
        F: Fn(&Self) -> bool,
    {
        Err(ProgramError::InvalidArgument)
    }
}
